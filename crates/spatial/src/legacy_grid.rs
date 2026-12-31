//! Explicit legacy UV grid adapter; IDs are local to one grid and dimensions.
//!
//! UV bounds and direction tables: `tools/map/decompiled_hexmap.py:30-62`.
//! NumPy terrain uses `terrain.item(uv)` (vector_map_base.py:359,389-396).
//! The linear HexId assignment below is scaffold-owned, not a legacy identifier.

use uoc_kernel::{index, neighbor, raster_edge};

use crate::error::LegacyGridError;
use crate::topology::CsrTopology;
use rayon::prelude::*;
use std::io::{Read, Seek};
use uoc_domain::{HexEdge, HexId};
use uoc_numerics::control_raster::ControlRaster;
use uoc_numerics::legacy_hex_geometry::LegacyHexGeometry;
use uoc_numerics::terrain_raster::TerrainRaster;
use uoc_numerics::vector_raster::{
    BeachRaster, RiverRaster, TrafficRaster, TrafficRasterKind, VectorSample,
};

const PARALLEL_TOPOLOGY_MIN_CELLS: usize = 16_384;
const TOPOLOGY_BATCH_CELLS: usize = 32_768;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegacyUv {
    pub u: usize,
    pub v: usize,
}

/// Index into a legacy `(u, v, 3)` hexside raster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegacyUvt {
    pub u: usize,
    pub v: usize,
    pub t: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegacyGrid {
    width: usize,
    height: usize,
    count: usize,
}

/// A grid with the explicit radius from the same selected map metadata.
#[derive(Clone, Copy, Debug)]
pub struct LegacyMapGeometry {
    grid: LegacyGrid,
    geometry: LegacyHexGeometry,
}
impl LegacyMapGeometry {
    pub fn new(grid: LegacyGrid, radius: f64) -> Result<Self, LegacyGridError> {
        let (width, height) = grid.shape();
        Ok(Self {
            grid,
            geometry: LegacyHexGeometry::new(width, height, radius)?,
        })
    }
    pub fn cell(&self, point: [f64; 2]) -> Result<HexId, LegacyGridError> {
        let (u, v) = self.geometry.cell(point)?;
        self.grid.id(LegacyUv { u, v })
    }
    pub fn edge(&self, point: [f64; 2]) -> Result<HexEdge, LegacyGridError> {
        let (u, v, side) = self.geometry.cell_and_side(point)?;
        let from = self.grid.id(LegacyUv { u, v })?;
        let to = self.grid.neighbors(from)?[side].ok_or(LegacyGridError::EdgeOutsideRaster)?;
        // Both endpoints are legal. Raster storage is resolved separately.
        HexEdge::new(from, to).ok_or(LegacyGridError::NonAdjacent)
    }
}

/// A grid and its matching terrain raster, kept together to prevent dimension
/// mismatches. Undefined cells remain unknown and do not become water or land.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyTerrainGrid {
    grid: LegacyGrid,
    raster: TerrainRaster,
}

/// Initial scenario arrays, paired with the grid that defines their IDs.
#[derive(Clone, Debug)]
pub struct LegacyControlGrid {
    grid: LegacyGrid,
    raster: ControlRaster,
}

impl LegacyControlGrid {
    pub fn read_npz(
        grid: LegacyGrid,
        playable: impl Read + Seek,
        owner: impl Read + Seek,
    ) -> Result<Self, LegacyGridError> {
        Self::from_raster(grid, ControlRaster::read_npz(playable, owner)?)
    }

    pub fn read_parquet(
        grid: LegacyGrid,
        playable: std::fs::File,
        owner: std::fs::File,
    ) -> Result<Self, LegacyGridError> {
        Self::from_raster(grid, ControlRaster::read_parquet(playable, owner)?)
    }

    fn from_raster(grid: LegacyGrid, raster: ControlRaster) -> Result<Self, LegacyGridError> {
        if raster.shape() != grid.shape() {
            return Err(LegacyGridError::RasterShapeMismatch);
        }
        Ok(Self { grid, raster })
    }

