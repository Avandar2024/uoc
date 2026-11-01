#![forbid(unsafe_code)]
//! Scenario documents, variants and initial conditions (not runtime game state).
pub mod error;
pub use error::*;
use std::collections::{BTreeMap, BTreeSet};
use uoc_domain::{FactionId, HexId, ScenarioId, UnitId};
use uoc_spatial::HexMap;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioDefinition {
    pub id: ScenarioId,
    pub map_name: String,
    pub map: HexMap,
    pub turn_sequence: Vec<FactionId>,
    pub playable_hexes: BTreeSet<HexId>,
    pub initial_ownership: BTreeMap<HexId, Option<FactionId>>,
    pub initial_fow: BTreeMap<FactionId, BTreeSet<HexId>>,
    pub deployment_enabled: BTreeMap<FactionId, bool>,
    pub initial_units: Vec<InitialUnit>,
    pub variants: Vec<ScenarioVariant>,
    pub balance: ScenarioParameters,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InitialUnit { pub legacy_id: UnitId, pub type_name: String, pub at: HexId }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioVariant { pub name: String, pub changes_ref: String }
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScenarioParameters {
    pub weather_hint: Option<String>,
    pub environment: Option<String>,
    pub turn_limit: Option<u32>,
    pub raw_config_ref: Option<String>, // prevents inventing poorly understood constants
}

/// TODO: main.yml, playable/own/fow npz, map vector data, variants, validation.
pub fn import_legacy_scenario(_root: &std::path::Path) -> Result<ScenarioDefinition, ScenarioImportError> {
    Err(ScenarioImportError::NotImplemented)
}

#[cfg(test)]
mod error_tests;
