//! Internal adapter from authoritative control state to typed supply search.
//!
//! `state/game/decompiled_route_positions.py:8-11` filters to the routing
//! faction's owned, positionable neighbors. `state/gamelike/decompiled_gamelike.py:900-907`
//! defines positionability as playable and not sea. This adapter applies the
//! first two predicates; the provided complete edge policy MUST handle sea,
//! terrain, dynamic weather, bridges, cities and stragglers. No such complete
//! production policy is available yet.
use crate::{GameState, SimulationError};
use std::collections::BTreeMap;
use uoc_domain::{FactionId, HexEdge, HexId};
use uoc_logistics::{
    LogisticsError,
    supply_cost::{
        Barrier, Bridge, Relief, SupplyCostParameters, SupplyEdgeFacts, TerrainMovement, Weather,
        calculate_supply_step, static_edge_features,
    },
    supply_label::{SupplyLabel, SupplyStep},
    supply_search::{SupplyFieldValue, SupplyStepPolicy, search_supply_field},
};
use uoc_scenario::{
    supply_config::SupplyConfig,
    terrain_supply::{TerrainRelief, TerrainSupplyCost, TerrainSupplyTable},
};
use uoc_spatial::legacy_grid::{LegacyTerrainGrid, LegacyVectorGrid};
use uoc_spatial::topology::CsrTopology;

/// Per-cell weather is authoritative only when explicitly present.
fn supply_weather(state: &GameState, at: HexId) -> Result<Weather, LogisticsError> {
    match state.weather.per_hex.get(&at) {
        Some(crate::WeatherKind::Dry) => Ok(Weather::Dry),
        Some(crate::WeatherKind::Snow) => Ok(Weather::Snow),
        Some(crate::WeatherKind::Mud) => Ok(Weather::Mud),
        None => Err(LogisticsError::InvalidNetwork {
            reason: "supply weather is unknown",
        }),
    }
}

/// `gamelike.py:374-379` compares total steps to `max_stragglers = 3`
/// (`state/decompiled_constants.py:23`); the current state model stores one
/// aggregate per cell. Missing data is empty only for a complete list.
fn supply_blocking_stragglers(state: &GameState, at: HexId) -> Result<bool, LogisticsError> {
    if !state.stragglers_complete {
        return Err(LogisticsError::InvalidNetwork {
            reason: "straggler data is incomplete",
        });
    }
    match state.stragglers.get(&at) {
        None => Ok(false),
        Some(entry) if entry.at != at || !(1..=3).contains(&entry.steps) => {
            Err(LogisticsError::InvalidNetwork {
                reason: "invalid straggler aggregate",
            })
        }
        Some(entry) => Ok(entry.steps >= 3),
    }
}

/// The authoritative map-object subsystem must resolve these live facts.
/// Unknown bridge/city state must be returned as an error, not a default.
pub(crate) trait SupplyInfrastructure {
    fn bridge(&self, edge: HexEdge) -> Result<Bridge, LogisticsError>;
    fn ruined_city(&self, hex: HexId) -> Result<bool, LogisticsError>;
}

/// Supplies map-object facts directly from the sole live state. A missing
/// baseline is an error; empty known sets are distinct from unknown data.
pub(crate) struct StateInfrastructure<'a>(pub &'a GameState);