    pub fn grid(&self) -> LegacyGrid {
        self.grid
    }

    pub fn sample(&self, id: HexId) -> Result<(bool, u8), LegacyGridError> {
        let uv = self.grid.uv(id)?;
        Ok(self.raster.sample(uv.u, uv.v)?)
    }
}

/// Validated static edge data for one grid. Samples retain source line IDs and
/// ambiguity markers; they do not include live bridge or traffic changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyVectorGrid {
    grid: LegacyGrid,
    river: RiverRaster,
    road: TrafficRaster,
    rail: TrafficRaster,
    beaches: Option<BeachRaster>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegacyEdgeSamples {
    pub river: VectorSample,
    pub road: VectorSample,
    pub rail: VectorSample,
}

impl LegacyVectorGrid {
    /// The three inputs are trusted local NPZ archives; decoding is not capped.
    pub fn read_npz(
        grid: LegacyGrid,
        river: impl Read + Seek,
        road: impl Read + Seek,
        rail: impl Read + Seek,
    ) -> Result<Self, LegacyGridError> {
        let river = RiverRaster::read_npz(river)?;
        let road = TrafficRaster::read_npz(road, TrafficRasterKind::Road)?;
        let rail = TrafficRaster::read_npz(rail, TrafficRasterKind::Rail)?;
        Self::from_rasters(grid, river, road, rail)
    }

    /// Read the three converted static hexside layers for a single map.
    pub fn read_parquet(
        grid: LegacyGrid,
        river: std::fs::File,
        road: std::fs::File,
        rail: std::fs::File,
    ) -> Result<Self, LegacyGridError> {
        Self::from_rasters(
            grid,
            RiverRaster::read_parquet(river)?,
            TrafficRaster::read_parquet(road, TrafficRasterKind::Road)?,
            TrafficRaster::read_parquet(rail, TrafficRasterKind::Rail)?,
        )
    }

    fn from_rasters(
        grid: LegacyGrid,
        river: RiverRaster,
        road: TrafficRaster,
        rail: TrafficRaster,
    ) -> Result<Self, LegacyGridError> {
        if river.shape() != grid.shape()
            || road.shape() != grid.shape()
            || rail.shape() != grid.shape()
        {
            return Err(LegacyGridError::RasterShapeMismatch);
        }
        Ok(Self {
            grid,
            river,
            road,
            rail,
            beaches: None,
        })
    }

    pub fn with_beaches_parquet(mut self, file: std::fs::File) -> Result<Self, LegacyGridError> {
        let beaches = BeachRaster::read_parquet(file)?;
        if beaches.shape() != self.grid.shape() {
            return Err(LegacyGridError::RasterShapeMismatch);
        }
        self.beaches = Some(beaches);
        Ok(self)
    }

    pub fn grid(&self) -> LegacyGrid {
        self.grid
    }

    /// None means a beach layer was not provided.
    pub fn beach_between(&self, from: HexId, to: HexId) -> Result<Option<bool>, LegacyGridError> {
        self.beach_at(self.grid.sample_uvt(from, to)?)
    }

    fn beach_at(&self, LegacyUvt { u, v, t }: LegacyUvt) -> Result<Option<bool>, LegacyGridError> {
        self.beaches
            .as_ref()
            .map(|beaches| beaches.has_beach(u, v, t).map_err(LegacyGridError::from))
            .transpose()
    }

    pub fn edge(&self, from: HexId, to: HexId) -> Result<LegacyEdgeSamples, LegacyGridError> {
        self.samples_at(self.grid.sample_uvt(from, to)?)
    }

