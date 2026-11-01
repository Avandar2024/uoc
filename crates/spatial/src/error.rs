//! Typed structural and routing errors; blocked routes are Ok(None), not Err.
use thiserror::Error;
use uoc_domain::HexId;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum SpatialError {
    #[error("hex coordinate convention is not yet verified")]
    UnverifiedCoordinateConvention,
    #[error("hex {0:?} is not in the map")]
    MissingHex(HexId),
    #[error("invalid edge geometry")]
    InvalidEdge,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum TopologyError {
    #[error("CSR node ids are not strictly ordered")]
    NodeOrder,
    #[error("CSR offset vector length must equal node count plus one")]
    OffsetsLength,
    #[error("CSR row offsets are inconsistent")]
    InvalidOffsets,
    #[error("CSR contains an out-of-range target index")]
    InvalidTarget,
    #[error("CSR arc edge does not match its endpoints")]
    InvalidEdge,
    #[error("CSR row arcs are duplicated or out of order")]
    ArcOrder,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum RoutingError {
    #[error("route search is not implemented")]
    NotImplemented,
    #[error("route has an invalid start or destination")]
    InvalidEndpoint,
    #[error("route label ordering has not been verified")]
    AmbiguousCostOrder,
    #[error("invalid route cost")]
    InvalidCost,
    #[error("routing topology failed validation: {0}")]
    Topology(#[from] TopologyError),
}
pub type SpatialResult<T> = Result<T, SpatialError>;
pub type TopologyResult<T> = Result<T, TopologyError>;
pub type RoutingResult<T> = Result<T, RoutingError>;

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error as _;
    #[test]
    fn routing_preserves_topology_source() {
        let error: RoutingError = TopologyError::InvalidOffsets.into();
        assert!(error.source().is_some());
        assert!(matches!(error, RoutingError::Topology(TopologyError::InvalidOffsets)));
    }
}
