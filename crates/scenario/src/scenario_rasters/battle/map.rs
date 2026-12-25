use super::{ScenarioRasters, ScenarioResult, TerrainSupplyTable, invalid};
use crate::InitialMapObjects;
use std::collections::BTreeMap;
use uoc_domain::HexEdge;
use uoc_spatial::{HexCoord, HexMap, TerrainCell, legacy_grid::LegacyUv};

impl ScenarioRasters {
    pub(in crate::scenario_rasters) fn battle_map(
        &self,
        table: &TerrainSupplyTable,
        objects: &InitialMapObjects,
    ) -> ScenarioResult<HexMap> {
        let grid = self.terrain.grid();
        if grid != self.vectors.grid() {
            return Err(invalid("terrain and vector grids differ"));
        }
        let mut cells = BTreeMap::new();
        let mut edges = BTreeMap::new();
        let (width, height) = grid.shape();
        for u in 0..width {
            for v in 0..height {
                let hex = grid.id(LegacyUv { u, v })?;
                let coord = HexCoord {
                    u: i32::try_from(u).map_err(|_| invalid("map width overflow"))?,
                    v: i32::try_from(v).map_err(|_| invalid("map height overflow"))?,
                };
                let terrain_tag = format!("legacy:{}", self.terrain.resolved_code_at(hex)?);
                cells.insert(
                    hex,
                    TerrainCell {
                        id: hex,
                        coord,
                        terrain_tag,
                        land_sea: self.land_sea_at(table, hex)?,
                        elevation: 0,
                    },
                );
                for to in grid
                    .neighbors(hex)?
                    .into_iter()
                    .flatten()
                    .filter(|to| hex < *to)
                {
                    let edge = HexEdge::new(hex, to).ok_or_else(|| invalid("invalid map edge"))?;
                    let mut features = self.vectors.edge_features(edge)?;
                    if objects.permanent_bridges.contains(&edge) {
                        features.bridge_kind = Some("permanent".into());
                    }
                    edges.insert(edge, features);
                }
            }
        }
        HexMap::from_parts(cells, edges).map_err(|_| invalid("inconsistent map geometry"))
    }
}
