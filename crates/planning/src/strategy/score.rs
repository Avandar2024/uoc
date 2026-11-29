//! Auditable fixed-point plan scoring. No hidden enemy state and no floats.
//! Any actual combat/turn/supply prediction must be supplied by an implementer.
use super::candidate::CandidatePlan;
use crate::board::BoardQuery;
use crate::error::{EvaluationError, EvaluationResult};
use uoc_observation::PlayerObservation;

pub struct EvaluationContext<'a> {
    pub observed: &'a PlayerObservation,
    pub board: &'a dyn BoardQuery,
    pub horizon_turns: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlanScore(pub i64);
/// Contributions are descriptive, not guessed heuristic weights.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScoreBreakdown {
    pub value: PlanScore,
    pub rationale: Vec<(&'static str, i64)>,
}
impl ScoreBreakdown {
    pub fn checked_sum(terms: Vec<(&'static str, i64)>) -> EvaluationResult<Self> {
        let mut total = 0i64;
        for (_, part) in &terms {
            total = total
                .checked_add(*part)
                .ok_or(EvaluationError::ScoreOverflow)?;
        }
        Ok(Self {
            value: PlanScore(total),
            rationale: terms,
        })
    }
}
/// `Ok(None)` means "cannot evaluate with available visible evidence", NOT zero.
pub trait PlanEvaluator: Send + Sync {
    fn evaluate(
        &self,
        context: EvaluationContext<'_>,
        bundle: &[&CandidatePlan],
    ) -> EvaluationResult<Option<ScoreBreakdown>>;
}
pub struct MissingPlanEvaluator;
impl PlanEvaluator for MissingPlanEvaluator {
    fn evaluate(
        &self,
        _: EvaluationContext<'_>,
        _: &[&CandidatePlan],
    ) -> EvaluationResult<Option<ScoreBreakdown>> {
        Err(EvaluationError::NotImplemented)
    }
}
