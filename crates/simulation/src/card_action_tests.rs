use crate::rules::{LegacyRulesUnderReconstruction, execute_with};
use crate::session::IssuedCommand;
use crate::{
    BattleCardBudget, BattleDeckCard, GameState, RuleRejection, SimulationError, SimulationSession,
};
use uoc_domain::{ActionActor, CardPosition, CardTypeTag, DomainEvent, GameAction, UnitId};

fn state(used: bool, is_free: bool, prestige: i64) -> GameState {
    let card = BattleDeckCard {
        card_type: CardTypeTag("sample".into()),
        meta_type: "arty_prep".into(),
        persistent: false,
        reward: None,
        secondary_reward: None,
        unit: Some(UnitId(9)),
        used,
        is_free,
        recoup: 7,
    };
    let budget = BattleCardBudget {
        deck: [(CardPosition(2), card)].into_iter().collect(),
        prestige,
        player_assets: Vec::new(),
        pending_rewards: None,
        conference_stores: None,
    };
    SimulationSession::from_scenario_with_cards(&uoc_scenario::fixtures::synthetic_duel(), budget)
        .unwrap()
        .state_for_tests()
        .clone()
}
fn submit(state: &mut GameState, action: GameAction) -> Result<crate::Transition, SimulationError> {
    let cmd = IssuedCommand::for_tests(
        state.revision(),
        ActionActor::Human(state.turn().active_faction),
        action,
    );
    execute_with(state, cmd, &LegacyRulesUnderReconstruction)
}
#[test]
fn hq_emergency_spends_cp_only_after_resolving_target_and_undoes_both() {
    let mut s = state(false, false, 0);
    let id = UnitId(1);
    let h = uoc_domain::HqId(4);
    let at = uoc_domain::HexId(1);
    let action = GameAction::EmergencySupply {
        hq_id: h,
        unit_id: id,
    };
    s.hqs.insert(
        h,
        crate::HqState {
            id: h,
            faction: s.turn().active_faction,
            at: Some(at),
            command_points: 1,
            max_cp: 3,
            motor_pool_branch: None,
            motor_pool_flag: false,
            supply: 3,
            force_pool: vec![],
        },
    );
    let u = s.units.get_mut(&id).unwrap();
    u.at = Some(at);
    u.hq = Some(h);
    u.supply_level = 1;
    let before = s.clone();
    assert_eq!(
        submit(&mut s, action.clone()),
        Err(SimulationError::NotImplemented("action_supply_emergency"))
    );
    assert_eq!(s, before);
    s.emergency_hqs.insert(
        h,
        crate::EmergencyHqInputs {
            action: Some(crate::HqActionTerms {
                level: 2,
                required_level: 1,
                cost: 2,
            }),
            area: Default::default(),
        },
    );
    let before = s.clone();
    assert_eq!(
        submit(&mut s, action.clone()),
        Err(RuleRejection::InsufficientResources.into())
    );
    assert_eq!(s, before);
    s.hqs.get_mut(&h).unwrap().command_points = 3;
    let before = s.clone();
    assert_eq!(
        submit(&mut s, action.clone()),
        Err(RuleRejection::UnitIneligible.into())
    );
    assert_eq!(s, before);
    s.emergency_hqs.get_mut(&h).unwrap().area.insert(at);
    // Branch and target gates are independent of knowing a reachable hex.
    let terms = s.emergency_hqs.get_mut(&h).unwrap().action.take().unwrap();
    assert_eq!(
        submit(&mut s, action.clone()),
        Err(RuleRejection::HqActionUnavailable.into())
    );
    s.emergency_hqs.get_mut(&h).unwrap().action = Some(crate::HqActionTerms {
        level: 0,
        ..terms.clone()
    });
    assert_eq!(
        submit(&mut s, action.clone()),
        Err(RuleRejection::HqActionUnavailable.into())
    );
    s.emergency_hqs.get_mut(&h).unwrap().action = Some(terms);
    s.units.get_mut(&id).unwrap().hq = None;
    assert_eq!(
        submit(&mut s, action.clone()),
        Err(RuleRejection::UnitIneligible.into())
    );
    s.units.get_mut(&id).unwrap().hq = Some(h);
    for (level, expected) in [
        (
            -1,
            SimulationError::NotImplemented("action_supply_emergency"),
        ),
        (3, RuleRejection::UnitIneligible.into()),
        (
            4,
            SimulationError::NotImplemented("action_supply_emergency"),
        ),
    ] {
        let mut invalid = s.clone();
        invalid.units.get_mut(&id).unwrap().supply_level = level;
        let before = invalid.clone();
        assert_eq!(submit(&mut invalid, action.clone()), Err(expected));
        assert_eq!(invalid, before);
    }
    let before = s.clone();
    let t = submit(&mut s, action.clone()).unwrap();
    assert_eq!(s.hqs[&h].command_points, 1);
    assert_eq!(
        (s.units[&id].supply_level, s.units[&id].supplied_by),
        (3, 1)
    );
    assert_eq!(s.battle_resources, before.battle_resources);
    assert_eq!(
        submit(&mut s, action),
        Err(SimulationError::NotImplemented("action_supply_emergency"))
    );
    crate::transition::undo_delta(&mut s, t.delta()).unwrap();
    assert_eq!(s, before);
}
#[test]
fn hq_supply_live_bridge_and_second_command_round_trip() {
    use uoc_domain::{HexEdge, HexId, HqId};
    let mut s = state(false, false, 0);
    let h = HqId(7);
    let origin = HexId(1);
    let target = HexId(3);
    let edge = HexEdge::new(origin, target).unwrap();
    let faction = s.turn().active_faction;
    s.hqs.insert(
        h,
        crate::HqState {
            id: h,
            faction,
            at: Some(origin),
            command_points: 3,
            max_cp: 3,
            motor_pool_branch: None,
            motor_pool_flag: false,
            supply: 3,
            force_pool: vec![],
        },
    );
    s.emergency_hqs.insert(
        h,
        crate::EmergencyHqInputs {
            action: Some(crate::HqActionTerms {
                level: 1,
                required_level: 1,
                cost: 1,
            }),
            area: Default::default(),
        },
    );
    s.hq_network = Some(std::sync::Arc::new(
        crate::supply_search::HqNetwork::river_fixture(&s, h, edge),
    ));
    s.ownership.hex_owner.insert(target, Some(faction));
    s.playable_hexes.insert(target);
    s.weather.per_hex.insert(target, crate::WeatherKind::Dry);
    s.map_object_baseline = Some(crate::state::MapObjectBaseline {
        permanent_bridges: [edge].into(),
        cities: Default::default(),
    });
    for id in [UnitId(1), UnitId(2)] {
        let u = s.units.get_mut(&id).unwrap();
        u.faction = faction;
        u.hq = Some(h);
        u.at = Some(target);
        u.supply_level = 0;
        u.suppressed_steps = 1;
    }
    let before = s.clone();
    let act = |id| GameAction::EmergencySupply {
        hq_id: h,
        unit_id: UnitId(id),
    };
    let first = submit(&mut s, act(1)).unwrap();
    assert_eq!(s.units[&UnitId(1)].suppressed_steps, 0);
    s.infrastructure.destroyed_bridges.insert(edge);
    let broken = s.clone();
    assert_eq!(
        submit(&mut s, act(2)),
        Err(RuleRejection::UnitIneligible.into())
    );
    assert_eq!(s, broken);
    s.infrastructure.destroyed_bridges.remove(&edge);
    let second = submit(&mut s, act(2)).unwrap();
    assert_eq!(s.hqs[&h].command_points, 1);
    s.hqs.get_mut(&h).unwrap().command_points = 0;
    let conflicted = s.clone();
    assert!(crate::transition::undo_delta(&mut s, second.delta()).is_err());
    assert_eq!(s, conflicted);
    s.hqs.get_mut(&h).unwrap().command_points = 1;
    crate::transition::undo_delta(&mut s, second.delta()).unwrap();
    crate::transition::undo_delta(&mut s, first.delta()).unwrap();
    assert_eq!(s, before);
}
#[test]
fn air_supply_unopposed_recovery_and_refusals() {
    let id = UnitId(1);
    let action = GameAction::AirSupply { unit_id: id };
    for level in 0..=2 {
        let mut s = state(false, false, 0);
        let faction = s.turn().active_faction;
        let u = s.units.get_mut(&id).unwrap();
        u.faction = faction;
        u.at = Some(uoc_domain::HexId(1));
        u.active_steps = 2;
        u.experience = 0;
        u.suppressed_steps = 0;
        u.specialists.clear();
        u.supply_level = level;
        u.move_points = 2;
        u.action_points = 1;
        let before = s.clone();
        assert_eq!(
            submit(&mut s, action.clone()),
            Err(RuleRejection::InsufficientResources.into())
        );
        assert_eq!(s, before);
        s.battle_resources
            .cards
            .as_mut()
            .unwrap()
            .player_assets
            .push(crate::TheaterAssetState {
                type_tag: "air_supply".into(),
                uses_total: Some(2),
                uses_turn: 1,
                to_use: 1,
                to_use_not_used: None,
            });
        s.units.get_mut(&id).unwrap().suppressed_steps = 2;
        let before = s.clone();
        assert_eq!(
            submit(&mut s, action.clone()),
            Err(SimulationError::MissingActionInputs(
                uoc_domain::ActionKind::AirSupply
            ))
        );
        assert_eq!(s, before);
        s.units.get_mut(&id).unwrap().suppressed_steps = 0;
        let before = s.clone();
        let t = submit(&mut s, action.clone()).unwrap();
        let u = &s.units[&id];
        assert_eq!(
            (
                u.supply_level,
                u.supplied_by,
                u.action_points,
                u.move_points
            ),
            (
                3,
                2,
                if level < 2 { 3 } else { 1 },
                if level == 0 { 3 } else { 2 }
            )
        );
        let a = &s.battle_resources.cards.as_ref().unwrap().player_assets[0];
        assert_eq!((a.to_use, a.uses_total), (0, Some(1)));
        crate::transition::undo_delta(&mut s, t.delta()).unwrap();
        assert_eq!(s, before);
        for (xp, suppressed, active_spec, supported) in [
            (99, 1, true, true),
            (100, 1, true, true),
            (199, 2, true, false),
            (200, 2, true, true),
            (399, 3, true, false),
            (300, 1, false, false),
        ] {
            let u = s.units.get_mut(&id).unwrap();
            u.experience = xp;
            u.suppressed_steps = suppressed;
            u.specialists = vec![crate::state::SpecialistState {
                type_tag: "sample".into(),
                active: active_spec,
                captured: false,
            }];
            let before = s.clone();
            let result = submit(&mut s, action.clone());
            if supported {
                let t = result.unwrap();
                let u = &s.units[&id];
                assert_eq!((u.active_steps, u.suppressed_steps), (2 + suppressed, 0));
                assert_eq!(u.specialists, before.units[&id].specialists);
                crate::transition::undo_delta(&mut s, t.delta()).unwrap();
            } else {
                assert_eq!(
                    result,
                    Err(SimulationError::MissingActionInputs(
                        uoc_domain::ActionKind::AirSupply
                    ))
                );
            }
            assert_eq!(s, before);
        }
    }
}
#[test]
fn air_supply_skips_towed_specialist_without_spending_recovery_budget() {
    use crate::{
        RecoveryLoss::{Specialist, Step},
        RecoveryQueue, SpecialistState,
    };
    let id = UnitId(1);
    let specialists = vec![
        SpecialistState {
            type_tag: "towed".into(),
            active: false,
            captured: false,
        },
        SpecialistState {
            type_tag: "mobile".into(),
            active: false,
            captured: false,
        },
    ];
    let session =
        || SimulationSession::from_scenario(&uoc_scenario::fixtures::synthetic_duel()).unwrap();
    let queue = RecoveryQueue {
        inactive: vec![Specialist(0), Specialist(1), Step],
        tow_blocked: [0].into(),
    };
    let mut invalid = queue.clone();
    invalid.inactive.push(Specialist(1));
    assert!(
        session()
            .with_unit_losses(id, 1, specialists.clone(), invalid)
            .is_err()
    );
    let [towed, mobile]: [SpecialistState; 2] = specialists.try_into().unwrap();
    let key = crate::SpecialistIndex;
    let mut s = session()
        .with_document_unit_losses(
            id,
            1,
            2,
            vec![(None, mobile), (Some(key(0)), towed)],
            &[Some(key(0)), Some(key(1)), None],
            &[(id, key(0))],
        )
        .unwrap()
        .state_for_tests()
        .clone();
    let faction = s.turn().active_faction;
    let u = s.units.get_mut(&id).unwrap();
    u.supply_level = 1;
    u.experience = 0;
    std::sync::Arc::make_mut(&mut s.relief).insert(
        u.at.unwrap(),
        uoc_scenario::terrain_supply::TerrainRelief::Other,
    );
    s.battle_resources.theater_assets.insert(
        faction,
        vec![crate::TheaterAssetState {
            type_tag: "air_supply".into(),
            uses_total: None,
            uses_turn: 1,
            to_use: 1,
            to_use_not_used: None,
        }],
    );
    let before = s.clone();
    let t = submit(&mut s, GameAction::AirSupply { unit_id: id }).unwrap();
    let unit = &s.units[&id];
    assert!(!unit.specialists[0].active && unit.specialists[1].active);
    assert_eq!(unit.suppressed_steps, 1);
    assert_eq!(
        unit.recovery_queue.as_ref().unwrap().inactive,
        [Step, Specialist(0)]
    );
    crate::transition::undo_delta(&mut s, t.delta()).unwrap();
    assert_eq!(s, before);
}
#[test]
fn recovery_uses_current_hex_relief_and_catalog_movement() {
    use uoc_scenario::{RecoveryMovement, terrain_supply::TerrainRelief};
    let mut s = state(false, false, 0);
    let id = UnitId(1);
    let at = uoc_domain::HexId(1);
    let faction = s.turn().active_faction;
    s.battle_resources
        .cards
        .as_mut()
        .unwrap()
        .player_assets
        .push(crate::TheaterAssetState {
            type_tag: "air_supply".into(),
            uses_total: None,
            uses_turn: 1,
            to_use: 1,
            to_use_not_used: None,
        });
    for (relief, movement, xp, count) in [
        (TerrainRelief::Mountain, Some(RecoveryMovement::Other), 0, 3),
        (TerrainRelief::Other, None, 0, 1),
        (
            TerrainRelief::Mountain,
            Some(RecoveryMovement::Other),
            100,
            1,
        ),
        (
            TerrainRelief::Mountain,
            Some(RecoveryMovement::Mountain),
            100,
            2,
        ),
        (TerrainRelief::Alpine, None, 100, 2),
        (TerrainRelief::Other, None, 100, 2),
    ] {
        std::sync::Arc::make_mut(&mut s.relief).insert(at, relief);
        let unit = s.units.get_mut(&id).unwrap();
        unit.at = Some(at);
        unit.faction = faction;
        unit.recovery_movement = movement;
        unit.experience = xp;
        unit.suppressed_steps = 3;
        unit.active_steps = 1;
        unit.supply_level = 1;
        unit.specialists.clear();
        let before = s.clone();
        let transition = submit(&mut s, GameAction::AirSupply { unit_id: id }).unwrap();
        let unit = &s.units[&id];
        assert_eq!(
            (unit.active_steps, unit.suppressed_steps),
            (1 + count, 3 - count)
        );
        crate::transition::undo_delta(&mut s, transition.delta()).unwrap();
        assert_eq!(s, before);
    }
}
#[test]
fn recon_spends_stock_and_updates_intel_without_removing_fog() {
    use uoc_domain::{FactionId, HexId};
    use uoc_spatial::{HexMap, LandSea, legacy_grid::LegacyGrid};
    let grid = LegacyGrid::new(1, 5, 5).unwrap();
    let mut scenario = uoc_scenario::fixtures::synthetic_duel();
    let mut cells = scenario.map.cells().clone();
    let mut extra = cells[&HexId(1)].clone();
    extra.id = HexId(0);
    cells.insert(extra.id, extra);
    for (id, c) in &mut cells {
        c.coord.u = 0;
        c.coord.v = id.0 as i32;
        c.land_sea = Some(LandSea::Land);
    }
    scenario.map = HexMap::from_parts(cells, Default::default()).unwrap();
    let faction = FactionId(1);
    let action = GameAction::LongRangeRecon { uv: HexId(3) };
    for total in [None, Some(4)] {
        let asset = crate::TheaterAssetState {
            type_tag: "long_range_recon".into(),
            uses_total: total,
            uses_turn: 2,
            to_use: 2,
            to_use_not_used: None,
        };
        let mut s = SimulationSession::from_scenario(&scenario)
            .unwrap()
            .with_recon_inputs(grid, [(faction, vec![asset])].into())
            .unwrap()
            .state_for_tests()
            .clone();
        let before = s.clone();
        assert_eq!(
            submit(&mut s, GameAction::LongRangeRecon { uv: HexId(0) }),
            Err(RuleRejection::InvalidReconPosition.into())
        );
        assert_eq!(s, before);
        let t = submit(&mut s, action.clone()).unwrap();
        assert_eq!(s.visibility.hidden_hexes, before.visibility.hidden_hexes);
        assert_eq!(s.visibility.intel_markers[&faction], [HexId(3)].into());
        assert_eq!(s.visibility.intel_positions[&faction], [HexId(4)].into());
        let a = &s.battle_resources.theater_assets[&faction][0];
        assert_eq!(a.uses_total, total.map(|n| n - 1));
        assert_eq!(a.to_use, 1);
        let surveyed = s.clone();
        let repeat = submit(&mut s, action.clone()).unwrap();
        assert_eq!(s.visibility, surveyed.visibility);
        let empty = s.clone();
        assert_eq!(
            submit(&mut s, action.clone()),
            Err(RuleRejection::InsufficientResources.into())
        );
        assert_eq!(s, empty);
        crate::transition::undo_delta(&mut s, repeat.delta()).unwrap();
        assert_eq!(s, surveyed);
        crate::transition::undo_delta(&mut s, t.delta()).unwrap();
        assert_eq!(s, before);
    }
}
#[test]
fn espionage_reveals_only_the_active_view_and_enemy_defenses() {
    use uoc_domain::{FactionId, HexId};
    let mut s = state(false, false, 1);
    let action = GameAction::CardEspionage {
        position: CardPosition(2),
    };
    let before = s.clone();
    assert_eq!(
        submit(&mut s, action.clone()),
        Err(RuleRejection::WrongCardMetaType.into())
    );
    assert_eq!(s, before);
    s.battle_resources
        .cards
        .as_mut()
        .unwrap()
        .deck
        .get_mut(&CardPosition(2))
        .unwrap()
        .meta_type = "espionage".into();
    let f = s.turn().active_faction;
    let enemy = FactionId(2);
    for faction in [f, enemy] {
        s.visibility.hidden_hexes.insert(faction, [HexId(3)].into());
        s.visibility
            .intel_positions
            .insert(faction, [HexId(2)].into());
        s.visibility
            .intel_markers
            .insert(faction, [HexId(3)].into());
    }
    s.units.get_mut(&UnitId(1)).unwrap().has_defense_flag = true;
    for flag in [false, true] {
        s.units.get_mut(&UnitId(2)).unwrap().has_defense_flag = flag;
        let before = s.clone();
        let t = submit(&mut s, action.clone()).unwrap();
        assert_eq!(s.units[&UnitId(2)].hidden_defense, !flag);
        assert!(s.units[&UnitId(1)].hidden_defense);
        for sets in [
            &s.visibility.hidden_hexes,
            &s.visibility.intel_positions,
            &s.visibility.intel_markers,
        ] {
            assert!(sets[&f].is_empty());
            assert!(!sets[&enemy].is_empty());
        }
        assert!(s.battle_resources.cards.as_ref().unwrap().deck.is_empty());
        assert_eq!(
            t.events(),
            &[
                DomainEvent::CardDeckChanged,
                DomainEvent::VisibilityChanged { faction: f }
            ]
        );
        crate::transition::undo_delta(&mut s, t.delta()).unwrap();
        assert_eq!(s, before);
    }
}
#[test]
fn elite_store_replaces_each_inventory_and_undo_restores_it() {
    use crate::{BattleConferenceStores, ConferenceInventory, StoreItem, StoreOffer};
    let action = GameAction::CardEliteStore {
        position: CardPosition(2),
    };
    let offer = |price| StoreOffer {
        item: StoreItem::Specialist("medic".into()),
        nationality: uoc_domain::NationalityCode("N".into()),
        quantity: std::num::NonZeroU32::new(2).unwrap(),
        price,
    };
    let mut s = state(false, false, 12);
    let before = s.clone();
    assert_eq!(
        submit(&mut s, action.clone()),
        Err(RuleRejection::WrongCardMetaType.into())
    );
    assert_eq!(s, before);
    let b = s.battle_resources.cards.as_mut().unwrap();
    b.deck.get_mut(&CardPosition(2)).unwrap().meta_type = "store".into();
    b.conference_stores = Some(BattleConferenceStores::Active(
        [
            (
                "A".into(),
                ConferenceInventory {
                    store: vec![offer(0), offer(3)],
                    elite_store: Some(vec![offer(1)]),
                },
            ),
            (
                "B".into(),
                ConferenceInventory {
                    store: vec![],
                    elite_store: None,
                },
            ),
        ]
        .into_iter()
        .collect(),
    ));
    let hq = uoc_domain::HqId(4);
    s.hqs.insert(
        hq,
        crate::HqState {
            id: hq,
            faction: s.turn().active_faction,
            at: Some(uoc_domain::HexId(3)),
            command_points: 1,
            max_cp: 2,
            motor_pool_branch: None,
            motor_pool_flag: false,
            supply: 3,
            force_pool: vec![],
        },
    );
    let before = s.clone();
    let t = submit(&mut s, action.clone()).unwrap();
    let b = s.battle_resources.cards.as_ref().unwrap();
    assert!(b.deck.is_empty());
    let Some(BattleConferenceStores::Active(fronts)) = &b.conference_stores else {
        panic!("expected active fronts")
    };
    assert_eq!(fronts["A"].store, vec![offer(0), offer(3)]);
    assert_eq!(fronts["A"].elite_store, Some(vec![offer(0), offer(6)]));
    assert_eq!(fronts["B"].elite_store, Some(vec![]));
    assert_eq!(
        t.events(),
        &[DomainEvent::CardDeckChanged, DomainEvent::HqChanged { hq }]
    );
    crate::transition::undo_delta(&mut s, t.delta()).unwrap();
    assert_eq!(s, before);
    let Some(BattleConferenceStores::Active(fronts)) =
        &mut s.battle_resources.cards.as_mut().unwrap().conference_stores
    else {
        unreachable!()
    };
    fronts.get_mut("B").unwrap().store.push(offer(u64::MAX));
    let before = s.clone();
    assert!(matches!(
        submit(&mut s, action.clone()),
        Err(SimulationError::InvariantViolation {
            reason: "elite store price overflow"
        })
    ));
    assert_eq!(s, before);
    s.battle_resources.cards.as_mut().unwrap().conference_stores =
        Some(BattleConferenceStores::NoFront);
    let before = s.clone();
    let t = submit(&mut s, action).unwrap();
    assert!(s.battle_resources.cards.as_ref().unwrap().deck.is_empty());
    crate::transition::undo_delta(&mut s, t.delta()).unwrap();
    assert_eq!(s, before);
}

