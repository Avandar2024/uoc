//! Errors at the boundary of validated domain values. Gameplay rule rejection is NOT a domain error.
use thiserror::Error;
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DomainError {
    #[error("malformed command payload: {reason}")]
    MalformedCommand { reason: &'static str },
    #[error("invalid identifier: {kind}")]
    InvalidIdentifier { kind: &'static str },
    #[error("invalid hex edge endpoints")]
    InvalidHexEdge,
}
pub type DomainResult<T> = Result<T, DomainError>;