    /// Resolve the stored side once for all static raster layers. Bridge
    /// declarations come from the scenario's map objects, not these rasters.
    pub fn edge_features(&self, edge: HexEdge) -> Result<crate::EdgeFeatures, LegacyGridError> {
        let side = self.grid.sample_uvt(edge.low, edge.high)?;
        Ok(crate::EdgeFeatures {
            vectors: Some(self.samples_at(side)?),
            beach: self.beach_at(side)?,
            ..Default::default()
        })
    }

    fn samples_at(
        &self,
        LegacyUvt { u, v, t }: LegacyUvt,
    ) -> Result<LegacyEdgeSamples, LegacyGridError> {
        Ok(LegacyEdgeSamples {
            river: self.river.sample(u, v, t)?,
            road: self.road.sample(u, v, t)?,
            rail: self.rail.sample(u, v, t)?,
        })
    }
}

impl LegacyTerrainGrid {
    pub fn read_npz(reader: impl Read + Seek, max_cells: usize) -> Result<Self, LegacyGridError> {
        Self::from_raster(TerrainRaster::read_npz(reader)?, max_cells)
    }

    /// Load the converted terrain and mask directly from the selected Parquet asset.
    pub fn read_parquet(file: std::fs::File, max_cells: usize) -> Result<Self, LegacyGridError> {
        Self::from_raster(TerrainRaster::read_parquet(file)?, max_cells)
    }

    fn from_raster(raster: TerrainRaster, max_cells: usize) -> Result<Self, LegacyGridError> {
        let (width, height) = raster.shape();
        let grid = LegacyGrid::new(width, height, max_cells)?;
        Ok(Self { grid, raster })
    }

    pub fn grid(&self) -> LegacyGrid {
        self.grid
    }

    pub fn resolved_code_at(&self, id: HexId) -> Result<u8, LegacyGridError> {
        let LegacyUv { u, v } = self.grid.uv(id)?;
        Ok(self.raster.resolved_code_at(u, v)?)
    }

    pub fn code_at(&self, id: HexId) -> Result<Option<u8>, LegacyGridError> {
        self.grid.terrain_code(&self.raster, id)
    }
}

impl LegacyGrid {
    /// `max_cells` is a caller-supplied resource limit, not a game rule.
    pub fn new(width: usize, height: usize, max_cells: usize) -> Result<Self, LegacyGridError> {
        let count = index::cell_count(width, height, max_cells)
            .ok_or(LegacyGridError::InvalidDimensions)?;
        Ok(Self {
            width,
            height,
            count,
        })
    }

    pub fn shape(self) -> (usize, usize) {
        (self.width, self.height)
    }

    pub fn id(self, uv: LegacyUv) -> Result<HexId, LegacyGridError> {
        if uv.u >= self.width || uv.v >= self.height {
            return Err(LegacyGridError::OutOfBounds);
        }
        let index =
            index::encode(uv.u, uv.v, self.height).ok_or(LegacyGridError::InvalidDimensions)?;
        Ok(HexId(
            u32::try_from(index).map_err(|_| LegacyGridError::InvalidDimensions)?,
        ))
    }

    fn checked_index(self, id: HexId) -> Result<usize, LegacyGridError> {
        let index = usize::try_from(id.0).map_err(|_| LegacyGridError::OutOfBounds)?;
        if index >= self.count {
            return Err(LegacyGridError::OutOfBounds);
        }
        Ok(index)
    }

    pub fn uv(self, id: HexId) -> Result<LegacyUv, LegacyGridError> {
        let index = self.checked_index(id)?;
        let (u, v) = index::decode(index, self.height).ok_or(LegacyGridError::InvalidDimensions)?;
        Ok(LegacyUv { u, v })
    }

    /// Six source-ordered neighbors; outside-grid positions are None.
    pub fn neighbors(self, id: HexId) -> Result<[Option<HexId>; 6], LegacyGridError> {
        let uv = self.uv(id)?;
        Ok(neighbor::all_ids(uv.u, uv.v, self.width, self.height).map(|id| id.map(HexId)))
    }