fn truck_card_state() -> GameState {
    let mut s = state(false, false, 1);
    s.battle_resources
        .cards
        .as_mut()
        .unwrap()
        .deck
        .get_mut(&CardPosition(2))
        .unwrap()
        .meta_type = "truck".into();
    s
}
#[test]
fn truck_card_without_hq_increments_only_current_slot() {
    use uoc_logistics::trucks::TruckQueue;
    let mut s = truck_card_state();
    let faction = s.turn().active_faction;
    let action = GameAction::CardTruck {
        position: CardPosition(2),
        hq_id: uoc_domain::HqId(0),
    };
    s.battle_resources
        .truck_queues
        .insert(faction, TruckQueue::from_slots(vec![2, 4]));
    let before = s.clone();
    let t = submit(&mut s, action).unwrap();
    assert_eq!(s.battle_resources.truck_queues[&faction].slots(), &[3, 4]);
    assert!(s.battle_resources.cards.as_ref().unwrap().deck.is_empty());
    assert_eq!(t.events(), &[DomainEvent::TrucksChanged { faction }]);
    crate::transition::undo_delta(&mut s, t.delta()).unwrap();
    assert_eq!(s, before);
}
#[test]
fn truck_card_hq_flag_and_unit_assignments_commit_together() {
    let mut s = truck_card_state();
    let id = uoc_domain::HqId(3);
    let faction = s.turn().active_faction;
    let u = UnitId(1);
    let action = GameAction::CardTruck {
        position: CardPosition(2),
        hq_id: id,
    };
    s.hqs.insert(
        id,
        crate::HqState {
            id,
            faction,
            at: Some(uoc_domain::HexId(1)),
            command_points: 0,
            max_cp: 3,
            supply: 0,
            motor_pool_flag: false,
            motor_pool_branch: Some((0, 1)),
            force_pool: vec![],
        },
    );
    let before = s.clone();
    assert_eq!(
        submit(&mut s, action.clone()),
        Err(RuleRejection::HqCannotMotorPool.into())
    );
    assert_eq!(s, before);
    s.hqs.get_mut(&id).unwrap().motor_pool_branch = Some((1, 1));
    s.units.get_mut(&u).unwrap().hq = Some(id);
    for (equipped, ap, pool, eligible) in [
        (false, 1, None, true),
        (true, 3, None, false),
        (false, 2, None, false),
        (false, 0, None, false),
        (false, 3, Some(crate::state::MotorPoolState::Used), false),
    ] {
        let unit = s.units.get_mut(&u).unwrap();
        unit.has_equipment = equipped;
        unit.action_points = ap;
        unit.motor_pool = pool;
        let before = s.clone();
        let t = submit(&mut s, action.clone()).unwrap();
        assert!(s.hqs[&id].motor_pool_flag);
        assert_eq!(
            s.units[&u].motor_pool,
            if eligible {
                Some(crate::state::MotorPoolState::Available)
            } else {
                pool
            }
        );
        let mut events = vec![DomainEvent::HqChanged { hq: id }];
        if eligible {
            events.push(DomainEvent::UnitMotorPoolChanged { unit: u });
        }
        assert_eq!(t.events(), events.as_slice());
        crate::transition::undo_delta(&mut s, t.delta()).unwrap();
        assert_eq!(s, before);
    }
}
#[test]
fn pending_card_consumption_and_unit_creation_round_trip() {
    for limit in [1, 3] {
        for unit in [None, Some(UnitId(27))] {
            let mut s = state(true, false, 10);
            let b = s.battle_resources.cards.as_mut().unwrap();
            let mut card = b.deck[&CardPosition(2)].clone();
            card.unit = unit;
            card.meta_type = "divisional_reward".into();
            let p = crate::PendingCardInput {
                card: card.clone(),
                new_unit: Some(crate::CardUnitRecord {
                    unit_type: "test".into(),
                    name_brief: "x".into(),
                    name_full: "xx".into(),
                    active_steps: 0,
                    xp: 0,
                }),
            };
            b.pending_rewards = Some(crate::PendingCardBudget {
                deck_limit: limit,
                pending: vec![p.clone(), p],
                units: Default::default(),
                used_units_by_type: Default::default(),
            });
            let action = |at, u| GameAction::AddPendingCard {
                position: CardPosition(at),
                card_type: card.card_type.clone(),
                unit_id: u,
            };
            let before = s.clone();
            for (at, err) in [
                (2, RuleRejection::CardPositionOccupied),
                (0, RuleRejection::NoPendingReward),
            ] {
                assert_eq!(
                    submit(&mut s, action(at, Some(UnitId(99)))),
                    Err(err.into())
                );
                assert_eq!(s, before);
            }
            let t = submit(&mut s, action(0, unit)).unwrap();
            let b = s.battle_resources.cards.as_ref().unwrap();
            let r = b.pending_rewards.as_ref().unwrap();
            assert_eq!(r.pending.len(), 1);
            assert_eq!(t.events(), &[DomainEvent::CardDeckChanged]);
            assert_eq!(b.prestige, 10);
            if limit == 3 {
                let added = &b.deck[&CardPosition(1)];
                assert!(added.is_free && !added.used);
                assert_eq!(added.unit, unit);
                if let Some(id) = unit {
                    assert_eq!(r.used_units_by_type["sample"], vec![id]);
                    assert_eq!((r.units[&id].active_steps, r.units[&id].xp), (6, 300));
                } else {
                    assert!(r.units.is_empty());
                }
            } else {
                assert_eq!(b.deck.len(), 1);
                assert!(r.units.is_empty() && r.used_units_by_type.is_empty());
            }
            crate::transition::undo_delta(&mut s, t.delta()).unwrap();
            assert_eq!(s, before);
        }
    }
}
#[test]
fn pending_auto_slot_uses_first_gap_without_scanning_to_limit() {
    for (occupied, limit, expected) in [
        (vec![1, 2], 3, 3),
        (vec![1, 3, usize::MAX], 4, 2),
        (vec![], usize::MAX, 1),
    ] {
        let mut s = state(false, false, 10);
        let b = s.battle_resources.cards.as_mut().unwrap();
        let mut card = b.deck.remove(&CardPosition(2)).unwrap();
        card.unit = None;
        for pos in occupied {
            b.deck.insert(CardPosition(pos), card.clone());
        }
        let action = GameAction::AddPendingCard {
            position: CardPosition(0),
            card_type: card.card_type.clone(),
            unit_id: None,
        };
        b.pending_rewards = Some(crate::PendingCardBudget {
            deck_limit: limit,
            pending: vec![crate::PendingCardInput {
                card,
                new_unit: None,
            }],
            units: Default::default(),
            used_units_by_type: Default::default(),
        });
        let before = s.clone();
        let t = submit(&mut s, action).unwrap();
        assert!(
            s.battle_resources
                .cards
                .as_ref()
                .unwrap()
                .deck
                .contains_key(&CardPosition(expected))
        );
        crate::transition::undo_delta(&mut s, t.delta()).unwrap();
        assert_eq!(s, before);
    }
}
fn move_card(from: usize, to: usize) -> GameAction {
    GameAction::ChangeCardPosition {
        from_position: CardPosition(from),
        to_position: CardPosition(to),
    }
}
#[test]
fn artillery_preparation_commits_flag_and_card_together() {
    for persistent in [false, true] {
        for previous_flag in [false, true] {
            let mut state = state(false, false, 10);
            state
                .battle_resources
                .cards
                .as_mut()
                .unwrap()
                .deck
                .get_mut(&CardPosition(2))
                .unwrap()
                .persistent = persistent;
            state.battle_resources.arty_prep = previous_flag;
            let before = state.clone();
            let t = submit(
                &mut state,
                GameAction::CardArtyPrep {
                    position: CardPosition(2),
                },
            )
            .unwrap();
            assert!(state.battle_resources.arty_prep);
            assert_eq!(
                state
                    .battle_resources
                    .cards
                    .as_ref()
                    .unwrap()
                    .deck
                    .get(&CardPosition(2))
                    .map(|c| c.used),
                persistent.then_some(true)
            );
            assert_eq!(t.events(), &[DomainEvent::CardDeckChanged]);
            assert_eq!(
                state.action_history().len(),
                before.action_history().len() + 1
            );
            crate::transition::undo_delta(&mut state, t.delta()).unwrap();
            assert_eq!(state, before);
        }
    }
}
#[test]
fn artillery_preparation_checks_phase_position_use_then_type() {
    for (phase, position, used, rejection) in [
        (1, 3, true, RuleRejection::InvalidPhase),
        (0, 3, true, RuleRejection::NoCard),
        (0, 2, true, RuleRejection::CardAlreadyUsed),
        (0, 2, false, RuleRejection::WrongCardMetaType),
    ] {
        let mut state = state(used, false, 10);
        state.turn.phase_index = phase;
        state.turn.active_faction = state.turn_sequence[phase];
        state
            .battle_resources
            .cards
            .as_mut()
            .unwrap()
            .deck
            .get_mut(&CardPosition(2))
            .unwrap()
            .meta_type = "other".into();
        let before = state.clone();
        assert_eq!(
            submit(
                &mut state,
                GameAction::CardArtyPrep {
                    position: CardPosition(position)
                }
            ),
            Err(rejection.into())
        );
        assert_eq!(state, before);
    }
}
#[test]
fn power_hq_refills_current_cp_and_undoes_card_and_hq() {
    let mut s = state(false, false, 1);
    let cards = s.battle_resources.cards.as_mut().unwrap();
    let card = cards.deck.get_mut(&CardPosition(2)).unwrap();
    card.meta_type = "power_hq".into();
    card.persistent = true;
    s.hqs.insert(
        uoc_domain::HqId(7),
        crate::HqState {
            id: uoc_domain::HqId(7),
            faction: s.turn().active_faction,
            at: Some(uoc_domain::HexId(3)),
            command_points: 1,
            max_cp: 4,
            motor_pool_branch: None,
            motor_pool_flag: false,
            supply: 3,
            force_pool: vec![],
        },
    );
    let before = s.clone();
    let t = submit(
        &mut s,
        GameAction::CardPowerHq {
            position: CardPosition(2),
            hq_id: uoc_domain::HqId(7),
        },
    )
    .unwrap();
    assert_eq!(s.hqs[&uoc_domain::HqId(7)].command_points, 4);
    assert!(s.battle_resources.cards.as_ref().unwrap().deck[&CardPosition(2)].used);
    assert_eq!(
        t.events(),
        &[DomainEvent::HqChanged {
            hq: uoc_domain::HqId(7)
        }]
    );
    // Undo restores CP first. A later deck mismatch must replay that CP edit.
    let mut divergent = s.clone();
    divergent.battle_resources.cards.as_mut().unwrap().prestige += 1;
    let divergent_before = divergent.clone();
    assert_eq!(
        crate::transition::undo_delta(&mut divergent, t.delta()),
        Err(SimulationError::InvalidPatch("card budget mismatch"))
    );
    assert_eq!(divergent, divergent_before);
    crate::transition::undo_delta(&mut s, t.delta()).unwrap();
    assert_eq!(s, before);
}

