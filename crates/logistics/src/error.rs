//! Distinguish unreachable supply from invalid network or unsupported policy.
use thiserror::Error;
use uoc_spatial::error::{RoutingError, TopologyError};
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LogisticsError {
    #[error("supply calculation is not implemented")]
    NotImplemented,
    #[error("invalid logistics input")]
    InvalidInput,
    #[error("supply network violates its invariants: {reason}")]
    InvalidNetwork { reason: &'static str },
    #[error("supply cost semantics are not verified")]
    UnverifiedCostPolicy,
    #[error("routing failed: {0}")]
    Routing(#[from] RoutingError),
    #[error("topology invalid: {0}")]
    Topology(#[from] TopologyError),
}
pub type LogisticsResult<T> = Result<T, LogisticsError>;