    /// Only vector array reads use NumPy indexing. The first column's vertical
    /// edges have source key (-1, min_v, 0), so item() reads the last column.
    /// This storage address is never an endpoint or a bridge/action UVT.
    /// See hexmap.py:108-123 and vector_map_base.py:459-460,497-502.
    fn sample_uvt(self, from: HexId, to: HexId) -> Result<LegacyUvt, LegacyGridError> {
        match self.edge_uvt(from, to) {
            Err(LegacyGridError::EdgeOutsideRaster) => {
                let a = self.uv(from)?;
                let b = self.uv(to)?;
                if a.u != 0 || b.u != 0 || a.v.abs_diff(b.v) != 1 {
                    return Err(LegacyGridError::EdgeOutsideRaster);
                }
                Ok(LegacyUvt {
                    u: self.width - 1,
                    v: a.v.min(b.v),
                    t: 0,
                })
            }
            other => other,
        }
    }

    /// Map adjacent cells to the shared hexside index. Source jump tables:
    /// `tools/map/decompiled_hexmap.py:108-123`. Negative boundary indices are
    /// rejected rather than silently adopting NumPy's negative-index wrapping.
    pub fn edge_uvt(self, from: HexId, to: HexId) -> Result<LegacyUvt, LegacyGridError> {
        let from = self.checked_index(from)?;
        let to = self.checked_index(to)?;
        let ((u, v), (x, y)) = index::decode_neighbor_columns(from, to, self.height)
            .ok_or(LegacyGridError::NonAdjacent)?;
        let side = neighbor::direction(u, v, x, y).ok_or(LegacyGridError::NonAdjacent)?;
        let (u, v, t) = raster_edge::encode(u, v, self.width, self.height, side)
            .ok_or(LegacyGridError::EdgeOutsideRaster)?;
        Ok(LegacyUvt { u, v, t })
    }

    /// Inverse of `edge_uvt`, from decompiled_hexmap.py:124-132.
    pub fn edge_from_uvt(self, side: LegacyUvt) -> Result<HexEdge, LegacyGridError> {
        self.id(LegacyUv {
            u: side.u,
            v: side.v,
        })?;
        let ((u, v), (x, y)) = raster_edge::decode(side.u, side.v, self.width, self.height, side.t)
            .ok_or(LegacyGridError::EdgeOutsideRaster)?;
        let first = self.id(LegacyUv { u, v })?;
        let second = self.id(LegacyUv { u: x, v: y })?;
        HexEdge::new(first, second).ok_or(LegacyGridError::NonAdjacent)
    }

    /// Reads a matching raster without translating unknown/undefined cells.
    pub fn terrain_code(
        self,
        raster: &TerrainRaster,
        id: HexId,
    ) -> Result<Option<u8>, LegacyGridError> {
        if raster.shape() != self.shape() {
            return Err(LegacyGridError::RasterShapeMismatch);
        }
        let uv = self.uv(id)?;
        Ok(raster.code_at(uv.u, uv.v)?)
    }

