//! Original observation-only terminal opponent. Mission ordering and the
//! one-proposal handshake follow the existing coordinator. No predictions of
//! enemy strength or of the combat RNG enter candidate selection.
use crate::{
    ActionCommitFeedback, ActionCommitStatus, AiCoordinator, AiPulse, ChangeSet, ChangeTag,
    GuardProvenance, Mission, MissionContext, MissionKind, MissionPipeline, MissionSearchOutcome,
    ObservedBoard, Plan, PlannedStep, PlanningError, PlanningResult, PostconditionCheck,
    PreflightCheck, RunPolicy, SearchBudget,
    actions::{Condition, GuardEvaluator},
};
use std::collections::BTreeSet;
use uoc_domain::{FactionId, GameAction, HexId, UnitId};
use uoc_observation::{PlayerObservation, TacticalOptions};

struct BasicMission(MissionKind);

fn plan(kind: MissionKind, action: GameAction, unit: UnitId) -> MissionSearchOutcome {
    let mut step = PlannedStep::new(action);
    step.guard_provenance = GuardProvenance::OriginalPolicy {
        contract: "docs/AI_BEHAVIOR_SOURCE_MAP.md#local-battle-opponent",
    };
    step.can_play_when
        .push(PreflightCheck::UnitStillEligible(unit));
    if let GameAction::Combat { dfe_id, .. } = &step.action {
        step.can_play_when
            .push(PreflightCheck::ContactStillVisible(*dfe_id));
    }
    step.check_after
        .push(PostconditionCheck::UnitStillExists(unit));
    step.invalidates.insert(ChangeTag::Unclassified);
    MissionSearchOutcome::Proposed(Plan {
        origin: kind,
        steps: vec![step],
        reserve_before_first: BTreeSet::new(),
        description: "One observed action, followed by a fresh projection",
    })
}

fn distance(options: &TacticalOptions, from: HexId, to: HexId) -> Option<u64> {
    // A preference over public UV coordinates, never a path cost or adjacency test.
    let &(x, y) = options.coordinates.get(&from)?;
    let &(u, v) = options.coordinates.get(&to)?;
    Some(u64::from(x.abs_diff(u)) + u64::from(y.abs_diff(v)))
}

impl Mission for BasicMission {
    fn kind(&self) -> MissionKind {
        self.0
    }

    fn find_future_state(
        &mut self,
        ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        let view = ctx.observed;
        let options = view.tactics().ok_or(PlanningError::MissingObservation)?;
        if self.0 == MissionKind::OpportunisticAttack {
            if let Some(&(att_id, dfe_id)) = options.attacks.first() {
                return Ok(plan(self.0, GameAction::Combat { att_id, dfe_id }, att_id));
            }
            return Ok(MissionSearchOutcome::NoCandidate);
        }
        if options.moves.len() > ctx.budget.max_candidates {
            return Err(PlanningError::InvalidBudget);
        }
        let objectives: BTreeSet<_> = view
            .visible_objectives()
            .iter()
            .filter_map(|o| o.at)
            .collect();
        let contacts: BTreeSet<_> = view
            .enemy_contacts()
            .iter()
            .map(|e| e.last_seen_at)
            .collect();
        let mut remaining = ctx.budget.max_nodes;
        let mut best = None;
        for &(id, to) in &options.moves {
            let Some(unit) = view.own_units().iter().find(|u| u.id == id) else {
                continue;
            };
            let Some(from) = unit.at else { continue };
            // One march per unit per phase. An adjacent attack can still follow.
            if unit.action_points != 3 || objectives.contains(&from) {
                continue;
            }
            let mut rank = None;
            for (priority, targets) in [(0u8, &objectives), (1, &contacts)] {
                for &goal in targets {
                    remaining = remaining
                        .checked_sub(1)
                        .ok_or(PlanningError::InvalidBudget)?;
                    let old =
                        distance(options, from, goal).ok_or(PlanningError::MissingObservation)?;
                    let new =
                        distance(options, to, goal).ok_or(PlanningError::MissingObservation)?;
                    if new < old && rank.is_none_or(|r| (priority, new) < r) {
                        rank = Some((priority, new));
                    }
                }
            }
            // Without a known target, explore one visible neighbor.
            if objectives.is_empty() && contacts.is_empty() {
                rank = Some((2, 0));
            }
            if let Some(key) = rank {
                let choice = (key, id, from, to);
                if best.is_none_or(|b| choice < b) {
                    best = Some(choice);
                }
            }
        }
        Ok(match best {
            Some((_, unit_id, from, to)) => plan(
                self.0,
                GameAction::Move {
                    unit_id,
                    route: vec![from, to],
                },
                unit_id,
            ),
            None => MissionSearchOutcome::NoCandidate,
        })
    }
}

