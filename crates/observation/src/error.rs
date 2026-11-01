//! Errors validating *already filtered* view data; no access to hidden authority state.
use thiserror::Error;
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ObservationDataError {
    #[error("duplicate visible object of type {kind}")]
    DuplicateObject { kind: &'static str },
    #[error("inconsistent visible data: {reason}")]
    InvalidVisibleData { reason: &'static str },
}
pub type ObservationResult<T> = Result<T, ObservationDataError>;
