//! Errors in public display projections; never represent a simulation rule decision.
use thiserror::Error;
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ProjectionError {
    #[error("observation frame is unavailable")]
    MissingObservation,
    #[error("incoming observation revision {incoming} precedes current {current}")]
    StaleFrame { incoming: u64, current: u64 },
    #[error("observation viewer changed without clearing old view")]
    ViewerChanged,
    #[error("two different observations have the same revision")]
    SameRevisionChanged,
    #[error("view entity mapping is inconsistent")]
    EntityMappingInvariant,
    #[error("projection system is not implemented")]
    NotImplemented,
}
pub type ProjectionResult<T> = Result<T, ProjectionError>;