struct Guards;
impl GuardEvaluator for Guards {
    fn should_skip(&self, _: &PlannedStep, _: &PlayerObservation) -> PlanningResult<Condition> {
        Ok(Condition::InsufficientEvidence)
    }

    fn can_play(&self, step: &PlannedStep, view: &PlayerObservation) -> PlanningResult<Condition> {
        let options = view.tactics().ok_or(PlanningError::MissingObservation)?;
        let eligible = |id| {
            view.own_units().iter().find(|u| {
                u.id == id
                    && u.active_steps > 0
                    && matches!(u.action_points, 1 | 3)
                    && u.at.is_some()
            })
        };
        let valid = match &step.action {
            GameAction::Combat { att_id, dfe_id } => {
                eligible(*att_id).is_some()
                    && view.enemy_contacts().iter().any(|e| e.id == *dfe_id)
                    && options.attacks.contains(&(*att_id, *dfe_id))
            }
            GameAction::Move { unit_id, route } => {
                route.len() == 2
                    && eligible(*unit_id).is_some_and(|u| {
                        u.at == route.first().copied() && u.move_points > 0 && u.action_points == 3
                    })
                    && options.moves.contains(&(*unit_id, route[1]))
            }
            _ => return Ok(Condition::InsufficientEvidence),
        };
        Ok(if valid {
            Condition::Satisfied
        } else {
            Condition::NotSatisfied
        })
    }

    fn after(&self, step: &PlannedStep, view: &PlayerObservation) -> PlanningResult<Condition> {
        let ok = match &step.action {
            GameAction::Combat { att_id, .. } => view
                .own_units()
                .iter()
                .any(|u| u.id == *att_id && u.action_points == 0),
            GameAction::Move { unit_id, route } => view
                .own_units()
                .iter()
                .any(|u| u.id == *unit_id && u.at == route.last().copied() && u.action_points == 1),
            _ => return Ok(Condition::InsufficientEvidence),
        };
        Ok(if ok {
            Condition::Satisfied
        } else {
            Condition::NotSatisfied
        })
    }
}

/// Create one per active phase. A rejected choice is retired only for this
/// revision. On success discard all derived choices and re-observe.
pub struct BasicOpponent {
    coordinator: AiCoordinator,
    pending: Option<crate::ProposedAction>,
    rejected: Vec<crate::ProposedAction>,
}

impl BasicOpponent {
    pub fn begin(side: FactionId) -> Self {
        let mut pipeline = MissionPipeline::new();
        for kind in [
            MissionKind::OpportunisticAttack,
            MissionKind::MoveUnitsToBetterPosition,
        ] {
            pipeline.push(Box::new(BasicMission(kind)), RunPolicy::Repeated);
        }
        let mut coordinator = AiCoordinator::new(pipeline);
        coordinator.begin_turn(side);
        Self {
            coordinator,
            pending: None,
            rejected: Vec::new(),
        }
    }

    pub fn tick(
        &mut self,
        view: &PlayerObservation,
        budget: SearchBudget,
    ) -> PlanningResult<AiPulse> {
        let mut options = view
            .tactics()
            .ok_or(PlanningError::MissingObservation)?
            .clone();
        for p in self
            .rejected
            .iter()
            .filter(|p| p.expected_revision == view.revision())
        {
            match &p.action {
                GameAction::Combat { att_id, dfe_id } => {
                    options.attacks.remove(&(*att_id, *dfe_id));
                }
                GameAction::Move { unit_id, route } => {
                    if let Some(&to) = route.last() {
                        options.moves.remove(&(*unit_id, to));
                    }
                }
                _ => {}
            }
        }
        let filtered = view.clone().with_tactics(options);
        let board = ObservedBoard::from_observation(&filtered);
        let pulse = self.coordinator.tick(&filtered, &board, &Guards, budget)?;
        if let AiPulse::Proposal(p) = &pulse {
            self.pending = Some(p.clone());
        }
        Ok(pulse)
    }

    pub fn feedback(&mut self, feedback: ActionCommitFeedback) -> PlanningResult<()> {
        let rejected = matches!(&feedback.status, ActionCommitStatus::Rejected { .. });
        self.coordinator.on_feedback(feedback)?;
        let action = self
            .pending
            .take()
            .ok_or(PlanningError::UnexpectedFeedback)?;
        if rejected {
            self.rejected.push(action);
        } else {
            self.rejected.clear();
        }
        let mut changes = ChangeSet::default();
        changes.insert(ChangeTag::Unclassified);
        self.coordinator.invalidate_missions(&changes);
        Ok(())
    }
}
