//! Failure means a contract or computation failed; an absent viable mission is `Ok(None)`.
use thiserror::Error;
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum EvaluationError {
    #[error("evaluation model has not been implemented")]
    NotImplemented,
    #[error("visible evidence required for evaluation is unavailable")]
    MissingEvidence,
    #[error("score overflow")]
    ScoreOverflow,
}
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum PlanningError {
    #[error("AI behavior is not implemented: {0}")]
    NotImplemented(&'static str),
    #[error("required visible information unavailable")]
    MissingObservation,
    #[error("candidate violates planner contract: {reason}")]
    InvalidCandidate { reason: &'static str },
    #[error("feedback did not match the pending AI proposal")]
    UnexpectedFeedback,
    #[error("feedback revision must be greater than the proposed revision")]
    InvalidRevision,
    #[error("observation viewer changed while plan is active")]
    ViewerChanged,
    #[error("observation revision is older than the last accepted revision")]
    RegressiveObservation,
    #[error("budget must allow at least one search node")]
    InvalidBudget,
    #[error("evaluation failed: {0}")]
    Evaluation(#[from] EvaluationError),
}
pub type PlanningResult<T> = Result<T, PlanningError>;
pub type EvaluationResult<T> = Result<T, EvaluationError>;
