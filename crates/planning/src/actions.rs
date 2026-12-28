//! The legacy `FutureAction` has independent check_skip/check_play/check_result and
//! post-play reservations. They must remain separate, not collapsed into one bool.
use crate::board::ChangeTag;
use crate::catalog::MissionKind;
use crate::error::{PlanningError, PlanningResult};
use std::collections::BTreeSet;
use uoc_domain::{GameAction, UnitId};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchBudget {
    pub max_nodes: usize,
    pub max_candidates: usize,
}
impl SearchBudget {
    pub fn new(max_nodes: usize, max_candidates: usize) -> PlanningResult<Self> {
        if max_nodes == 0 || max_candidates == 0 {
            Err(PlanningError::InvalidBudget)
        } else {
            Ok(Self {
                max_nodes,
                max_candidates,
            })
        }
    }
}
/// Completeness of the recovered `FutureAction` callback contract.
/// An empty guard list is NOT proof that the source had no guard callbacks.
#[derive(Clone, Debug)]
pub enum GuardProvenance {
    /// Default for all newly created steps. Plans containing this must not execute.
    Unverified,
    /// Explicit preflight and postconditions for a project-owned policy.
    OriginalPolicy { contract: &'static str },
    /// Human/agent traced the source action constructor and documented its callbacks.
    SourceReviewed { source: &'static str },
}
/// Re-evaluated immediately before proposing each action. The Simulation always
/// performs its own authorization/legality checks afterward.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreflightCheck {
    /// Simulated route/occupancy or MP/AP state can be stale after prior actions.
    UnitStillEligible(UnitId),
    /// Used for actions selected based on enemy contact; don't infer hidden positions.
    ContactStillVisible(uoc_domain::UnitId),
    /// Legacy custom `check_play` callback not translated yet.
    LegacyCondition { description: &'static str },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PostconditionCheck {
    /// The actual result must be checked after the trusted Simulation commits.
    UnitStillExists(UnitId),
    /// Additional source-defined correctness condition.
    LegacyResult { description: &'static str },
}
#[derive(Clone, Debug)]
pub struct PlannedStep {
    pub action: GameAction,
    pub guard_provenance: GuardProvenance,
    pub skip_when: Vec<PreflightCheck>,
    pub can_play_when: Vec<PreflightCheck>,
    pub check_after: Vec<PostconditionCheck>,
    /// Reservations happen only after successful execution, not when planned.
    pub reserve_on_success: BTreeSet<UnitId>,
    pub invalidates: BTreeSet<ChangeTag>,
}
impl PlannedStep {
    pub fn new(action: GameAction) -> Self {
        Self {
            action,
            guard_provenance: GuardProvenance::Unverified,
            skip_when: Vec::new(),
            can_play_when: Vec::new(),
            check_after: Vec::new(),
            reserve_on_success: BTreeSet::new(),
            invalidates: BTreeSet::new(),
        }
    }
    /// Must only be called after reviewing the source's check_skip/check_play/
    /// check_result requirements. An explicit provenance assertion is auditable.
    pub fn with_reviewed_guards(mut self, source: &'static str) -> Self {
        self.guard_provenance = GuardProvenance::SourceReviewed { source };
        self
    }
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub origin: MissionKind,
    pub steps: Vec<PlannedStep>,
    /// Legacy FutureState can mark units non-movable even before first action.
    pub reserve_before_first: BTreeSet<UnitId>,
    pub description: &'static str,
}
impl Plan {
    pub fn validate_shape(&self) -> PlanningResult<()> {
        if self.steps.is_empty() {
            return Err(PlanningError::InvalidCandidate {
                reason: "empty action plan",
            });
        }
        if self.steps.iter().any(|step| match &step.guard_provenance {
            GuardProvenance::Unverified => true,
            GuardProvenance::SourceReviewed { source } => source.trim().is_empty(),
            GuardProvenance::OriginalPolicy { contract } => {
                contract.trim().is_empty()
                    || step.can_play_when.is_empty()
                    || step.check_after.is_empty()
            }
        }) {
            return Err(PlanningError::InvalidCandidate {
                reason: "action callback guard contract not source-reviewed",
            });
        }
        Ok(())
    }
}
/// These decisions are supplied by an observation-only implementation of legacy
/// check_skip, check_play and check_result. No default `true` is permitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    Satisfied,
    NotSatisfied,
    InsufficientEvidence,
}
pub trait GuardEvaluator: Send + Sync {
    fn should_skip(
        &self,
        step: &PlannedStep,
        observed: &uoc_observation::PlayerObservation,
    ) -> PlanningResult<Condition>;
    fn can_play(
        &self,
        step: &PlannedStep,
        observed: &uoc_observation::PlayerObservation,
    ) -> PlanningResult<Condition>;
    fn after(
        &self,
        step: &PlannedStep,
        observed: &uoc_observation::PlayerObservation,
    ) -> PlanningResult<Condition>;
}
/// A truthful default: guards are not implemented, so the framework cannot
/// accidentally dispatch an unverifiable action.
pub struct MissingGuardEvaluator;
impl GuardEvaluator for MissingGuardEvaluator {
    fn should_skip(
        &self,
        _step: &PlannedStep,
        _obs: &uoc_observation::PlayerObservation,
    ) -> PlanningResult<Condition> {
        Err(PlanningError::NotImplemented("FutureAction.check_skip"))
    }
    fn can_play(
        &self,
        _step: &PlannedStep,
        _obs: &uoc_observation::PlayerObservation,
    ) -> PlanningResult<Condition> {
        Err(PlanningError::NotImplemented("FutureAction.check_play"))
    }
    fn after(
        &self,
        _step: &PlannedStep,
        _obs: &uoc_observation::PlayerObservation,
    ) -> PlanningResult<Condition> {
        Err(PlanningError::NotImplemented("FutureAction.check_result"))
    }
}