    /// Dense geometric adjacency only; it does not imply playable or supplied cells.
    pub fn topology(self) -> Result<CsrTopology, LegacyGridError> {
        let mut nodes = Vec::new();
        let mut offsets = Vec::new();
        let mut arcs = Vec::new();
        nodes
            .try_reserve_exact(self.count)
            .map_err(|_| LegacyGridError::Allocation)?;
        offsets
            .try_reserve_exact(
                self.count
                    .checked_add(1)
                    .ok_or(LegacyGridError::Allocation)?,
            )
            .map_err(|_| LegacyGridError::Allocation)?;
        arcs.try_reserve_exact(
            self.count
                .checked_mul(6)
                .ok_or(LegacyGridError::Allocation)?,
        )
        .map_err(|_| LegacyGridError::Allocation)?;
        offsets.push(0);
        let mut append_row = |index, row: Option<[Option<u32>; 6]>| {
            let id = HexId(u32::try_from(index).map_err(|_| LegacyGridError::InvalidDimensions)?);
            nodes.push(id);
            for target in row
                .ok_or(LegacyGridError::InvalidDimensions)?
                .into_iter()
                .flatten()
            {
                let target = HexId(target);
                let edge = HexEdge::new(id, target).ok_or(LegacyGridError::OutOfBounds)?;
                arcs.push((
                    usize::try_from(target.0).map_err(|_| LegacyGridError::OutOfBounds)?,
                    edge,
                ));
            }
            offsets.push(arcs.len());
            Ok::<(), LegacyGridError>(())
        };
        if self.count >= PARALLEL_TOPOLOGY_MIN_CELLS && rayon::current_num_threads() > 1 {
            let mut rows = Vec::new();
            rows.try_reserve_exact(self.count.min(TOPOLOGY_BATCH_CELLS))
                .map_err(|_| LegacyGridError::Allocation)?;
            for start in (0..self.count).step_by(TOPOLOGY_BATCH_CELLS) {
                let end = start.saturating_add(TOPOLOGY_BATCH_CELLS).min(self.count);
                (start..end)
                    .into_par_iter()
                    .with_min_len(1024)
                    .map(|index| self.sorted_topology_row(index))
                    .collect_into_vec(&mut rows);
                for (index, row) in (start..end).zip(rows.drain(..)) {
                    append_row(index, row)?;
                }
            }
        } else {
            for index in 0..self.count {
                append_row(index, self.sorted_topology_row(index))?;
            }
        }
        Ok(CsrTopology::from_parts(nodes, offsets, arcs)?)
    }

