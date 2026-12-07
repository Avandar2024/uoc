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
                id: unit.legacy_id,
                type_tag: unit.type_name.clone(),
                faction: unit.faction,
                at: Some(unit.at),
                hq: None,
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
            };
            (unit.legacy_id, state)
        })
        .collect();

    Ok(GameState {
        static_map: Arc::new(scenario.map.clone()),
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
        hqs: BTreeMap::new(),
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
                        in_supply: None,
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
