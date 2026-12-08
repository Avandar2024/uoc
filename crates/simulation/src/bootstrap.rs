//! Authoritative bootstrap from a validated `ScenarioDefinition`.
//!
//! Source: `Game.new` (`state/game/decompiled_game.py:116-255`) sets `phase=0`,
//! `turn=1`, `ar_ord=0`, every `factions[f].deployed=False`, then either applies
//! `deployment_start` (which performs no action record) or `action_start_turn`
//! (which appends a record and leaves `ar_ord == 1`). `Game.new` itself carries a
//! decompiler failure marker, so only those individually readable assignments are
//! treated as evidence. Everything else here is structural scaffolding.
//!
//! IMPORTANT: the scheduler fields are reproduced, but the side effects of
//! `StartTurn.apply` / `StartDeployment.apply` — weather, supply recomputation,
//! HQ/objective initialization, fog refresh and straggler handling — are NOT run,
//! because those subsystems remain unported. A bootstrapped session is therefore
//! structurally valid but not yet a complete game state for later rules.

use std::collections::BTreeMap;
use std::sync::Arc;
use uoc_domain::{ActionActor, GameAction, PhaseKind};
use uoc_scenario::{ScenarioDefinition, ScenarioValidationError};

use crate::state::*;
use crate::{GameState, SimulationError};

/// Unit fields follow `UnitState.__init__` defaults (`decompiled_unit.py:52-69`).
/// `mp` deliberately stays 0: the real value is `unit_type.move`, and no unit-type
/// catalog is loaded yet. `ap_full` is 3 from `state/decompiled_constants.py:16-17`.
const AP_FULL: i32 = 3;
const SUPPLY_FULL: i32 = 3;

/// Recover only the initial active-side hub flags that do not require a route search.
/// StartDeployment/StartTurn both refresh these flags. With no truck/rail/port
/// source the router has no road connections at all (router_supply.py:151–183).
fn initial_hub_supply(
    scenario: &ScenarioDefinition,
    active: uoc_domain::FactionId,
    hub: &uoc_scenario::InitialSupplyHub,
) -> Option<bool> {
    use uoc_scenario::supply_sources::SourceKind::{Port, Rail, Truck};
    if hub.faction != active {
        return None;
    }
    let sources = scenario.initial_supply_sources.as_ref()?;
    if !sources
        .iter()
        .any(|(_, s)| s.faction == active && matches!(s.kind, Truck | Rail | Port))
    {
        return Some(false);
    }
    if scenario.initial_ownership.get(&hub.at) == Some(&Some(active)) {
        let last = sources
            .iter()
            .rev()
            .find(|(_, s)| s.faction == active && s.at == hub.at);
        if last.is_some_and(|(_, s)| matches!(s.kind, Truck | Rail | Port)) {
            return Some(true);
        }
    }
    None
}

