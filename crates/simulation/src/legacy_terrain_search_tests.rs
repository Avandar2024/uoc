//! Opt-in integration smoke test; no authoritative gameplay policy is provided.
use std::path::Path;
use uoc_domain::{HexEdge, HexId};
use uoc_logistics::{
    LogisticsError,
    supply_cost::{
        Bridge, ConfiguredSupplyPolicy, Relief, SupplyCostParameters, SupplyEdgeFacts,
        SupplyEdgeSource, TerrainMovement, Weather, static_edge_features,
    },
    supply_label::SupplyLabel,
    supply_search::{SupplyStepPolicy, search_supply_field},
};
use uoc_scenario::{
    map_metadata::MapMetadata,
    supply_config::SupplyConfig,
    terrain_supply::{TerrainRelief, TerrainSupplyCost, TerrainSupplyLookup, TerrainSupplyTable},
};
use uoc_spatial::legacy_grid::{LegacyTerrainGrid, LegacyUv, LegacyVectorGrid};

struct TerrainOnly<'a> {
    terrain: &'a LegacyTerrainGrid,
    table: &'a TerrainSupplyTable,
    vectors: &'a LegacyVectorGrid,
}
impl SupplyEdgeSource for TerrainOnly<'_> {
    fn facts(
        &self,
        from: HexId,
        to: HexId,
        _edge: HexEdge,
    ) -> Result<SupplyEdgeFacts, LogisticsError> {
        let terrain = match self.table.cost_at(self.terrain, to).map_err(|_| {
            LogisticsError::InvalidNetwork {
                reason: "terrain lookup failed",
            }
        })? {
            TerrainSupplyLookup::Known(TerrainSupplyCost::Blocked) => TerrainMovement::Blocked,
            TerrainSupplyLookup::Known(TerrainSupplyCost::Points(value)) => {
                TerrainMovement::Points(value)
            }
            TerrainSupplyLookup::Known(TerrainSupplyCost::ExhaustA) => TerrainMovement::ExhaustA,
            TerrainSupplyLookup::Undefined | TerrainSupplyLookup::UnknownCode(_) => {
                return Err(LogisticsError::InvalidNetwork {
                    reason: "terrain is not known",
                });
            }
        };
        let (barrier, traffic) =
            static_edge_features(self.vectors.edge(from, to).map_err(|_| {
                LogisticsError::InvalidNetwork {
                    reason: "edge lookup failed",
                }
            })?)?;
        let code = self
            .terrain
            .code_at(to)
            .map_err(|_| LogisticsError::InvalidInput)?
            .ok_or(LogisticsError::InvalidInput)?;
        let relief = match self
            .table
            .properties(code)
            .ok_or(LogisticsError::InvalidInput)?
            .relief
        {
            TerrainRelief::Other => Relief::Other,
            TerrainRelief::Mountain => Relief::Mountain,
            TerrainRelief::Alpine => Relief::Alpine,
        };
        Ok(SupplyEdgeFacts {
            destination_allowed: true,
            terrain,
            relief,
            weather: Weather::Dry,
            ruined_city: false,
            blocking_stragglers: false,
            barrier,
            bridge: Bridge::None,
            traffic,
        })
    }
}

/// Demonstrates wiring only: zero disruption and unrestricted ownership are
/// synthetic inputs, not game rules or authoritative simulation results.
#[test]
#[ignore = "requires UOC_MAP_YML, UOC_TERRAIN_DIR, UOC_TERRAIN_NPZ, UOC_GAME_CONFIG and UOC_VECTOR_DIR"]
fn installed_map_runs_terrain_only_search() {
    let map_path = std::env::var_os("UOC_MAP_YML").expect("set UOC_MAP_YML");
    let terrain_path = std::env::var_os("UOC_TERRAIN_NPZ").expect("set UOC_TERRAIN_NPZ");
    let table_path = std::env::var_os("UOC_TERRAIN_DIR").expect("set UOC_TERRAIN_DIR");
    let config_path = std::env::var_os("UOC_GAME_CONFIG").expect("set UOC_GAME_CONFIG");
    let vector_dir =
        std::path::PathBuf::from(std::env::var_os("UOC_VECTOR_DIR").expect("set UOC_VECTOR_DIR"));
    let config = SupplyConfig::load(Path::new(&config_path)).unwrap();
    let parameters = SupplyCostParameters {
        ridge: config.supply_cost_ridge,
        ruined_city: config.supply_disruption_destroyed_city,
        blocking_stragglers: config.supply_disruption_max_stragglers,
        mountain: config.supply_disruption_terrain_mtn,
        alpine: config.supply_disruption_terrain_alp,
        mud: config.supply_disruption_weather_mud,
        snow: config.supply_disruption_weather_snow,
        minor_river: config.supply_disruption_minor_river,
        pontoon_minor: config.supply_disruption_pontoon_minor,
        pontoon_major: config.supply_disruption_pontoon_major,
    };
    let grid = MapMetadata::load(Path::new(&map_path))
        .unwrap()
        .grid(1_000_000)
        .unwrap();
    let terrain =
        LegacyTerrainGrid::read_npz(std::fs::File::open(terrain_path).unwrap(), 1_000_000).unwrap();
    let table = TerrainSupplyTable::load(Path::new(&table_path)).unwrap();
    let vectors = LegacyVectorGrid::read_npz(
        grid,
        std::fs::File::open(vector_dir.join("rivers.npz")).unwrap(),
        std::fs::File::open(vector_dir.join("roads.npz")).unwrap(),
        std::fs::File::open(vector_dir.join("rail.npz")).unwrap(),
    )
    .unwrap();
    let source = TerrainOnly {
        terrain: &terrain,
        table: &table,
        vectors: &vectors,
    };
    let configured = ConfiguredSupplyPolicy {
        parameters,
        source: &source,
    };
    let policy = crate::supply_search::TerrainPositionPolicy {
        terrain: &terrain,
        table: &table,
        inner: &configured,
    };
    assert_eq!(grid, terrain.grid());
    let (width, height) = grid.shape();
    let mut seed = None;
    'outer: for u in 1..width - 1 {
        for v in 1..height - 1 {
            let id = grid.id(LegacyUv { u, v }).unwrap();
            let neighbors = grid.neighbors(id).unwrap();
            if !matches!(
                table.cost_at(&terrain, id).unwrap(),
                TerrainSupplyLookup::Known(TerrainSupplyCost::Points(_))
            ) {
                continue;
            }
            let mut passable = false;
            let mut complete = true;
            for next in neighbors.into_iter().flatten() {
                let edge = HexEdge::new(id, next).unwrap();
                match policy.step(id, next, edge) {
                    Ok(Some(step))
                        if step.movement
                            == uoc_logistics::supply_label::SupplyMovementCost::points(1) =>
                    {
                        passable = true
                    }
                    Ok(_) => {}
                    Err(_) => complete = false,
                }
            }
            if complete && passable {
                seed = Some(id);
                break 'outer;
            }
        }
    }
    let seed = seed.expect("map contains a suitable test neighborhood");
    let graph = grid.topology().unwrap();
    let field =
        search_supply_field(&graph, &[(seed, SupplyLabel::start(1, 0))], &policy, 32).unwrap();
    assert!(field.len() > 1);
}
