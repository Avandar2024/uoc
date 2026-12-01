//! Authoritative failures. A rule rejection is never an internal state corruption.
use thiserror::Error;
use uoc_domain::{HexId, UnitId};

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum RuleRejection {
    #[error("action is not valid in the current phase")]
    InvalidPhase,
    #[error("unit is not eligible for this action")]
    UnitIneligible,
    #[error("route is not legal")]
    IllegalRoute,
    #[error("insufficient action resources")]
    InsufficientResources,
    #[error("truck allocations contain a duplicate position")]
    DuplicateTruckPosition,
    #[error("truck allocation position is not owned by the active faction")]
    TruckPositionNotOwned,
    #[error("cannot add a truck at a non-positionable hex")]
    TruckPositionNotPositionable,
    #[error("cannot add a truck at a position with stragglers")]
    TruckPositionHasStragglers,
    #[error("supply hub has no space for another truck")]
    SupplyHubFull,
    #[error("position is not eligible for truck supply deployment")]
    TruckPositionNotSupplied,
    #[error("no supply hub exists at the requested position")]
    NoSupplyHub,
    #[error("requested unit does not exist: {0:?}")]
    UnknownUnit(UnitId),
    #[error("requested hex does not exist: {0:?}")]
    UnknownHex(HexId),
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum SimulationError {
    #[error("unimplemented rule: {0}")]
    NotImplemented(&'static str),
    #[error("unsupported action: {0}")]
    UnsupportedAction(String),
    #[error("action is invalid in the current phase")]
    InvalidPhase,
    #[error("stale command: expected revision {expected}, actual {actual}")]
    StaleCommand { expected: u64, actual: u64 },
    #[error("state delta invariant violated: {0}")]
    InvalidPatch(&'static str),
    #[error("action is not authorized")]
    PermissionDenied,
    #[error("game rule rejected action: {0}")]
    Rejected(#[from] RuleRejection),
    #[error("scenario is not valid: {0}")]
    InvalidScenario(#[from] uoc_scenario::ScenarioValidationError),
    #[error("simulation invariant violated: {reason}")]
    InvariantViolation { reason: &'static str },
    #[error("state revision overflow")]
    RevisionOverflow,
    #[error("logistics subsystem failed: {0}")]
    Logistics(#[from] uoc_logistics::LogisticsError),
    #[error("spatial subsystem failed: {0}")]
    Spatial(#[from] uoc_spatial::SpatialError),
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ObservationError {
    #[error("unknown observing faction")]
    UnknownFaction,
    #[error("visibility projection invariant violated: {reason}")]
    ProjectionInvariant { reason: &'static str },
}
pub type SimulationResult<T> = Result<T, SimulationError>;
pub type ViewResult<T> = Result<T, ObservationError>;