#[test]
fn power_hq_rejects_target_without_mutating_card_or_hq() {
    for (hq, faction, supply, cp, rejection) in [
        (
            uoc_domain::HqId(8),
            uoc_domain::FactionId(2),
            3,
            1,
            RuleRejection::ForeignHq,
        ),
        (
            uoc_domain::HqId(8),
            uoc_domain::FactionId(1),
            2,
            1,
            RuleRejection::HqCannotRefill,
        ),
        (
            uoc_domain::HqId(8),
            uoc_domain::FactionId(1),
            3,
            4,
            RuleRejection::HqCannotRefill,
        ),
    ] {
        let mut s = state(false, false, 1);
        s.battle_resources
            .cards
            .as_mut()
            .unwrap()
            .deck
            .get_mut(&CardPosition(2))
            .unwrap()
            .meta_type = "power_hq".into();
        s.hqs.insert(
            hq,
            crate::HqState {
                id: hq,
                faction,
                at: Some(uoc_domain::HexId(3)),
                command_points: cp,
                max_cp: 4,
                motor_pool_branch: None,
                motor_pool_flag: false,
                supply,
                force_pool: vec![],
            },
        );
        let before = s.clone();
        assert_eq!(
            submit(
                &mut s,
                GameAction::CardPowerHq {
                    position: CardPosition(2),
                    hq_id: hq
                }
            ),
            Err(rejection.into())
        );
        assert_eq!(s, before);
    }
}

