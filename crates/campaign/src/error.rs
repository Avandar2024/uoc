//! Campaign transitions are separate from battle GameState failures.
use thiserror::Error;
use uoc_domain::ScenarioId;
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum CampaignError {
    #[error("campaign progression is not implemented")]
    NotImplemented,
    #[error("battle outcome is invalid for current campaign")]
    InvalidOutcome,
    #[error("scenario {0:?} is not part of this campaign")]
    UnknownScenario(ScenarioId),
    #[error("campaign transition violates progression rules")]
    InvalidProgression,
    #[error("campaign state inconsistent: {reason}")]
    InvariantViolation { reason: &'static str },
}
pub type CampaignResult<T> = Result<T, CampaignError>;