    fn sorted_topology_row(self, index: usize) -> Option<[Option<u32>; 6]> {
        let (u, v) = index::decode(index, self.height)?;
        let mut row = neighbor::all_ids(u, v, self.width, self.height);
        row.sort_unstable();
        Some(row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rayon_topology_matches_serial_order_across_batches() {
        let grid = LegacyGrid::new(205, 165, 40_000).unwrap();
        let serial = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .unwrap()
            .install(|| grid.topology())
            .unwrap();
        let parallel = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .unwrap()
            .install(|| grid.topology())
            .unwrap();
        assert_eq!(parallel, serial);
    }

    #[test]
    #[ignore = "requires UOC_VECTOR_DIR pointing to installed game_data"]
    fn installed_vector_edges_are_symmetric() {
        let dir = std::path::PathBuf::from(
            std::env::var_os("UOC_VECTOR_DIR").expect("set UOC_VECTOR_DIR"),
        );
        let rivers = std::fs::File::open(dir.join("rivers.npz")).unwrap();
        let roads = std::fs::File::open(dir.join("roads.npz")).unwrap();
        let rails = std::fs::File::open(dir.join("rail.npz")).unwrap();
        let grid = LegacyGrid::new(508, 373, 1_000_000).unwrap();
        let vectors = LegacyVectorGrid::read_npz(grid, rivers, roads, rails).unwrap();
        for v in 0..grid.height - 1 {
            let a = grid.id(LegacyUv { u: 0, v }).unwrap();
            let b = grid.id(LegacyUv { u: 0, v: v + 1 }).unwrap();
            let expected = vectors
                .samples_at(LegacyUvt {
                    u: grid.width - 1,
                    v,
                    t: 0,
                })
                .unwrap();
            assert_eq!(vectors.edge(a, b).unwrap(), expected);
            assert_eq!(vectors.edge(b, a).unwrap(), expected);
            assert_eq!(
                vectors
                    .edge_features(HexEdge::new(a, b).unwrap())
                    .unwrap()
                    .vectors,
                Some(expected)
            );
        }
        let a = grid.id(LegacyUv { u: 100, v: 100 }).unwrap();
        for b in grid.neighbors(a).unwrap().into_iter().flatten() {
            assert_eq!(vectors.edge(a, b).unwrap(), vectors.edge(b, a).unwrap());
            let features = vectors.edge_features(HexEdge::new(a, b).unwrap()).unwrap();
            assert_eq!(features.vectors, Some(vectors.edge(b, a).unwrap()));
            assert_eq!(features.beach, None);
        }
        let wrong_grid = LegacyGrid::new(2, 2, 4).unwrap();
        assert!(matches!(
            LegacyVectorGrid::read_npz(
                wrong_grid,
                std::fs::File::open(dir.join("rivers.npz")).unwrap(),
                std::fs::File::open(dir.join("roads.npz")).unwrap(),
                std::fs::File::open(dir.join("rail.npz")).unwrap()
            ),
            Err(LegacyGridError::RasterShapeMismatch)
        ));
    }

    #[test]
    fn boundary_geometry_keeps_real_endpoints_and_rejects_off_map_sides() {
        let grid = LegacyGrid::new(4, 4, 16).unwrap();
        let geometry = LegacyMapGeometry::new(grid, 1.0).unwrap();
        let top = grid.id(LegacyUv { u: 0, v: 0 }).unwrap();
        let below = grid.id(LegacyUv { u: 0, v: 1 }).unwrap();
        let edge = HexEdge::new(top, below).unwrap();
        assert_eq!(geometry.edge([0.5, 0.4]).unwrap(), edge);
        assert_eq!(geometry.edge([0.5, 3f64.sqrt() - 0.4]).unwrap(), edge);
        assert!(matches!(
            geometry.edge([0.1, 0.2]),
            Err(LegacyGridError::EdgeOutsideRaster)
        ));
    }

    fn check_raster_pair(grid: LegacyGrid, from: HexId, to: HexId) -> LegacyUvt {
        let side = grid.sample_uvt(from, to).unwrap();
        assert_eq!(grid.sample_uvt(to, from).unwrap(), side);
        let a = grid.uv(from).unwrap();
        let b = grid.uv(to).unwrap();
        if a.u == 0 && b.u == 0 {
            // Only raster reads wrap the left boundary to the last column.
            assert_eq!((side.u, side.v, side.t), (grid.width - 1, a.v.min(b.v), 0));
            assert!(grid.edge_from_uvt(side).is_err());
        } else {
            assert_eq!(grid.edge_uvt(from, to).unwrap(), side);
            assert_eq!(grid.edge_uvt(to, from).unwrap(), side);
            assert_eq!(
                grid.edge_from_uvt(side).unwrap(),
                HexEdge::new(from, to).unwrap()
            );
        }
        side
    }

    fn check_grid(width: usize, height: usize) {
        let grid = LegacyGrid::new(width, height, width * height).unwrap();
        let graph = grid.topology().unwrap();
        let mut seen = std::collections::BTreeSet::new();
        let cells = (0..width).flat_map(|u| (0..height).map(move |v| LegacyUv { u, v }));
        for uv in cells {
            let from = grid.id(uv).unwrap();
            assert_eq!(grid.uv(from).unwrap(), uv);
            let mut expected: Vec<_> = grid
                .neighbors(from)
                .unwrap()
                .into_iter()
                .flatten()
                .collect();
            expected.sort_unstable();
            let actual = graph.neighbors(from).unwrap().map(|(target, _)| target);
            assert!(actual.eq(expected.iter().copied()), "CSR row {from:?}");
            for to in expected {
                assert!(graph.neighbors(to).unwrap().any(|(back, _)| back == from));
                if from < to {
                    let side = check_raster_pair(grid, from, to);
                    assert!(seen.insert((side.u, side.v, side.t)), "alias at {side:?}");
                }
            }
        }
        assert!(grid.sample_uvt(HexId(0), HexId(grid.count as u32)).is_err());
    }

    // Keep quadratic non-neighbor checks off the larger generated grids.
    fn check_all_pairs(grid: LegacyGrid) {
        let ids = (0..grid.count as u32).map(HexId);
        for from in ids.clone() {
            let neighbors = grid.neighbors(from).unwrap();
            for to in ids.clone() {
                assert_eq!(
                    grid.sample_uvt(from, to).is_ok(),
                    neighbors.contains(&Some(to)),
                    "{from:?} -> {to:?}"
                );
            }
        }
    }

    #[test]
    fn small_grids_exhaust_all_pairs_including_self_and_non_neighbors() {
        for width in 1..=6 {
            for height in 1..=6 {
                check_grid(width, height);
                check_all_pairs(LegacyGrid::new(width, height, 36).unwrap());
            }
        }
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn last_hex_id_round_trips_without_wrapping_neighbors() {
        // Only the dimensions are needed, so this does not allocate a full grid.
        let side = 1 << 16;
        let grid = LegacyGrid::new(side, side, usize::MAX).unwrap();
        let corner = LegacyUv {
            u: side - 1,
            v: side - 1,
        };
        let last = HexId(u32::MAX);
        assert_eq!(grid.id(corner).unwrap(), last);
        assert_eq!(grid.uv(last).unwrap(), corner);
        let up = HexId(u32::MAX - 1);
        let left = HexId(u32::MAX - side as u32);
        assert_eq!(
            grid.neighbors(last).unwrap(),
            [Some(up), None, None, None, None, Some(left)]
        );
        check_raster_pair(grid, last, up);
        check_raster_pair(grid, last, left);
        assert!(matches!(
            LegacyGrid::new(side + 1, side, usize::MAX),
            Err(LegacyGridError::InvalidDimensions)
        ));
    }

    proptest::proptest! {
        #[test]
        fn grid_ids_raster_edges_and_csr_agree(width in 1usize..=32, height in 1usize..=32) {
            check_grid(width, height);
        }
    }

    #[test]
    fn hexside_indices_match_source_tables() {
        let grid = LegacyGrid::new(5, 5, 25).unwrap();
        let from = grid.id(LegacyUv { u: 2, v: 2 }).unwrap();
        let expected = [
            (1, 1, 0),
            (2, 2, 2),
            (2, 2, 1),
            (1, 2, 0),
            (1, 2, 2),
            (1, 1, 1),
        ];
        for (to, (u, v, t)) in grid.neighbors(from).unwrap().into_iter().zip(expected) {
            assert_eq!(
                grid.edge_uvt(from, to.unwrap()).unwrap(),
                LegacyUvt { u, v, t }
            );
        }
        let left = grid.id(LegacyUv { u: 0, v: 1 }).unwrap();
        let below = grid.id(LegacyUv { u: 0, v: 2 }).unwrap();
        assert!(matches!(
            grid.edge_uvt(left, below),
            Err(LegacyGridError::EdgeOutsideRaster)
        ));
        assert!(matches!(
            grid.edge_uvt(from, from),
            Err(LegacyGridError::NonAdjacent)
        ));
    }

    #[test]
    fn six_directions_follow_column_parity() {
        let grid = LegacyGrid::new(5, 5, 25).unwrap();
        let coords = |u, v| {
            grid.neighbors(grid.id(LegacyUv { u, v }).unwrap())
                .unwrap()
                .map(|id| grid.uv(id.unwrap()).unwrap())
        };
        assert_eq!(
            coords(2, 2),
            [(2, 1), (3, 1), (3, 2), (2, 3), (1, 2), (1, 1)].map(|(u, v)| LegacyUv { u, v })
        );
        assert_eq!(
            coords(1, 2),
            [(1, 1), (2, 2), (2, 3), (1, 3), (0, 3), (0, 2)].map(|(u, v)| LegacyUv { u, v })
        );
        assert!(grid.id(LegacyUv { u: 5, v: 0 }).is_err());
        assert!(grid.uv(HexId(25)).is_err());
        assert!(LegacyGrid::new(0, 5, 25).is_err());
        assert!(LegacyGrid::new(5, 5, 24).is_err());
    }
}