/// Resolve initial stored flags using the selected traffic network, not the supply field.
/// Only called on a freshly constructed state, before the session is returned.
pub(crate) fn initialize_hub_network(
    state: &mut GameState,
    layers: &uoc_scenario::scenario_rasters::ScenarioRasters,
    table: &uoc_scenario::terrain_supply::TerrainSupplyTable,
    config: &uoc_scenario::supply_config::SupplyConfig,
    hqs: BTreeMap<uoc_domain::HqId, (u32, Option<crate::HqActionTerms>)>,
) -> Result<(), SimulationError> {
    use crate::supply_search::{BattleEdgePolicy, HubConnection, StateInfrastructure};
    let grid = layers.terrain.grid();
    let (w, h) = grid.shape();
    let mismatch = SimulationError::InvariantViolation {
        reason: "supply rasters do not match the battle map",
    };
    if state.turn_sequence.as_slice() != layers.turn_sequence.as_slice()
        || state.playable_hexes != layers.control.playable_hexes
        || state.ownership.hex_owner != layers.control.ownership
        || Some(state.map().cells().len()) != w.checked_mul(h)
    {
        return Err(mismatch);
    }
    let mut relief = BTreeMap::new();
    for (&id, cell) in state.map().cells() {
        if let Some(properties) = layers
            .terrain
            .code_at(id)
            .map_err(|_| mismatch.clone())?
            .and_then(|c| table.properties(c))
        {
            relief.insert(id, properties.relief);
        }
        let uv = grid.uv(id).map_err(|_| mismatch.clone())?;
        if usize::try_from(cell.coord.u).ok() != Some(uv.u)
            || usize::try_from(cell.coord.v).ok() != Some(uv.v)
            || layers
                .land_sea_at(table, id)
                .map_err(|_| mismatch.clone())?
                != cell.land_sea
        {
            return Err(mismatch);
        }
    }
    state.relief = Arc::new(relief);
    let topology = grid
        .topology()
        .map_err(|_| SimulationError::InvariantViolation {
            reason: "could not construct supply topology",
        })?;
    let actor = state.turn.active_faction;
    let value = *state
        .battle_resources
        .phase_supply_values
        .get(&actor)
        .ok_or(SimulationError::NotImplemented(
            "effective phase supply value",
        ))?;
    let policy = BattleEdgePolicy {
        state,
        terrain: &layers.terrain,
        vectors: &layers.vectors,
        table,
        config,
        infrastructure: &StateInfrastructure(state),
    };
    let network = policy.hub_supply_network(state.turn.phase_index, &topology, value)?;
    let mut ranges = BTreeMap::new();
    let mut areas = BTreeMap::new();
    for (id, (range, action)) in hqs {
        state
            .hqs
            .get(&id)
            .ok_or(SimulationError::InvariantViolation {
                reason: "unknown initial routed HQ",
            })?;
        ranges.insert(id, range);
        areas.insert(
            id,
            crate::EmergencyHqInputs {
                area: Default::default(),
                action,
            },
        );
    }
    if !ranges.is_empty() {
        state.hq_network = Some(Arc::new(crate::supply_search::HqNetwork::load(
            topology, layers, table, ranges,
        )?));
    }
    state.emergency_hqs = areas;
    // Game.set_supply_hubs_data updates only the active faction, including
    // owned-by-the-enemy sites omitted from the connected-hub table.
    for hub in state
        .supply_hubs
        .values_mut()
        .filter(|hub| hub.faction == actor)
    {
        hub.in_supply = Some(matches!(
            network.hubs.get(&hub.id),
            Some(HubConnection::Road { .. } | HubConnection::Direct { .. })
        ));
    }
    Ok(())
}

