//! Scenario import errors are for *data or I/O*; do not assume incomplete source rules.
use std::{io, path::PathBuf};
use thiserror::Error;
use uoc_domain::{FactionId, HexId, SupplyHubId, SupplySourceId, UnitId};
use uoc_spatial::error::TopologyError;

/// Fail-closed structural validation of a scenario document.
/// These are data-consistency failures, NOT gameplay rule decisions.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ScenarioValidationError {
    #[error("invalid or duplicate initial HQ {0:?}")]
    InvalidHq(uoc_domain::HqId),
    #[error("unit {0:?} references missing or foreign HQ {1:?}")]
    InvalidUnitHq(UnitId, uoc_domain::HqId),
    #[error("scenario turn sequence is empty")]
    EmptyTurnSequence,
    #[error("scenario turn sequence has {0} factions; the source game is strictly two-phase")]
    UnsupportedFactionCount(usize),
    #[error("turn sequence lists faction {0:?} more than once")]
    DuplicateFaction(FactionId),
    #[error("scenario declares no playable hexes")]
    NoPlayableHexes,
    #[error("playable hex {0:?} is not on the map")]
    UnknownPlayableHex(HexId),
    #[error("ownership references unknown hex {0:?}")]
    UnknownOwnedHex(HexId),
    #[error("fog data references unknown hex {0:?}")]
    UnknownFowHex(HexId),
    #[error("faction {0:?} is referenced but absent from the turn sequence")]
    UnknownFaction(FactionId),
    #[error("initial unit {0:?} is listed more than once")]
    DuplicateUnit(UnitId),
    #[error("initial unit id must be positive")]
    InvalidUnitId,
    #[error("multiple initial units occupy hex {0:?}")]
    DuplicateUnitHex(HexId),
    #[error("initial unit {0:?} is outside the playable area at {1:?}")]
    UnplayableUnitHex(UnitId, HexId),
    #[error("initial HQ {0:?} is outside the playable area at {1:?}")]
    UnplayableHqHex(uoc_domain::HqId, HexId),
    #[error("initial supply hub {0:?} is listed more than once")]
    DuplicateSupplyHub(SupplyHubId),
    #[error("multiple initial supply hubs occupy hex {0:?}")]
    DuplicateSupplyHubHex(HexId),
    #[error("initial supply hub {0:?} is placed on unknown hex {1:?}")]
    UnknownSupplyHubHex(SupplyHubId, HexId),
    #[error("initial supply hub id must be positive")]
    InvalidSupplyHubId,
    #[error("initial supply hub {0:?} has an invalid truck count")]
    InvalidSupplyHubTrucks(SupplyHubId),
    #[error("initial supply hub {0:?} has an invalid value")]
    InvalidSupplyHubValue(SupplyHubId),
    #[error("initial supply source {0:?} is listed more than once")]
    DuplicateSupplySource(SupplySourceId),
    #[error("initial supply source id must be positive")]
    InvalidSupplySourceId,
    #[error("initial supply source {0:?} has an invalid value")]
    InvalidSupplySourceValue(SupplySourceId),
    #[error("initial supply source {0:?} is placed on unknown hex {1:?}")]
    UnknownSupplySourceHex(SupplySourceId, HexId),
    #[error("initial phase supply value for {0:?} is outside 0..=100")]
    InvalidPhaseSupplyValue(FactionId),
    #[error("initial map objects do not match the scenario map or each other")]
    InvalidMapObjects,
    #[error("initial unit {0:?} is placed on unknown hex {1:?}")]
    UnknownUnitHex(UnitId, HexId),
    #[error("initial unit {0:?} has no type name")]
    EmptyUnitType(UnitId),
    #[error("scenario turn limit must be positive when present")]
    ZeroBaseNumTurns,
}

#[derive(Debug, Error)]
pub enum ScenarioImportError {
    #[error("legacy scenario import is not implemented")]
    NotImplemented,
    #[error("missing scenario asset: {0}")]
    MissingAsset(String),
    #[error("unsupported scenario format: {0}")]
    UnsupportedFormat(String),
    #[error("scenario data is malformed: {reason}")]
    InvalidData { reason: &'static str },
    #[error("scenario YAML is invalid: {0}")]
    Yaml(#[from] serde_yaml_ng::Error),
    #[error("scenario data failed structural validation: {0}")]
    Validation(#[from] ScenarioValidationError),
    #[error("failed to access scenario file {path:?}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("scenario topology is invalid: {0}")]
    Topology(#[from] TopologyError),
    #[error("scenario grid is invalid: {0}")]
    LegacyGrid(#[from] uoc_spatial::error::LegacyGridError),
}
pub type ScenarioResult<T> = Result<T, ScenarioImportError>;
