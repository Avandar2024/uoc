//! Analysis providers mirror legacy evaluation/Board children, but require a filtered
//! view. None may inspect the opponent's hidden supply, orders, units or action points.
use uoc_observation::PlayerObservation;
use uoc_numerics::scalar::EvaluationScore;
use crate::error::{EvaluationError,EvaluationResult};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvaluationDomain {
    Objectives, Targets, OwnUnits, EnemyContacts, OwnHq,
    OwnSupply, EstimatedEnemySupply, Territory, Fronts,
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
    fn assess(&self, obs:&PlayerObservation) -> EvaluationResult<Vec<WeightedEvaluation>>;
}
pub struct MissingEvaluator;
impl Evaluator for MissingEvaluator {
    fn assess(&self, _obs:&PlayerObservation)->EvaluationResult<Vec<WeightedEvaluation>> {
        Err(EvaluationError::NotImplemented)
    }
}
