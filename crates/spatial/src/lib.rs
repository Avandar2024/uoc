#![forbid(unsafe_code)]
//! Terrain and immutable vector-map topology. Dynamic ownership is simulation state.
pub mod error;
pub mod topology;
pub mod routing;
pub use error::SpatialError;
use std::collections::BTreeMap;
use uoc_domain::{HexEdge, HexId};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HexCoord { pub u: i32, pub v: i32 } // Legacy uses `uv`; coordinate transform unverified.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerrainCell {
    pub id: HexId,
    pub coord: HexCoord,
    pub terrain_tag: String, // TODO: resolve terrain catalog from data assets
    pub elevation: i32,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EdgeFeatures {
    pub river_kind: Option<String>,
    pub traffic_kind: Option<String>,
    pub bridge_kind: Option<String>, // Static baseline only; destruction is dynamic.
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HexMap {
    cells: BTreeMap<HexId, TerrainCell>,
    edges: BTreeMap<HexEdge, EdgeFeatures>,
}
impl HexMap {
    pub fn cells(&self) -> &BTreeMap<HexId, TerrainCell> { &self.cells }
    pub fn edges(&self) -> &BTreeMap<HexEdge, EdgeFeatures> { &self.edges }
    pub fn has_hex(&self, id: HexId) -> bool { self.cells.contains_key(&id) }
    pub fn empty_for_tests() -> Self { Self::default() }
}

/// Never assume axial neighbors until vector-map format has been studied.
pub fn neighbors(_map: &HexMap, _id: HexId) -> Result<[Option<HexId>; 6], SpatialError> {
    Err(SpatialError::UnverifiedCoordinateConvention)
}
