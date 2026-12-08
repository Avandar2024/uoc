#![forbid(unsafe_code)]
//! Stateless supply routing inputs/results; simulation owns live supply objects.
pub mod error;
pub mod hq_area;
pub mod supply_certificate;
pub mod supply_cost;
pub mod supply_frontier;
pub mod supply_label;
pub mod supply_network;
pub mod supply_search;
pub mod trucks;
pub use error::*;
use std::collections::{BTreeMap, BTreeSet};
use uoc_domain::{FactionId, HexEdge, HexId};
use uoc_numerics::scalar::{Disruption, EdgePassability};
use uoc_spatial::{HexMap, routing::EdgeCostPolicy, topology::CsrTopology};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogisticsQuery {
    pub faction: FactionId,
    pub controlled: BTreeSet<HexId>,
    pub usable_bridges: BTreeSet<HexEdge>,
    pub blocked_hexes: BTreeSet<HexId>,
    pub weather_tags: BTreeMap<HexId, String>,
    pub supply_origins: Vec<HexId>,
    pub hubs: BTreeMap<HexId, u32>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogisticsField {
    pub reachable_hexes: BTreeSet<HexId>,
    pub disruption: BTreeMap<HexId, i32>,
    pub paths: BTreeMap<HexId, Vec<HexId>>,
}

/// TODO: port original supply_cost/RouterSupply incl weather, rivers, road, rail, stragglers.
pub fn compute_supply(
    _map: &HexMap,
    _query: &LogisticsQuery,
) -> Result<LogisticsField, LogisticsError> {
    Err(LogisticsError::NotImplemented)
}

/// Supply policy is explicit: it cannot read hidden GameState and must decide special cases.
pub trait SupplyCostPolicy: EdgeCostPolicy {
    fn local_disruption(&self, at: HexId) -> Result<Disruption, LogisticsError>;
}

/// An alternative topology-aware entry point. Baseline remains unimplemented until verified.
pub fn compute_supply_on_topology(
    _map: &HexMap,
    _graph: &CsrTopology,
    _query: &LogisticsQuery,
    _policy: &dyn SupplyCostPolicy,
) -> Result<LogisticsField, LogisticsError> {
    Err(LogisticsError::NotImplemented)
}

// Supply does not assume that `movement` or `disruption` are lexicographically ordered.
#[allow(dead_code)]
fn _document_passability(_passability: EdgePassability) {}