impl SupplyInfrastructure for StateInfrastructure<'_> {
    fn bridge(&self, edge: HexEdge) -> Result<Bridge, LogisticsError> {
        let baseline =
            self.0
                .map_object_baseline
                .as_ref()
                .ok_or(LogisticsError::InvalidNetwork {
                    reason: "map objects are unknown",
                })?;
        if !self.0.static_map.edges().contains_key(&edge) {
            return Err(LogisticsError::InvalidNetwork {
                reason: "bridge edge is outside the map",
            });
        }
        if baseline.permanent_bridges.contains(&edge) {
            return Ok(if self.0.infrastructure.destroyed_bridges.contains(&edge) {
                Bridge::None
            } else {
                Bridge::Permanent
            });
        }
        Ok(match self.0.infrastructure.pontoon_bridges.get(&edge) {
            Some(false) => Bridge::Pontoon,
            Some(true) | None => Bridge::None,
        })
    }
    fn ruined_city(&self, hex: HexId) -> Result<bool, LogisticsError> {
        let baseline =
            self.0
                .map_object_baseline
                .as_ref()
                .ok_or(LogisticsError::InvalidNetwork {
                    reason: "map objects are unknown",
                })?;
        if !self.0.static_map.has_hex(hex) {
            return Err(LogisticsError::InvalidNetwork {
                reason: "city hex is outside the map",
            });
        }
        Ok(baseline.cities.contains(&hex) && self.0.infrastructure.ruined_cities.contains(&hex))
    }
}

/// Read-only composition of the authoritative battle state and explicitly
/// selected static game data. No cache or additional mutable state is held.
pub(crate) struct BattleEdgePolicy<'a> {
    pub state: &'a GameState,
    pub terrain: &'a LegacyTerrainGrid,
    pub vectors: &'a LegacyVectorGrid,
    pub table: &'a TerrainSupplyTable,
    pub config: &'a SupplyConfig,
    pub infrastructure: &'a dyn SupplyInfrastructure,
}

impl SupplyStepPolicy for BattleEdgePolicy<'_> {
    fn step(
        &self,
        from: HexId,
        to: HexId,
        edge: HexEdge,
    ) -> Result<Option<SupplyStep>, LogisticsError> {
        if HexEdge::new(from, to) != Some(edge) {
            return Err(LogisticsError::InvalidNetwork {
                reason: "supply edge does not match endpoints",
            });
        }
        let code = self
            .terrain
            .code_at(to)
            .map_err(|_| LogisticsError::InvalidNetwork {
                reason: "terrain coordinate is invalid",
            })?
            .ok_or(LogisticsError::InvalidNetwork {
                reason: "terrain is undefined",
            })?;
        let properties = self
            .table
            .properties(code)
            .ok_or(LogisticsError::InvalidNetwork {
                reason: "terrain classification is unknown",
            })?;
        if properties.sea || properties.movement == TerrainSupplyCost::Blocked {
            return Ok(None);
        }
        let terrain = match properties.movement {
            TerrainSupplyCost::Blocked => TerrainMovement::Blocked,
            TerrainSupplyCost::Points(value) => TerrainMovement::Points(value),
            TerrainSupplyCost::ExhaustA => TerrainMovement::ExhaustA,
        };
        let relief = match properties.relief {
            TerrainRelief::Other => Relief::Other,
            TerrainRelief::Mountain => Relief::Mountain,
            TerrainRelief::Alpine => Relief::Alpine,
        };
        let (barrier, traffic) =
            static_edge_features(self.vectors.edge(from, to).map_err(|_| {
                LogisticsError::InvalidNetwork {
                    reason: "vector edge lookup failed",
                }
            })?)?;
        // A bridge only affects river barriers. Avoid requiring irrelevant bridge
        // data for dry edges and preserve unknown values where it matters.
        let bridge = match barrier {
            Barrier::MinorRiver | Barrier::MajorRiver | Barrier::OtherRiver => {
                self.infrastructure.bridge(edge)?
            }
            Barrier::None | Barrier::Ridge | Barrier::Escarpment => Bridge::None,
        };
        let c = self.config;
        let params = SupplyCostParameters {
            ridge: c.supply_cost_ridge,
            ruined_city: c.supply_disruption_destroyed_city,
            blocking_stragglers: c.supply_disruption_max_stragglers,
            mountain: c.supply_disruption_terrain_mtn,
            alpine: c.supply_disruption_terrain_alp,
            mud: c.supply_disruption_weather_mud,
            snow: c.supply_disruption_weather_snow,
            minor_river: c.supply_disruption_minor_river,
            pontoon_minor: c.supply_disruption_pontoon_minor,
            pontoon_major: c.supply_disruption_pontoon_major,
        };
        let facts = SupplyEdgeFacts {
            destination_allowed: true,
            terrain,
            relief,
            weather: supply_weather(self.state, to)?,
            ruined_city: self.infrastructure.ruined_city(to)?,
            blocking_stragglers: supply_blocking_stragglers(self.state, to)?,
            barrier,
            bridge,
            traffic,
        };
        calculate_supply_step(&params, facts)
    }
}

