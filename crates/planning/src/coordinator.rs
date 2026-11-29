//! AI.tick behavior framework. It does not pick a tactical move and cannot commit one.
//!
//! Important departure from a stateless planner:
//! - select the first configured mission yielding a non-empty plan;
//! - dispatch ONE action, wait for trusted execution feedback;
//! - after success, re-observe and verify the last action's postcondition;
//! - then revalidate the next action (which may need a different world state);
//! - abort a stale/failed plan and search again on a later tick;
//! - Mission "no candidate" is normal, but a missing algorithm is a real error.
use crate::actions::{Condition, GuardEvaluator, Plan, SearchBudget};
use crate::board::{BoardQuery, ChangeSet};
use crate::catalog::MissionKind;
use crate::error::{PlanningError, PlanningResult};
use crate::missions::{MissionContext, MissionPipeline};
use crate::strategy::decision::{DecisionPolicy, LegacyFirstFit};
use std::collections::BTreeSet;
use uoc_domain::{FactionId, GameAction, UnitId};
use uoc_observation::PlayerObservation;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProposalId(pub u64);
#[derive(Clone, Debug)]
pub struct ProposedAction {
    pub id: ProposalId,
    pub mission: MissionKind,
    pub expected_revision: u64,
    pub action: GameAction,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionCommitStatus {
    /// A committed authoritative action. `revision` is the new real revision.
    Accepted { revision: u64 },
    /// Runtime decides whether to retry. Planner never treats rejection as success.
    Rejected { reason: RejectionClass },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RejectionClass {
    InvalidAction,
    StaleRevision,
    PermissionDenied,
    InternalFailure,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionCommitFeedback {
    pub id: ProposalId,
    pub status: ActionCommitStatus,
}
#[derive(Clone, Debug)]
pub enum AiPulse {
    /// Runtime must submit as ActionIntent using the same player command path as human input.
    Proposal(ProposedAction),
    AwaitingCommit {
        proposal: ProposalId,
    },
    /// Observation must have at least the committed revision before checking postconditions.
    NeedObservation {
        revision: u64,
    },
    Interrupted {
        reason: &'static str,
    },
    /// All configured missions returned `NoCandidate`; caller may end AI turn.
    FinishedTurn,
    /// Evidence was insufficient. Host should not spin on the same observation.
    BlockedOnEvidence {
        reason: &'static str,
    },
}
struct ActivePlan {
    plan: Plan,
    index: usize,
    /// If last step was committed, check it against a FRESH observation before advancing.
    check_after: Option<(usize, u64)>,
}
struct Pending {
    id: ProposalId,
    step: usize,
    expected_revision: u64,
}

pub struct AiCoordinator {
    pipeline: MissionPipeline,
    decision: Box<dyn DecisionPolicy>,
    active: Option<ActivePlan>,
    pending: Option<Pending>,
    viewer: Option<FactionId>,
    last_revision: Option<u64>,
    next_proposal: u64,
    non_movable: BTreeSet<UnitId>,
    interrupted: Option<&'static str>,
}
impl AiCoordinator {
    pub fn new(pipeline: MissionPipeline) -> Self {
        Self::with_decision(pipeline, Box::<LegacyFirstFit>::default())
    }
    pub fn with_decision(pipeline: MissionPipeline, decision: Box<dyn DecisionPolicy>) -> Self {
        Self {
            pipeline,
            decision,
            active: None,
            pending: None,
            viewer: None,
            last_revision: None,
            next_proposal: 0,
            non_movable: BTreeSet::new(),
            interrupted: None,
        }
    }
    /// Start a new turn only when the host has established the correct active faction.
    /// Clearing reservations is valid between turns, NOT between steps in a mission.
    pub fn begin_turn(&mut self, viewer: FactionId) {
        self.pipeline.begin_turn();
        self.decision.begin_turn();
        self.active = None;
        self.pending = None;
        self.viewer = Some(viewer);
        self.last_revision = None;
        self.non_movable.clear();
        self.interrupted = None;
    }
    pub fn has_pending_action(&self) -> bool {
        self.pending.is_some()
    }
    pub fn reserved_units(&self) -> &BTreeSet<UnitId> {
        &self.non_movable
    }
    /// Feedback must be delivered exactly once for the current proposal.
    /// Do not synthesize acceptance from the plan's predicted FutureOverlay.
    pub fn on_feedback(&mut self, feedback: ActionCommitFeedback) -> PlanningResult<()> {
        let pending = self
            .pending
            .as_ref()
            .ok_or(PlanningError::UnexpectedFeedback)?;
        if pending.id != feedback.id {
            return Err(PlanningError::UnexpectedFeedback);
        }
        match feedback.status {
            ActionCommitStatus::Accepted { revision } => {
                if revision <= pending.expected_revision {
                    return Err(PlanningError::InvalidRevision);
                }
                let plan = self
                    .active
                    .as_mut()
                    .ok_or(PlanningError::UnexpectedFeedback)?;
                if plan.index != pending.step {
                    return Err(PlanningError::UnexpectedFeedback);
                }
                plan.check_after = Some((pending.step, revision));
            }
            ActionCommitStatus::Rejected { .. } => {
                self.active = None;
                self.interrupted =
                    Some("action rejected by authoritative simulation; plan discarded");
                self.non_movable.clear();
            }
        }
        self.pending = None;
        Ok(())
    }
    pub fn invalidate_missions(&mut self, changes: &ChangeSet) {
        self.pipeline.invalidate(changes);
    }
    pub fn tick(
        &mut self,
        obs: &PlayerObservation,
        board: &dyn BoardQuery,
        guard: &dyn GuardEvaluator,
        budget: SearchBudget,
    ) -> PlanningResult<AiPulse> {
        if budget.max_nodes == 0 || budget.max_candidates == 0 {
            return Err(PlanningError::InvalidBudget);
        }
        match self.viewer {
            Some(viewer) if viewer != obs.viewer() => return Err(PlanningError::ViewerChanged),
            None => self.viewer = Some(obs.viewer()),
            _ => {}
        }
        if self.last_revision.is_some_and(|r| obs.revision() < r) {
            return Err(PlanningError::RegressiveObservation);
        }
        self.last_revision = Some(obs.revision());
        if let Some(pending) = &self.pending {
            return Ok(AiPulse::AwaitingCommit {
                proposal: pending.id,
            });
        }
        if let Some(reason) = self.interrupted.take() {
            return Ok(AiPulse::Interrupted { reason });
        }
        // Check actual outcome of the previous action. Never trust predicted state as fact.
        if let Some(active) = self.active.as_mut() {
            if let Some((idx, committed_revision)) = active.check_after {
                if obs.revision() < committed_revision {
                    return Ok(AiPulse::NeedObservation {
                        revision: committed_revision,
                    });
                }
                let step = &active.plan.steps[idx];
                if !step.check_after.is_empty() {
                    match guard.after(step, obs)? {
                        Condition::Satisfied => {}
                        Condition::InsufficientEvidence => {
                            return Ok(AiPulse::BlockedOnEvidence {
                                reason: "required post/precondition evidence unavailable",
                            });
                        }
                        Condition::NotSatisfied => {
                            self.active = None;
                            self.non_movable.clear();
                            return Ok(AiPulse::Interrupted {
                                reason: "postcondition of committed action failed",
                            });
                        }
                    }
                }
                self.non_movable
                    .extend(step.reserve_on_success.iter().copied());
                active.index += 1;
                active.check_after = None;
            }
        }
        if self
            .active
            .as_ref()
            .is_some_and(|p| p.index >= p.plan.steps.len())
        {
            self.active = None;
        }
        if self.active.is_none() {
            // Source loops over configured missions; it does not sort by enum discriminant.
            let ctx = MissionContext {
                observed: obs,
                board,
                budget,
            };
            match self.decision.select(&mut self.pipeline, ctx)? {
                Some(plan) => {
                    self.non_movable
                        .extend(plan.reserve_before_first.iter().copied());
                    self.active = Some(ActivePlan {
                        plan,
                        index: 0,
                        check_after: None,
                    });
                }
                None => return Ok(AiPulse::FinishedTurn),
            }
        }
        let active = self
            .active
            .as_ref()
            .ok_or(PlanningError::InvalidCandidate {
                reason: "active plan disappeared",
            })?;
        let step = &active.plan.steps[active.index];
        // Separate skip and play checks like FutureAction. Unimplemented conditions fail
        // explicitly; empty lists mean that no extra mission-level check was specified.
        if !step.skip_when.is_empty() {
            match guard.should_skip(step, obs)? {
                Condition::Satisfied => {
                    // Skip side effects remain unverified; conservatively discard the plan.
                    self.active = None;
                    self.non_movable.clear();
                    return Ok(AiPulse::Interrupted {
                        reason: "step skipped; plan requires refresh",
                    });
                }
                Condition::InsufficientEvidence => {
                    return Ok(AiPulse::BlockedOnEvidence {
                        reason: "required post/precondition evidence unavailable",
                    });
                }
                Condition::NotSatisfied => {}
            }
        }
        if !step.can_play_when.is_empty() {
            match guard.can_play(step, obs)? {
                Condition::Satisfied => {}
                Condition::InsufficientEvidence => {
                    return Ok(AiPulse::BlockedOnEvidence {
                        reason: "required post/precondition evidence unavailable",
                    });
                }
                Condition::NotSatisfied => {
                    self.active = None;
                    self.non_movable.clear();
                    return Ok(AiPulse::Interrupted {
                        reason: "precondition of next action failed",
                    });
                }
            }
        }
        let next = self
            .next_proposal
            .checked_add(1)
            .ok_or(PlanningError::InvalidCandidate {
                reason: "proposal id overflow",
            })?;
        self.next_proposal = next;
        let proposed = ProposedAction {
            id: ProposalId(next),
            mission: active.plan.origin,
            expected_revision: obs.revision(),
            action: step.action.clone(),
        };
        self.pending = Some(Pending {
            id: proposed.id,
            step: active.index,
            expected_revision: obs.revision(),
        });
        Ok(AiPulse::Proposal(proposed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{MissingGuardEvaluator, PlannedStep};
    use crate::board::ObservedBoard;
    use crate::config::RunPolicy;
    use crate::missions::{Mission, MissionSearchOutcome};
    use uoc_observation::VisibleParts;

    struct ScriptedMission {
        used: bool,
    }
    impl Mission for ScriptedMission {
        fn kind(&self) -> MissionKind {
            MissionKind::ObjectivesStatic
        }
        fn find_future_state(
            &mut self,
            _: MissionContext<'_>,
        ) -> PlanningResult<MissionSearchOutcome> {
            if self.used {
                return Ok(MissionSearchOutcome::NoCandidate);
            }
            self.used = true;
            Ok(MissionSearchOutcome::Proposed(Plan {
                origin: MissionKind::ObjectivesStatic,
                steps: vec![
                    PlannedStep::new(GameAction::EndTurn)
                        .with_reviewed_guards("synthetic test step"),
                    PlannedStep::new(GameAction::EndTurn)
                        .with_reviewed_guards("synthetic test step"),
                ],
                reserve_before_first: BTreeSet::new(),
                description: "test plan, never executable rule logic",
            }))
        }
    }
    fn obs(rev: u64) -> PlayerObservation {
        PlayerObservation::from_filtered_parts(FactionId(1), rev, VisibleParts::default())
    }
    fn agent() -> AiCoordinator {
        let mut missions = MissionPipeline::new();
        missions.push(
            Box::new(ScriptedMission { used: false }),
            RunPolicy::Repeated,
        );
        AiCoordinator::new(missions)
    }
    #[test]
    fn proposals_wait_for_actual_commit_and_fresh_observation() {
        let mut agent = agent();
        let initial = obs(0);
        let board = ObservedBoard::from_observation(&initial);
        let budget = SearchBudget::new(3, 3).unwrap();
        let guard = MissingGuardEvaluator;
        let p = match agent.tick(&initial, &board, &guard, budget).unwrap() {
            AiPulse::Proposal(p) => p,
            _ => panic!("should propose first action"),
        };
        assert_eq!(p.expected_revision, 0);
        assert!(matches!(
            agent.tick(&initial, &board, &guard, budget).unwrap(),
            AiPulse::AwaitingCommit { .. }
        ));
        agent
            .on_feedback(ActionCommitFeedback {
                id: p.id,
                status: ActionCommitStatus::Accepted { revision: 1 },
            })
            .unwrap();
        assert!(matches!(
            agent.tick(&initial, &board, &guard, budget).unwrap(),
            AiPulse::NeedObservation { revision: 1 }
        ));
        let fresh = obs(1);
        let next = agent.tick(&fresh, &board, &guard, budget).unwrap();
        assert!(matches!(next, AiPulse::Proposal(_)));
        assert!(agent.has_pending_action());
    }
    #[test]
    fn rejected_action_is_not_counted_as_success() {
        let mut agent = agent();
        let initial = obs(0);
        let board = ObservedBoard::from_observation(&initial);
        let budget = SearchBudget::new(2, 2).unwrap();
        let guard = MissingGuardEvaluator;
        let p = match agent.tick(&initial, &board, &guard, budget).unwrap() {
            AiPulse::Proposal(p) => p,
            _ => panic!("missing test proposal"),
        };
        agent
            .on_feedback(ActionCommitFeedback {
                id: p.id,
                status: ActionCommitStatus::Rejected {
                    reason: RejectionClass::InvalidAction,
                },
            })
            .unwrap();
        assert!(matches!(
            agent.tick(&initial, &board, &guard, budget).unwrap(),
            AiPulse::Interrupted { .. }
        ));
        assert!(!agent.has_pending_action());
        assert!(matches!(
            agent.tick(&initial, &board, &guard, budget).unwrap(),
            AiPulse::FinishedTurn
        ));
    }
    #[test]
    fn wrong_feedback_id_does_not_advance() {
        let mut agent = agent();
        let initial = obs(0);
        let board = ObservedBoard::from_observation(&initial);
        let budget = SearchBudget::new(2, 2).unwrap();
        let guard = MissingGuardEvaluator;
        let _ = agent.tick(&initial, &board, &guard, budget).unwrap();
        assert_eq!(
            agent.on_feedback(ActionCommitFeedback {
                id: ProposalId(999),
                status: ActionCommitStatus::Accepted { revision: 1 }
            }),
            Err(PlanningError::UnexpectedFeedback)
        );
        assert!(agent.has_pending_action());
    }
}
