#![forbid(unsafe_code)]
//! Terrain and immutable vector-map topology. Dynamic ownership is simulation state.
pub mod error;
pub mod legacy_grid;
pub mod routing;
pub mod topology;
pub use error::SpatialError;
use std::collections::BTreeMap;
use uoc_domain::{HexEdge, HexId};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HexCoord {
    pub u: i32,
    pub v: i32,
} // Legacy uses `uv`; coordinate transform unverified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LandSea {
    Land,
    Sea,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerrainCell {
    pub id: HexId,
    pub coord: HexCoord,
    pub terrain_tag: String, // TODO: resolve terrain catalog from data assets
    /// None means unclassified; neither playability nor the tag implies land.
    pub land_sea: Option<LandSea>,
    pub elevation: i32,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EdgeFeatures {
    /// Raw legacy samples retain independent road and rail lines, including
    /// undefined-line markers. None means no vector layer was imported.
    pub vectors: Option<legacy_grid::LegacyEdgeSamples>,
    /// None means the optional beach layer was unavailable.
    pub beach: Option<bool>,
    pub river_kind: Option<String>,
    pub traffic_kind: Option<String>,
    pub bridge_kind: Option<String>, // Static baseline only; destruction is dynamic.
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HexMap {
    cells: BTreeMap<HexId, TerrainCell>,
    edges: BTreeMap<HexEdge, EdgeFeatures>,
    /// Reverse lookup for the *provided* coordinates. This is a bookkeeping index,
    /// not a claim about how legacy `uv` maps to neighbor geometry.
    coord_index: BTreeMap<(i32, i32), HexId>,
}
impl HexMap {
    /// Structural construction only. Adjacency is whatever the data declares:
    /// no axial offset convention, terrain code or movement rule is inferred here.
    pub fn from_parts(
        cells: BTreeMap<HexId, TerrainCell>,
        edges: BTreeMap<HexEdge, EdgeFeatures>,
    ) -> Result<Self, SpatialError> {
        let mut coord_index = BTreeMap::new();
        for (key, cell) in &cells {
            if *key != cell.id {
                return Err(SpatialError::CellIdentityMismatch);
            }
            if coord_index
                .insert((cell.coord.u, cell.coord.v), cell.id)
                .is_some()
            {
                return Err(SpatialError::DuplicateCoordinate);
            }
        }
        for edge in edges.keys() {
            if HexEdge::new(edge.low, edge.high) != Some(*edge)
                || !cells.contains_key(&edge.low)
                || !cells.contains_key(&edge.high)
            {
                return Err(SpatialError::InvalidEdge);
            }
        }
        Ok(Self {
            cells,
            edges,
            coord_index,
        })
    }
    pub fn cells(&self) -> &BTreeMap<HexId, TerrainCell> {
        &self.cells
    }
    pub fn edges(&self) -> &BTreeMap<HexEdge, EdgeFeatures> {
        &self.edges
    }
    /// Missing cells and cells without confirmed terrain both return None.
    pub fn land_sea(&self, id: HexId) -> Option<LandSea> {
        self.cells.get(&id)?.land_sea
    }
    pub fn has_hex(&self, id: HexId) -> bool {
        self.cells.contains_key(&id)
    }
    /// Reversible lookup for data that already carries both identifiers.
    pub fn coord_of(&self, id: HexId) -> Option<HexCoord> {
        self.cells.get(&id).map(|cell| cell.coord)
    }
    /// Reversible lookup for data that already carries both identifiers.
    pub fn id_at(&self, coord: HexCoord) -> Option<HexId> {
        self.coord_index.get(&(coord.u, coord.v)).copied()
    }
    pub fn len(&self) -> usize {
        self.cells.len()
    }
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
    pub fn empty_for_tests() -> Self {
        Self::default()
    }
}

/// Never assume axial neighbors until vector-map format has been studied.
pub fn neighbors(_map: &HexMap, _id: HexId) -> Result<[Option<HexId>; 6], SpatialError> {
    Err(SpatialError::UnverifiedCoordinateConvention)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cell(id: HexId, u: i32, v: i32) -> TerrainCell {
        TerrainCell {
            id,
            coord: HexCoord { u, v },
            terrain_tag: "synthetic-plain".into(),
            land_sea: None,
            elevation: 0,
        }
    }
    fn sample() -> HexMap {
        let cells = BTreeMap::from([
            (HexId(1), cell(HexId(1), 0, 0)),
            (HexId(2), cell(HexId(2), 1, 0)),
        ]);
        let edges = BTreeMap::from([(
            HexEdge::new(HexId(1), HexId(2)).unwrap(),
            EdgeFeatures::default(),
        )]);
        HexMap::from_parts(cells, edges).unwrap()
    }
    #[test]
    fn coordinates_round_trip_in_both_directions() {
        let map = sample();
        for (id, cell) in map.cells() {
            assert_eq!(map.coord_of(*id), Some(cell.coord));
            assert_eq!(map.id_at(cell.coord), Some(*id));
        }
        assert_eq!(map.coord_of(HexId(99)), None);
        assert_eq!(map.id_at(HexCoord { u: 99, v: 99 }), None);
    }
    #[test]
    fn duplicate_coordinates_are_rejected() {
        let cells = BTreeMap::from([
            (HexId(1), cell(HexId(1), 0, 0)),
            (HexId(2), cell(HexId(2), 0, 0)),
        ]);
        assert_eq!(
            HexMap::from_parts(cells, BTreeMap::new()),
            Err(SpatialError::DuplicateCoordinate)
        );
    }
    #[test]
    fn cell_identity_must_match_its_key() {
        let cells = BTreeMap::from([(HexId(1), cell(HexId(2), 0, 0))]);
        assert_eq!(
            HexMap::from_parts(cells, BTreeMap::new()),
            Err(SpatialError::CellIdentityMismatch)
        );
    }
    #[test]
    fn edges_must_reference_existing_cells() {
        let cells = BTreeMap::from([(HexId(1), cell(HexId(1), 0, 0))]);
        let edges = BTreeMap::from([(
            HexEdge::new(HexId(1), HexId(2)).unwrap(),
            EdgeFeatures::default(),
        )]);
        assert_eq!(
            HexMap::from_parts(cells, edges),
            Err(SpatialError::InvalidEdge)
        );
    }
    #[test]
    fn reject_noncanonical_edges_before_topology_construction() {
        let map = sample();
        for high in [HexId(1), HexId(2)] {
            let edge = HexEdge {
                low: HexId(2),
                high,
            };
            let mut edges = map.edges().clone();
            edges.insert(edge, EdgeFeatures::default());
            assert_eq!(
                HexMap::from_parts(map.cells().clone(), edges),
                Err(SpatialError::InvalidEdge)
            );
        }
    }

    #[test]
    fn declared_edges_become_a_bidirectional_topology() {
        let graph = sample().to_topology().unwrap();
        assert_eq!(graph.node_count(), 2);
        assert_eq!(graph.arc_count(), 2);
        let edge = HexEdge::new(HexId(1), HexId(2)).unwrap();
        assert_eq!(
            graph.neighbors(HexId(1)).unwrap().collect::<Vec<_>>(),
            vec![(HexId(2), edge)]
        );
        assert_eq!(
            graph.neighbors(HexId(2)).unwrap().collect::<Vec<_>>(),
            vec![(HexId(1), edge)]
        );
    }
}