/// Static positionability gate; the caller's policy resolves dynamic facts.
pub(crate) struct TerrainPositionPolicy<'a> {
    pub terrain: &'a LegacyTerrainGrid,
    pub table: &'a TerrainSupplyTable,
    pub inner: &'a dyn SupplyStepPolicy,
}

impl SupplyStepPolicy for TerrainPositionPolicy<'_> {
    fn step(
        &self,
        from: HexId,
        to: HexId,
        edge: HexEdge,
    ) -> Result<Option<SupplyStep>, LogisticsError> {
        let code = self
            .terrain
            .code_at(to)
            .map_err(|_| LogisticsError::InvalidNetwork {
                reason: "terrain coordinate is invalid",
            })?
            .ok_or(LogisticsError::InvalidNetwork {
                reason: "terrain is undefined",
            })?;
        let properties = self
            .table
            .properties(code)
            .ok_or(LogisticsError::InvalidNetwork {
                reason: "terrain classification is unknown",
            })?;
        if properties.sea {
            return Ok(None);
        }
        self.inner.step(from, to, edge)
    }
}

struct ControlledSteps<'a> {
    state: &'a GameState,
    faction: FactionId,
    complete_policy: &'a dyn SupplyStepPolicy,
}

impl SupplyStepPolicy for ControlledSteps<'_> {
    fn step(
        &self,
        from: HexId,
        to: HexId,
        edge: HexEdge,
    ) -> Result<Option<SupplyStep>, LogisticsError> {
        if !self.state.static_map.has_hex(to) {
            return Err(LogisticsError::InvalidNetwork {
                reason: "supply topology references an unknown hex",
            });
        }
        if !self.state.playable_hexes.contains(&to) {
            return Ok(None);
        }
        let owner =
            self.state
                .ownership
                .hex_owner
                .get(&to)
                .ok_or(LogisticsError::InvalidNetwork {
                    reason: "supply ownership is unknown",
                })?;
        if *owner != Some(self.faction) {
            return Ok(None);
        }
        self.complete_policy.step(from, to, edge)
    }
}

