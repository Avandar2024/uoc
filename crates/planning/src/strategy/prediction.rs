//! Two deliberately separate models: deterministic forward projection of OUR
//! actions, and partial-information enemy hypotheses. Neither may access authority.
use super::candidate::CandidatePlan;
use crate::error::{PlanningError, PlanningResult};
use crate::future::{FutureOverlay, Hypothesis};
use uoc_observation::PlayerObservation;

#[derive(Clone, Debug)]
pub enum ModelResult {
    /// A prediction, not authoritative facts; inspect confidence and source.
    Estimated {
        overlay: FutureOverlay,
        source: &'static str,
    },
    /// Observable evidence is insufficient; not equivalent to a zero effect.
    Unknown { reason: &'static str },
}
/// An implementation must honor action order, visibility and deterministic RNG.
/// Combat, logistics and ownership rules belong to an independently verified
/// predictive implementation, never patched into GameState from this crate.
pub trait ForwardModel: Send + Sync {
    fn predict(
        &self,
        observation: &PlayerObservation,
        candidate: &CandidatePlan,
    ) -> PlanningResult<ModelResult>;
}
pub struct MissingForwardModel;
impl ForwardModel for MissingForwardModel {
    fn predict(&self, _: &PlayerObservation, _: &CandidatePlan) -> PlanningResult<ModelResult> {
        Err(PlanningError::NotImplemented(
            "AI rules-faithful forward model",
        ))
    }
}
#[derive(Clone, Debug)]
pub struct BeliefScenario {
    /// Hypotheses inferred only from already-visible contact evidence.
    pub assumptions: Vec<Hypothesis>,
    pub evidence: &'static str,
}
/// Models uncertainty without privileged access to unseen enemy state.
/// Samples must be tagged with provenance and must never be presented as facts.
pub trait BeliefSampler: Send + Sync {
    fn sample(
        &self,
        observation: &PlayerObservation,
        max_scenarios: usize,
    ) -> PlanningResult<Vec<BeliefScenario>>;
}
pub struct MissingBeliefSampler;
impl BeliefSampler for MissingBeliefSampler {
    fn sample(&self, _: &PlayerObservation, _: usize) -> PlanningResult<Vec<BeliefScenario>> {
        Err(PlanningError::NotImplemented(
            "AI belief-state scenario sampling",
        ))
    }
}