fn reward(kind: &str) -> crate::AssetCardReward {
    crate::AssetCardReward {
        reward_type: kind.into(),
        asset: "air".into(),
    }
}

#[test]
fn play_card_applies_both_rewards_to_same_asset_in_order() {
    for (first, second, total, turn, ready) in [
        ("asset_1", "uses_3", None, 1, 1),
        ("uses_3", "asset_1", Some(4), 2, 2),
    ] {
        let mut s = state(false, false, 1);
        let c = s
            .battle_resources
            .cards
            .as_mut()
            .unwrap()
            .deck
            .get_mut(&CardPosition(2))
            .unwrap();
        c.reward = Some(reward(first));
        c.secondary_reward = Some(reward(second));
        c.persistent = total.is_some();
        let before = s.clone();
        let t = submit(
            &mut s,
            GameAction::PlayCard {
                position: CardPosition(2),
            },
        )
        .unwrap();
        let b = s.battle_resources.cards.as_ref().unwrap();
        assert_eq!(b.player_assets.len(), 1);
        let a = &b.player_assets[0];
        assert_eq!(
            (a.uses_total, a.uses_turn, a.to_use, a.to_use_not_used),
            (total, turn, ready, total.map(|_| 0))
        );
        assert_eq!(
            b.deck.get(&CardPosition(2)).map(|c| c.used),
            total.map(|_| true)
        );
        let event = |r| DomainEvent::TheaterAssetReward {
            asset: "air".into(),
            number: if r == "uses_3" { 3 } else { 1 },
            total_uses: r != "asset_1",
        };
        assert_eq!(
            t.events(),
            &[event(first), event(second), DomainEvent::CardDeckChanged]
        );
        crate::transition::undo_delta(&mut s, t.delta()).unwrap();
        assert_eq!(s, before);
    }
}
#[test]
fn play_card_restores_waiting_uses_and_rejects_atomically() {
    let mut s = state(false, false, 1);
    let action = GameAction::PlayCard {
        position: CardPosition(2),
    };
    let before = s.clone();
    assert_eq!(
        submit(&mut s, action.clone()),
        Err(RuleRejection::InvalidCardReward.into())
    );
    assert_eq!(s, before);
    let cards = s.battle_resources.cards.as_mut().unwrap();
    let card = cards.deck.get_mut(&CardPosition(2)).unwrap();
    card.reward = Some(reward("uses_1"));
    card.secondary_reward = Some(reward("bad"));
    cards.player_assets.push(crate::TheaterAssetState {
        type_tag: "air".into(),
        uses_turn: 3,
        to_use: 0,
        uses_total: Some(0),
        to_use_not_used: Some(2),
    });
    let before = s.clone();
    assert!(matches!(
        submit(&mut s, action.clone()),
        Err(SimulationError::InvariantViolation { .. })
    ));
    assert_eq!(s, before);
    s.battle_resources
        .cards
        .as_mut()
        .unwrap()
        .deck
        .get_mut(&CardPosition(2))
        .unwrap()
        .secondary_reward = None;
    let before = s.clone();
    let t = submit(&mut s, action).unwrap();
    let asset = &s.battle_resources.cards.as_ref().unwrap().player_assets[0];
    assert_eq!(
        (
            asset.uses_total,
            asset.uses_turn,
            asset.to_use,
            asset.to_use_not_used
        ),
        (Some(1), 3, 1, Some(1))
    );
    crate::transition::undo_delta(&mut s, t.delta()).unwrap();
    assert_eq!(s, before);
}
fn recoup(at: usize) -> GameAction {
    GameAction::RecoupCard {
        position: CardPosition(at),
    }
}
#[test]
fn moving_card_rekeys_without_changing_card_or_prestige() {
    let mut state = state(true, true, 12);
    let before = state.clone();
    let t = submit(&mut state, move_card(2, 0)).unwrap();
    let cards = state.battle_resources().cards.as_ref().unwrap();
    assert_eq!(cards.deck.len(), 1);
    assert_eq!(
        cards.deck[&CardPosition(0)],
        before.battle_resources().cards.as_ref().unwrap().deck[&CardPosition(2)]
    );
    assert_eq!(cards.prestige, 12);
    assert_eq!(t.events(), &[DomainEvent::CardDeckChanged]);
    assert_eq!(state.revision(), before.revision() + 1);
    assert_eq!(
        state.action_history().len(),
        before.action_history().len() + 1
    );
    crate::transition::undo_delta(&mut state, t.delta()).unwrap();
    assert_eq!(state, before);
}
#[test]
fn move_undo_checks_both_slots_before_transferring_the_card() {
    let mut s = state(false, false, 12);
    let t = submit(&mut s, move_card(2, 0)).unwrap();
    for occupied_destination in [true, false] {
        let mut divergent = s.clone();
        let deck = &mut divergent.battle_resources.cards.as_mut().unwrap().deck;
        if occupied_destination {
            deck.insert(CardPosition(2), deck[&CardPosition(0)].clone());
        } else {
            deck.get_mut(&CardPosition(0)).unwrap().used = true;
        }
        let before = divergent.clone();
        assert_eq!(
            crate::transition::undo_delta(&mut divergent, t.delta()),
            Err(SimulationError::InvalidPatch("move card slot mismatch"))
        );
        assert_eq!(divergent, before);
    }
}
#[test]
fn failed_recoup_undo_restores_card_removal_if_prestige_mismatches() {
    let mut s = state(false, false, 12);
    let t = submit(&mut s, recoup(2)).unwrap();
    s.battle_resources.cards.as_mut().unwrap().prestige = 20;
    let before = s.clone();
    assert_eq!(
        crate::transition::undo_delta(&mut s, t.delta()),
        Err(SimulationError::InvalidPatch("prestige mismatch"))
    );
    assert_eq!(s, before);
}
#[test]
fn recoup_used_and_free_are_independent() {
    for used in [false, true] {
        for free in [false, true] {
            let mut state = state(used, free, 12);
            let before = state.clone();
            let t = submit(&mut state, recoup(2)).unwrap();
            let cards = state.battle_resources().cards.as_ref().unwrap();
            assert!(cards.deck.is_empty());
            assert_eq!(cards.prestige, if used || free { 12 } else { 19 });
            let mut events = vec![DomainEvent::CardDeckChanged];
            if !used {
                events.push(DomainEvent::PrestigeChanged);
            }
            assert_eq!(t.events(), events.as_slice());
            crate::transition::undo_delta(&mut state, t.delta()).unwrap();
            assert_eq!(state, before);
        }
    }
}
#[test]
fn deck_refusals_follow_source_order_and_are_atomic() {
    let mut state = state(false, false, i64::MAX);
    for (phase, action, error) in [
        (0, move_card(3, 2), RuleRejection::NoCard.into()),
        (
            0,
            move_card(2, 2),
            RuleRejection::CardPositionOccupied.into(),
        ),
        (0, recoup(3), RuleRejection::NoCard.into()),
        (
            0,
            recoup(2),
            SimulationError::InvariantViolation {
                reason: "prestige overflow",
            },
        ),
        (1, recoup(3), RuleRejection::InvalidPhase.into()),
        (1, move_card(3, 2), RuleRejection::InvalidPhase.into()),
    ] {
        state.turn.phase_index = phase;
        state.turn.active_faction = state.turn_sequence[phase];
        let before = state.clone();
        assert_eq!(submit(&mut state, action), Err(error));
        assert_eq!(state, before);
    }
}