/// This is deliberately internal: exposing a raw field would leak hidden
/// ownership. The caller owns full rule inputs and must supply a complete
/// policy and source seeds; this function neither guesses sources nor mutates
/// state or caches. An error never returns a partial field.
pub(crate) fn search_controlled_supply(
    state: &GameState,
    faction: FactionId,
    topology: &CsrTopology,
    seeds: &[(HexId, SupplyLabel)],
    complete_policy: &dyn SupplyStepPolicy,
    max_candidates: usize,
) -> Result<BTreeMap<HexId, SupplyFieldValue>, SimulationError> {
    if !state.factions.contains_key(&faction) {
        return Err(SimulationError::InvariantViolation {
            reason: "supply faction is not in the battle",
        });
    }
    let policy = ControlledSteps {
        state,
        faction,
        complete_policy,
    };
    Ok(search_supply_field(
        topology,
        seeds,
        &policy,
        max_candidates,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uoc_logistics::supply_label::SupplyMovementCost;

    struct OpenLand;
    impl SupplyStepPolicy for OpenLand {
        fn step(
            &self,
            _: HexId,
            _: HexId,
            _: HexEdge,
        ) -> Result<Option<SupplyStep>, LogisticsError> {
            Ok(Some(SupplyStep::new(SupplyMovementCost::points(1), 0)))
        }
    }
    fn state() -> GameState {
        crate::bootstrap::state_from_scenario(&uoc_scenario::fixtures::synthetic_duel()).unwrap()
    }
    #[test]
    fn authoritative_map_objects_distinguish_permanent_pontoon_and_unknown() {
        use uoc_scenario::InitialMapObjects;
        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        let permanent = HexEdge::new(HexId(1), HexId(2)).unwrap();
        let pontoon = HexEdge::new(HexId(1), HexId(3)).unwrap();
        let other = HexEdge::new(HexId(2), HexId(4)).unwrap();
        let unknown = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        assert!(StateInfrastructure(&unknown).bridge(permanent).is_err());
        assert!(StateInfrastructure(&unknown).ruined_city(HexId(1)).is_err());
        let mut objects = InitialMapObjects::default();
        objects.permanent_bridges.insert(permanent);
        objects.pontoon_bridges.insert(pontoon, false);
        objects.cities.insert(HexId(1));
        objects.ruined_cities.insert(HexId(1));
        scenario.initial_map_objects = Some(objects);
        let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        assert_eq!(
            StateInfrastructure(&state).bridge(permanent).unwrap(),
            Bridge::Permanent
        );
        assert_eq!(
            StateInfrastructure(&state).bridge(pontoon).unwrap(),
            Bridge::Pontoon
        );
        assert_eq!(
            StateInfrastructure(&state).bridge(other).unwrap(),
            Bridge::None
        );
        assert!(StateInfrastructure(&state).ruined_city(HexId(1)).unwrap());
        assert!(!StateInfrastructure(&state).ruined_city(HexId(2)).unwrap());
        state.infrastructure.destroyed_bridges.insert(permanent);
        state.infrastructure.pontoon_bridges.insert(pontoon, true);
        assert_eq!(
            StateInfrastructure(&state).bridge(permanent).unwrap(),
            Bridge::None
        );
        assert_eq!(
            StateInfrastructure(&state).bridge(pontoon).unwrap(),
            Bridge::None
        );
        assert!(
            StateInfrastructure(&state)
                .bridge(HexEdge::new(HexId(1), HexId(4)).unwrap())
                .is_err()
        );
    }
    #[test]
    fn dynamic_facts_are_explicit_and_derive_from_current_state() {
        let mut state = state();
        let at = HexId(2);
        assert!(supply_weather(&state, at).is_err());
        assert!(supply_blocking_stragglers(&state, at).is_err());
        for (input, expected) in [
            (crate::WeatherKind::Dry, Weather::Dry),
            (crate::WeatherKind::Snow, Weather::Snow),
            (crate::WeatherKind::Mud, Weather::Mud),
        ] {
            state.weather.per_hex.insert(at, input);
            assert_eq!(supply_weather(&state, at).unwrap(), expected);
        }
        state.stragglers_complete = true;
        assert!(!supply_blocking_stragglers(&state, at).unwrap());
        state.stragglers.insert(
            at,
            crate::StragglersState {
                at,
                faction: FactionId(1),
                steps: 2,
            },
        );
        assert!(!supply_blocking_stragglers(&state, at).unwrap());
        state.stragglers.get_mut(&at).unwrap().steps = 3;
        assert!(supply_blocking_stragglers(&state, at).unwrap());
        state.stragglers.get_mut(&at).unwrap().steps = 4;
        assert!(supply_blocking_stragglers(&state, at).is_err());
    }
    #[test]
    fn authoritative_ownership_and_playable_mask_gate_search() {
        let mut state = state();
        let topology = state.static_map.to_topology().unwrap();
        let seeds = [(HexId(1), SupplyLabel::start(3, 0))];
        state
            .ownership
            .hex_owner
            .insert(HexId(2), Some(FactionId(1)));
        state
            .ownership
            .hex_owner
            .insert(HexId(4), Some(FactionId(1)));
        state.playable_hexes.remove(&HexId(4));
        let before = state.clone();
        let field =
            search_controlled_supply(&state, FactionId(1), &topology, &seeds, &OpenLand, 20)
                .unwrap();
        assert!(field.contains_key(&HexId(2)));
        assert!(!field.contains_key(&HexId(3))); // enemy
        assert!(!field.contains_key(&HexId(4))); // not playable
        assert_eq!(state, before);
        state.playable_hexes.insert(HexId(4));
        assert!(
            search_controlled_supply(&state, FactionId(1), &topology, &seeds, &OpenLand, 20)
                .unwrap()
                .contains_key(&HexId(4))
        );
    }
    #[test]
    fn unknown_ownership_and_invalid_factions_fail_without_mutation() {
        let mut state = state();
        let topology = state.static_map.to_topology().unwrap();
        let seeds = [(HexId(1), SupplyLabel::start(2, 0))];
        state.ownership.hex_owner.remove(&HexId(2));
        let before = state.clone();
        assert!(matches!(
            search_controlled_supply(&state, FactionId(1), &topology, &seeds, &OpenLand, 20),
            Err(SimulationError::Logistics(
                LogisticsError::InvalidNetwork { .. }
            ))
        ));
        assert!(matches!(
            search_controlled_supply(&state, FactionId(9), &topology, &seeds, &OpenLand, 20),
            Err(SimulationError::InvariantViolation { .. })
        ));
        assert_eq!(state, before);
    }

    #[test]
    #[ignore = "requires tutorial_5 control and matching louisiana map metadata and rasters"]
    fn installed_initial_control_drives_owned_search() {
        check_installed_search(
            "_packages/base/data/scenarios/tutorial_5.usc/scenarios/tutorial_5",
            5,
            None,
            None,
        );
    }

    #[test]
    #[ignore = "requires tutorial_93 and matching Louisiana assets"]
    fn installed_destroyed_bridge_drives_owned_search() {
        check_installed_search(
            "_packages/base/data/campaigns/tutorial.usc/scenarios/tutorial_93",
            10,
            Some([54, 47, 0]),
            None,
        );
    }

    #[test]
    #[ignore = "run scripts/test_city_overlay.py with tutorial_5 assets"]
    fn installed_city_overlay_reaches_supply() {
        check_installed_search(
            "_packages/base/data/scenarios/tutorial_5.usc/scenarios/tutorial_5",
            5,
            None,
            Some([41, 37]),
        );
    }

    #[test]
    #[ignore = "requires installed st_vith and Ardennes assets"]
    fn installed_st_vith_pontoon_reaches_supply() {
        use uoc_spatial::legacy_grid::LegacyUvt;
        let fixture =
            installed_fixture("_packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith");
        let mut state = fixture.state;
        let grid = fixture.terrain.grid();
        let edge = |u, v, t| grid.edge_from_uvt(LegacyUvt { u, v, t }).unwrap();
        let infra = StateInfrastructure(&state);
        let pontoon = edge(47, 55, 2);
        assert_eq!(
            state.infrastructure.pontoon_bridges,
            BTreeMap::from([(pontoon, false)])
        );
        assert_eq!(infra.bridge(pontoon).unwrap(), Bridge::Pontoon);
        let permanent = &state
            .map_object_baseline
            .as_ref()
            .unwrap()
            .permanent_bridges;
        assert!(!permanent.contains(&pontoon));
        for damaged in [edge(47, 56, 0), edge(50, 59, 2)] {
            assert!(permanent.contains(&damaged));
            assert!(state.infrastructure.destroyed_bridges.contains(&damaged));
            assert_eq!(infra.bridge(damaged).unwrap(), Bridge::None);
        }

        // Explicit test inputs, not a reconstruction of historical weather or units.
        state.stragglers_complete = true;
        assert!(state.stragglers.is_empty());
        for &id in &state.playable_hexes {
            state.weather.per_hex.insert(id, crate::WeatherKind::Dry);
        }
        let faction = state.ownership.hex_owner[&pontoon.high].unwrap();
        assert_eq!(faction, FactionId(2)); // Axis, according to the imported control raster.
        assert_eq!(state.ownership.hex_owner[&pontoon.low], Some(FactionId(1)));
        assert!(
            [pontoon.low, pontoon.high]
                .iter()
                .all(|id| state.playable_hexes.contains(id))
        );
        let topology = grid.topology().unwrap();
        let evaluate = |s: &GameState| {
            let policy = BattleEdgePolicy {
                state: s,
                terrain: &fixture.terrain,
                vectors: &fixture.vectors,
                table: &fixture.table,
                config: &fixture.config,
                infrastructure: &StateInfrastructure(s),
            };
            let steps = [(pontoon.low, pontoon.high), (pontoon.high, pontoon.low)]
                .map(|(from, to)| policy.step(from, to, pontoon).unwrap());
            let field = search_controlled_supply(
                s,
                faction,
                &topology,
                &[(pontoon.high, SupplyLabel::start(1, 0))],
                &policy,
                2000,
            )
            .unwrap();
            (steps, field)
        };
        // River 1274 is a cell-level close-line marker here, not a river on
        // either edge. The actual crossing at [47,55,2] has river kind 1.
        for t in [0, 1] {
            let marked = edge(47, 54, t);
            let samples = fixture.vectors.edge(marked.low, marked.high).unwrap();
            assert_eq!(
                (
                    samples.river.line_id,
                    samples.river.kind,
                    samples.river.undefined_line_id
                ),
                (0, 0, 1274)
            );
            assert_eq!(static_edge_features(samples).unwrap().0, Barrier::None);
        }
        let (_, actual_field) = evaluate(&state);
        assert!(actual_field.contains_key(&pontoon.high));
        assert!(!actual_field.contains_key(&pontoon.low)); // Actual opposite bank is Allied.

        // Counterfactual only: give Axis the landing cell to isolate bridge availability.
        state.ownership.hex_owner.insert(pontoon.low, Some(faction));
        let (built, built_field) = evaluate(&state);
        assert_eq!(
            state.infrastructure.pontoon_bridges.insert(pontoon, true),
            Some(false)
        );
        let (unfinished, unfinished_field) = evaluate(&state);
        // A one-point seed can take the direct high-to-low step, but cannot
        // pay ExhaustA3 or reach the opposite bank by a multi-step detour.
        let across = &built_field[&pontoon.low];
        assert_eq!((across.reach.0, across.disruption.0), (1, 10));
        assert!(unfinished_field.contains_key(&pontoon.high));
        assert!(!unfinished_field.contains_key(&pontoon.low));
        assert_eq!(
            static_edge_features(fixture.vectors.edge(pontoon.low, pontoon.high).unwrap()).unwrap(),
            (
                Barrier::MinorRiver,
                uoc_logistics::supply_cost::Traffic::None
            )
        );
        // router_supply.py:75-82: no usable bridge on a minor river exhausts A3;
        // a pontoon retains destination movement and adds pontoon disruption.
        assert_eq!(
            built,
            [2, 1].map(|n| Some(SupplyStep::new(SupplyMovementCost::points(n), 10)))
        );
        assert_eq!(
            unfinished,
            [Some(SupplyStep::new(SupplyMovementCost::ExhaustA3, 10)); 2]
        );
    }

    struct InstalledFixture {
        state: GameState,
        terrain: LegacyTerrainGrid,
        vectors: LegacyVectorGrid,
        table: TerrainSupplyTable,
        costs: BTreeMap<HexId, Option<SupplyStep>>,
        config: SupplyConfig,
    }

    fn installed_fixture(dir: &str) -> InstalledFixture {
        use std::{
            collections::BTreeMap,
            path::{Path, PathBuf},
        };
        use uoc_spatial::{HexCoord, HexMap, TerrainCell, legacy_grid::LegacyUv};
        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        let source =
            PathBuf::from(std::env::var_os("UOC_SOURCE_ROOT").expect("set UOC_SOURCE_ROOT"));
        let parquet =
            PathBuf::from(std::env::var_os("UOC_PARQUET_ROOT").expect("set UOC_PARQUET_ROOT"));
        let layers = uoc_scenario::scenario_rasters::ScenarioRasters::load(
            &source,
            &parquet,
            Path::new(dir),
            &BTreeMap::from([("allies", FactionId(1)), ("axis", FactionId(2))]),
            1_000_000,
        )
        .unwrap();
        scenario.turn_sequence = layers.turn_sequence.to_vec();
        scenario.balance.base_num_turns = layers.base_num_turns.get();
        let grid = layers.terrain.grid();
        use uoc_scenario::terrain_supply::{
            TerrainSupplyCost, TerrainSupplyLookup, TerrainSupplyTable,
        };
        let table =
            TerrainSupplyTable::load(&source.join("_packages/base/config/terrain")).unwrap();
        let (width, height) = grid.shape();
        let mut cells = BTreeMap::new();
        let mut costs = BTreeMap::new();
        for u in 0..width {
            for v in 0..height {
                let id = grid.id(LegacyUv { u, v }).unwrap();
                let code = layers.terrain.code_at(id).unwrap();
                let movement = match table.cost_at(&layers.terrain, id).unwrap() {
                    TerrainSupplyLookup::Known(TerrainSupplyCost::Points(n)) => {
                        Some(SupplyMovementCost::points(n))
                    }
                    TerrainSupplyLookup::Known(TerrainSupplyCost::ExhaustA) => {
                        Some(SupplyMovementCost::ExhaustA)
                    }
                    TerrainSupplyLookup::Known(TerrainSupplyCost::Blocked) => None,
                    // A playable mask does not imply defined terrain. The test
                    // never traverses an undefined cell or assigns it a cost.
                    TerrainSupplyLookup::Undefined => None,
                    TerrainSupplyLookup::UnknownCode(code) => {
                        panic!("unmapped terrain code {code} in {dir}")
                    }
                };
                costs.insert(id, movement.map(|m| SupplyStep::new(m, 0)));
                cells.insert(
                    id,
                    TerrainCell {
                        id,
                        coord: HexCoord {
                            u: u as i32,
                            v: v as i32,
                        },
                        terrain_tag: code
                            .map_or_else(|| "undefined".into(), |c| format!("legacy:{c}")),
                        land_sea: layers.land_sea_at(&table, id).unwrap(),
                        elevation: 0,
                    },
                );
            }
        }
        let objects = layers.load_initial_objects(&table).unwrap();
        assert!(!objects.permanent_bridges.is_empty());
        let edges = cells
            .keys()
            .flat_map(|&id| {
                grid.neighbors(id)
                    .unwrap()
                    .into_iter()
                    .flatten()
                    .filter(move |&next| id < next)
                    .map(move |next| (HexEdge::new(id, next).unwrap(), Default::default()))
            })
            .collect();
        scenario.map = HexMap::from_parts(cells, edges).unwrap();
        scenario.initial_map_objects = Some(objects);
        scenario.initial_units.clear();
        scenario.initial_fow.clear();
        layers.control.apply_to(&mut scenario).unwrap();
        let state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        let config = SupplyConfig::load(&source.join("_packages/base/config/game.yml")).unwrap();
        InstalledFixture {
            state,
            terrain: layers.terrain,
            vectors: layers.vectors,
            table,
            costs,
            config,
        }
    }

    fn check_installed_search(
        dir: &str,
        turns: u32,
        destroyed_side: Option<[usize; 3]>,
        ruined_uv: Option<[usize; 2]>,
    ) {
        use uoc_spatial::legacy_grid::LegacyUv;
        let InstalledFixture {
            mut state,
            terrain,
            vectors,
            table,
            costs,
            config,
        } = installed_fixture(dir);
        let grid = terrain.grid();
        let ruined = ruined_uv.map(|[u, v]| grid.id(LegacyUv { u, v }).unwrap());
        let cities = &state.map_object_baseline.as_ref().unwrap().cities;
        if let Some(target) = ruined {
            assert!(cities.contains(&target));
            assert!(
                cities.len() > 1,
                "expected an unaffected city for comparison"
            );
        }
        for &id in state.map().cells().keys() {
            assert_eq!(
                StateInfrastructure(&state).ruined_city(id).unwrap(),
                Some(id) == ruined,
                "city status at {id:?}"
            );
        }
        // Verify bootstrap preserves real classified and undefined cells.
        for expected in [
            Some(uoc_spatial::LandSea::Land),
            Some(uoc_spatial::LandSea::Sea),
            None,
        ] {
            assert!(
                state
                    .map()
                    .cells()
                    .keys()
                    .any(|&id| state.map().land_sea(id) == expected)
            );
        }
        // Explicit test-only dynamic inputs, not imported scenario conditions.
        state.stragglers_complete = true;
        for &id in &state.playable_hexes {
            state.weather.per_hex.insert(id, crate::WeatherKind::Dry);
        }
        let policy = BattleEdgePolicy {
            state: &state,
            terrain: &terrain,
            vectors: &vectors,
            table: &table,
            config: &config,
            infrastructure: &StateInfrastructure(&state),
        };
        assert_eq!(state.num_turns(), turns);
        let destroyed = &state.infrastructure.destroyed_bridges;
        assert_eq!(destroyed.len(), usize::from(destroyed_side.is_some()));
        if let Some(expected) = destroyed_side {
            let edge = *destroyed.first().unwrap();
            let side = grid.edge_uvt(edge.low, edge.high).unwrap();
            assert_eq!([side.u, side.v, side.t], expected);
            assert!(
                state
                    .map_object_baseline
                    .as_ref()
                    .unwrap()
                    .permanent_bridges
                    .contains(&edge)
            );
            assert_eq!(policy.infrastructure.bridge(edge).unwrap(), Bridge::None);
        }
        let faction = FactionId(1);
        let owned = |id: HexId| {
            state.playable_hexes.contains(&id)
                && state.ownership.hex_owner.get(&id) == Some(&Some(faction))
        };
        // Select an owned, fully defined neighborhood where a real static edge
        // changes the cost relative to the destination-only baseline.
        let seed = state
            .playable_hexes
            .iter()
            .copied()
            .find(|&id| {
                if !owned(id) || costs[&id].is_none() {
                    return false;
                }
                let neighbors: Vec<_> = grid
                    .neighbors(id)
                    .unwrap()
                    .into_iter()
                    .flatten()
                    .filter(|&n| owned(n))
                    .collect();
                if neighbors
                    .iter()
                    .any(|&n| terrain.code_at(n).unwrap().is_none())
                {
                    return false;
                }
                let mut changed = false;
                let mut reachable = false;
                for next in neighbors {
                    let (barrier, traffic) =
                        match static_edge_features(vectors.edge(id, next).unwrap()) {
                            // Do not use an ambiguous neighborhood for this positive fixture.
                            Err(LogisticsError::UnverifiedCostPolicy) => return false,
                            result => result.unwrap(),
                        };
                    let step = policy
                        .step(id, next, HexEdge::new(id, next).unwrap())
                        .unwrap();
                    changed |= (barrier != Barrier::None
                        || traffic != uoc_logistics::supply_cost::Traffic::None)
                        && step != costs[&next];
                    reachable |= step
                        .is_some_and(|s| SupplyLabel::start(1, 0).advance(s).unwrap().is_some());
                }
                changed && reachable
            })
            .expect("Louisiana contains an owned neighborhood with a nontrivial edge cost");
        let field = search_controlled_supply(
            &state,
            faction,
            &grid.topology().unwrap(),
            &[(seed, SupplyLabel::start(1, 0))],
            &policy,
            2000,
        )
        .unwrap();
        assert!(field.len() > 1);
        assert!(field.keys().copied().all(owned));
    }
}