pub(crate) fn state_from_scenario(
    scenario: &ScenarioDefinition,
) -> Result<GameState, SimulationError> {
    scenario.validate()?;
    let first_faction = *scenario
        .turn_sequence
        .first()
        .ok_or(SimulationError::InvalidScenario(
            ScenarioValidationError::EmptyTurnSequence,
        ))?;
    let starts_in_deployment = scenario
        .deployment_enabled
        .get(&first_faction)
        .copied()
        .unwrap_or(false);

    let units = scenario
        .initial_units
        .iter()
        .map(|unit| {
            let state = UnitState {
                recovery_movement: unit.recovery_movement.clone(),
                id: unit.legacy_id,
                type_tag: unit.type_name.clone(),
                faction: unit.faction,
                at: Some(unit.at),
                hq: unit.hq,
                has_equipment: unit.has_equipment,
                has_defense_flag: unit.has_defense_flag,
                motor_pool: None,
                active_steps: 1,
                suppressed_steps: 0,
                experience: 0,
                entrenchment: 0,
                supply_level: SUPPLY_FULL,
                move_points: 0,
                action_points: AP_FULL,
                losses: 0,
                ap_start_turn: true,
                supplied_by: 0,
                hidden_defense: true,
                retreated: 0,
                specialists: Vec::new(),
                recovery_queue: None,
            };
            (unit.legacy_id, state)
        })
        .collect();

    Ok(GameState {
        static_map: Arc::new(scenario.map.clone()),
        hq_network: None,
        emergency_hqs: Default::default(),
        relief: Default::default(),
        recon_grid: None,
        playable_hexes: scenario.playable_hexes.clone(),
        map_object_baseline: scenario.initial_map_objects.as_ref().map(|objects| {
            MapObjectBaseline {
                permanent_bridges: objects.permanent_bridges.clone(),
                cities: objects.cities.clone(),
            }
        }),
        units,
        factions: scenario
            .turn_sequence
            .iter()
            .map(|faction| (*faction, FactionState { deployed: false }))
            .collect(),
        turn_sequence: scenario.turn_sequence.clone(),
        deployment: scenario
            .turn_sequence
            .iter()
            .map(|faction| {
                scenario
                    .deployment_enabled
                    .get(faction)
                    .copied()
                    .unwrap_or(false)
            })
            .collect(),
        num_turns: scenario.balance.base_num_turns,
        hqs: scenario
            .initial_hqs
            .iter()
            .map(|h| {
                (
                    h.id,
                    HqState {
                        id: h.id,
                        at: h.at,
                        faction: h.faction,
                        command_points: h.cp,
                        max_cp: h.max_cp,
                        motor_pool_flag: h.motor_pool_flag,
                        motor_pool_branch: h.motor_pool_branch,
                        supply: h.supply,
                        force_pool: Vec::new(),
                    },
                )
            })
            .collect(),
        objectives: BTreeMap::new(),
        supply_hubs: scenario
            .initial_supply_hubs
            .iter()
            .flatten()
            .map(|hub| {
                (
                    hub.id,
                    SupplyHubState {
                        id: hub.id,
                        faction: hub.faction,
                        at: hub.at,
                        trucks: hub.trucks,
                        value: hub.value,
                        in_supply: initial_hub_supply(scenario, first_faction, hub),
                    },
                )
            })
            .collect(),
        supply_hubs_complete: scenario.initial_supply_hubs.is_some(),
        supply_sources_complete: scenario.initial_supply_sources.is_some(),
        supply_sources: scenario
            .initial_supply_sources
            .iter()
            .flatten()
            .enumerate()
            .map(|(declaration_order, (id, source))| {
                (
                    *id,
                    SupplySourceState {
                        declaration_order,
                        id: *id,
                        at: source.at,
                        faction: source.faction,
                        source_kind: source.kind,
                        value: i32::from(source.value),
                    },
                )
            })
            .collect(),
        stragglers: BTreeMap::new(),
        stragglers_complete: false,
        prepositioned_assets: BTreeMap::new(),
        ownership: OwnershipState {
            hex_owner: scenario.initial_ownership.clone(),
        },
        weather: WeatherState::default(),
        battle_resources: BattleResources {
            phase_supply_values: scenario.initial_supply_values.clone(),
            truck_queues: scenario
                .initial_truck_queues
                .iter()
                .map(|(faction, slots)| {
                    (
                        *faction,
                        uoc_logistics::trucks::TruckQueue::from_slots(slots.clone()),
                    )
                })
                .collect(),
            ..BattleResources::default()
        },
        // `fow.npz`/`fow[phase]` is an array whose `true` entries are hidden cells
        // (`ownership_methods._fow_first_line`). The scenario map is therefore stored
        // as the hidden set; absent sets keep failing closed in the observation layer.
        visibility: VisibilityState {
            hidden_hexes: scenario.initial_fow.clone(),
            intel_markers: BTreeMap::new(),
            intel_positions: BTreeMap::new(),
        },
        infrastructure: scenario
            .initial_map_objects
            .as_ref()
            .map(|objects| InfrastructureState {
                destroyed_bridges: objects.destroyed_bridges.clone(),
                destroyed_hexes: Default::default(),
                pontoon_bridges: objects.pontoon_bridges.clone(),
                ruined_cities: objects.ruined_cities.clone(),
            })
            .unwrap_or_default(),
        turn: TurnState {
            turn: 1,
            phase_index: 0,
            active_faction: first_faction,
            phase_kind: if starts_in_deployment {
                PhaseKind::Deployment
            } else {
                PhaseKind::Playing
            },
            // Both `Game.new` branches go through `apply_action_record`:
            // `deployment_start` or `start_turn` consumes ordinal 0 and advances to 1.
            action_ordinal: 1,
        },
        action_history: vec![ActionRecord::new(
            0,
            ActionActor::System,
            if starts_in_deployment {
                GameAction::DeploymentStart
            } else {
                GameAction::StartTurn { complete: false }
            },
        )],
        rng: DeterministicRandomState {
            algorithm_tag: "unconfigured".into(),
            state_bytes: Vec::new(),
        },
        revision: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use uoc_domain::{FactionId, HexId, SupplyHubId, UnitId};
    use uoc_scenario::{ScenarioValidationError, fixtures};

    #[test]
    fn bootstrap_starts_the_first_turn_like_the_source() {
        let scenario = fixtures::synthetic_duel();
        let state = state_from_scenario(&scenario).unwrap();
        assert_eq!(state.revision(), 0);
        assert_eq!(state.turn().turn, 1);
        assert_eq!(state.turn().phase_index, 0);
        assert_eq!(state.turn().active_faction, FactionId(1));
        assert_eq!(state.turn().phase_kind, PhaseKind::Playing);
        // `action_start_turn` has already been recorded.
        assert_eq!(state.turn().action_ordinal, 1);
        assert_eq!(state.action_history().len(), 1);
        assert_eq!(state.action_history()[0].ordinal(), 0);
        assert_eq!(
            &GameAction::StartTurn { complete: false },
            state.action_history()[0].action()
        );
        assert_eq!(state.turn_sequence(), &[FactionId(1), FactionId(2)]);
        assert_eq!(state.num_turns(), 12);
        assert_eq!(state.factions().len(), 2);
        assert!(state.factions().values().all(|faction| !faction.deployed));
    }

    #[test]
    fn deployment_scenarios_record_deployment_start() {
        let mut scenario = fixtures::synthetic_duel();
        scenario.deployment_enabled.insert(FactionId(1), true);
        let state = state_from_scenario(&scenario).unwrap();
        assert_eq!(state.turn().phase_kind, PhaseKind::Deployment);
        // `Game.new` calls the decorated `deployment_start`, which records ordinal 0.
        assert_eq!(state.turn().action_ordinal, 1);
        assert_eq!(state.action_history().len(), 1);
        assert_eq!(
            state.action_history()[0].action(),
            &GameAction::DeploymentStart
        );
    }

    #[test]
    fn units_use_source_defaults_and_scenario_placement() {
        let state = state_from_scenario(&fixtures::synthetic_duel()).unwrap();
        let unit = &state.units()[&UnitId(1)];
        assert_eq!(unit.faction, FactionId(1));
        assert_eq!(unit.at, Some(HexId(1)));
        assert_eq!(unit.active_steps, 1);
        assert_eq!(unit.supply_level, 3);
        assert_eq!(unit.action_points, 3);
        assert_eq!(
            unit.move_points, 0,
            "unit-type movement is still unavailable"
        );
        assert!(unit.ap_start_turn);
        assert!(unit.hidden_defense);
    }

    #[test]
    fn fog_mask_is_preserved_as_hidden_hexes() {
        let state = state_from_scenario(&fixtures::synthetic_duel()).unwrap();
        assert_eq!(
            state.visibility().hidden_hexes[&FactionId(1)],
            [HexId(3), HexId(4)].into_iter().collect()
        );
    }

    #[test]
    fn supplied_hubs_and_truck_queues_preserve_missing_vs_empty() {
        let mut scenario = fixtures::synthetic_duel();
        let missing = state_from_scenario(&scenario).unwrap();
        assert!(!missing.supply_hubs_complete);
        assert!(
            !missing
                .battle_resources
                .truck_queues
                .contains_key(&FactionId(1))
        );
        scenario.initial_supply_hubs = Some(vec![uoc_scenario::InitialSupplyHub {
            id: SupplyHubId(42),
            faction: FactionId(1),
            at: HexId(1),
            trucks: 2,
            value: 100,
        }]);
        scenario
            .initial_truck_queues
            .insert(FactionId(1), vec![3, 0, 2]);
        scenario.initial_truck_queues.insert(FactionId(2), vec![]);
        let state = state_from_scenario(&scenario).unwrap();
        assert!(state.supply_hubs_complete);
        assert_eq!(state.supply_hubs[&SupplyHubId(42)].trucks, 2);
        assert_eq!(
            state.battle_resources.truck_queues[&FactionId(1)].slots(),
            &[3, 0, 2]
        );
        assert_eq!(
            state.battle_resources.truck_queues[&FactionId(2)].slots(),
            &[]
        );
        scenario.initial_supply_hubs = Some(vec![]);
        let empty = state_from_scenario(&scenario).unwrap();
        assert!(empty.supply_hubs_complete);
        assert!(empty.supply_hubs.is_empty());
    }

    #[test]
    fn initial_hub_supply_distinguishes_proven_disconnection_from_unknown_route() {
        use uoc_domain::SupplySourceId;
        use uoc_scenario::supply_sources::{InitialSupplySource, SourceKind};
        let mut scenario = fixtures::synthetic_duel();
        let actor = scenario.turn_sequence[0];
        let hub = uoc_scenario::InitialSupplyHub {
            id: SupplyHubId(1),
            faction: actor,
            at: HexId(1),
            trucks: 1,
            value: 100,
        };
        scenario.initial_ownership.insert(hub.at, Some(actor));
        assert_eq!(initial_hub_supply(&scenario, actor, &hub), None);
        let source = |kind, at| InitialSupplySource {
            kind,
            at,
            faction: actor,
            value: 100,
        };
        for (kind, at, result) in [
            (SourceKind::Air, hub.at, Some(false)),
            (SourceKind::Truck, HexId(2), None),
            (SourceKind::Port, hub.at, Some(true)),
        ] {
            scenario.initial_supply_sources = Some(vec![(SupplySourceId(1), source(kind, at))]);
            assert_eq!(initial_hub_supply(&scenario, actor, &hub), result);
        }
    }

    #[test]
    fn declared_supply_sources_preserve_identity_and_import_status() {
        use uoc_domain::SupplySourceId;
        use uoc_scenario::supply_sources::{InitialSupplySource, SourceKind};

        let mut scenario = fixtures::synthetic_duel();
        let missing = state_from_scenario(&scenario).unwrap();
        assert!(!missing.supply_sources_complete());
        assert!(missing.supply_sources().is_empty());

        scenario.initial_supply_sources = Some(Vec::new());
        let empty = state_from_scenario(&scenario).unwrap();
        assert!(empty.supply_sources_complete());
        assert!(empty.supply_sources().is_empty());

        let declarations = vec![
            (
                SupplySourceId(19),
                InitialSupplySource {
                    at: HexId(1),
                    faction: FactionId(1),
                    kind: SourceKind::Truck,
                    value: 100,
                },
            ),
            (
                SupplySourceId(20),
                InitialSupplySource {
                    at: HexId(1),
                    faction: FactionId(2),
                    kind: SourceKind::Rail,
                    value: 0,
                },
            ),
        ];
        scenario.initial_supply_sources = Some(declarations.clone());
        let state = state_from_scenario(&scenario).unwrap();
        assert!(state.supply_sources_complete());
        assert_eq!(state.supply_sources().len(), declarations.len());
        for (declaration_order, (id, source)) in declarations.into_iter().enumerate() {
            assert_eq!(
                state.supply_sources()[&id],
                SupplySourceState {
                    declaration_order,
                    id,
                    at: source.at,
                    faction: source.faction,
                    source_kind: source.kind,
                    value: i32::from(source.value),
                }
            );
        }

        let mut duplicate = scenario.clone();
        let duplicate_sources = duplicate.initial_supply_sources.as_mut().unwrap();
        duplicate_sources.push(duplicate_sources[0].clone());
        assert_eq!(
            state_from_scenario(&duplicate),
            Err(SimulationError::InvalidScenario(
                ScenarioValidationError::DuplicateSupplySource(SupplySourceId(19))
            ))
        );

        let id = SupplySourceId(19);
        scenario
            .initial_supply_sources
            .as_mut()
            .unwrap()
            .get_mut(0)
            .unwrap()
            .1
            .at = HexId(99);
        assert_eq!(
            state_from_scenario(&scenario),
            Err(SimulationError::InvalidScenario(
                ScenarioValidationError::UnknownSupplySourceHex(id, HexId(99))
            ))
        );
    }

    #[test]
    fn invalid_scenarios_never_produce_a_state() {
        let mut scenario = fixtures::synthetic_duel();
        scenario.initial_units[0].at = HexId(99);
        assert_eq!(
            state_from_scenario(&scenario),
            Err(SimulationError::InvalidScenario(
                ScenarioValidationError::UnknownUnitHex(UnitId(1), HexId(99))
            )),
        );
    }
}
