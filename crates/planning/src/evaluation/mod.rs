//! Analysis providers mirror legacy evaluation/Board children, but require a filtered
//! view. None may inspect the opponent's hidden supply, orders, units or action points.
use crate::error::{EvaluationError, EvaluationResult};
use uoc_numerics::scalar::EvaluationScore;
use uoc_observation::PlayerObservation;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvaluationDomain {
    Objectives,
    Targets,
    OwnUnits,
    EnemyContacts,
    OwnHq,
    OwnSupply,
    EstimatedEnemySupply,
    Territory,
    Fronts,
}
#[derive(Clone, Debug)]
pub struct WeightedEvaluation {
    pub domain: EvaluationDomain,
    pub score: EvaluationScore,
    pub explanation: &'static str,
}
/// Lexicographic and weighted comparisons must be implemented only after inspecting
/// legacy `playbook.helpers`, `evaluation.targets` and AI config parameters.
pub trait Evaluator: Send + Sync {
    fn assess(&self, obs: &PlayerObservation) -> EvaluationResult<Vec<WeightedEvaluation>>;
}
pub struct MissingEvaluator;
impl Evaluator for MissingEvaluator {
    fn assess(&self, _obs: &PlayerObservation) -> EvaluationResult<Vec<WeightedEvaluation>> {
        Err(EvaluationError::NotImplemented)
    }
}
