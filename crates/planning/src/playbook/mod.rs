//! Playbooks are composed tactical procedures, not independent Mission policies.
//! Legacy: attack_unit, clear_route, position_on, matching, helpers.
pub mod attack;
pub mod clear_route;
pub mod matching;
pub mod positioning;
use crate::actions::{Plan, SearchBudget};
use crate::error::PlanningResult;
use crate::future::FutureOverlay;
use uoc_observation::PlayerObservation;
/// Shared context for playbooks. `FutureOverlay` is read-only: each procedure
/// returns a candidate plan rather than mutating authority or another mission.
pub struct PlaybookContext<'a> {
    pub observed: &'a PlayerObservation,
    pub future: &'a FutureOverlay,
    pub budget: SearchBudget,
}
pub trait Playbook: Send + Sync {
    fn formulate(&self, context: PlaybookContext<'_>) -> PlanningResult<Option<Plan>>;
}