#[test]
fn air_supply_from_faction_stock_restores_the_ordered_queue_and_undoes() {
    use uoc_domain::{ActionIntent, FactionId};
    let id = UnitId(1);
    let actor = FactionId(1);
    let mut scenario = uoc_scenario::fixtures::synthetic_duel();
    scenario.initial_units[0].recovery_movement = Some(uoc_scenario::RecoveryMovement::Mountain);
    let stock = crate::TheaterAssetState {
        type_tag: "air_supply".into(),
        uses_total: Some(1),
        uses_turn: 1,
        to_use: 1,
        to_use_not_used: None,
    };
    let mut session = SimulationSession::from_scenario(&scenario)
        .unwrap()
        .with_theater_stocks([(actor, vec![stock])].into())
        .unwrap()
        .with_supply_conditions(
            Default::default(),
            [(
                id,
                crate::InitialSupplyCondition {
                    level: 0,
                    xp: 100,
                    ap: 0,
                    mp: 2,
                },
            )]
            .into(),
        )
        .unwrap()
        .with_unit_losses(
            id,
            1,
            vec![crate::SpecialistState {
                type_tag: "engineer".into(),
                active: false,
                captured: false,
            }],
            crate::RecoveryQueue {
                inactive: vec![
                    crate::RecoveryLoss::Specialist(0),
                    crate::RecoveryLoss::Step,
                    crate::RecoveryLoss::Step,
                ],
                tow_blocked: Default::default(),
            },
        )
        .unwrap();
    let before = session.state_for_tests().clone();
    let action = GameAction::AirSupply { unit_id: id };
    let t = session
        .player_seat(actor)
        .submit(ActionIntent::new(0, action.clone()))
        .unwrap();
    let mut after = session.state_for_tests().clone();
    let u = &after.units[&id];
    assert_eq!(
        (
            u.active_steps,
            u.suppressed_steps,
            u.move_points,
            u.action_points,
            u.supplied_by
        ),
        (2, 1, 3, 3, 2)
    );
    assert!(u.specialists[0].active);
    assert_eq!(
        u.recovery_queue.as_ref().unwrap().inactive,
        [crate::RecoveryLoss::Step]
    );
    let stock = &after.battle_resources.theater_assets[&actor][0];
    assert_eq!((stock.to_use, stock.uses_total), (0, Some(0)));
    assert_eq!(
        session
            .player_seat(actor)
            .submit(ActionIntent::new(1, action)),
        Err(RuleRejection::InsufficientResources.into())
    );
    assert_eq!(session.state_for_tests(), &after);
    crate::transition::undo_delta(&mut after, t.delta()).unwrap();
    assert_eq!(after, before);
}
