use crate::test_support::{assert_failure, rejections, round_trip, submit};
use crate::{
    BattleCardBudget, BattleDeckCard, GameState, RuleRejection, SimulationError, SimulationSession,
};
use uoc_domain::{CardPosition, CardTypeTag, DomainEvent, GameAction, HexId, HqId, UnitId};

fn add_hq(s: &mut GameState, id: HqId, at: HexId, cp: i32, max_cp: i32) -> &mut crate::HqState {
    let faction = s.turn().active_faction;
    let hq = crate::HqState {
        id,
        faction,
        at: Some(at),
        command_points: cp,
        max_cp,
        motor_pool_branch: None,
        motor_pool_flag: false,
        supply: 3,
        force_pool: vec![],
    };
    s.hqs.insert(id, hq);
    s.hqs.get_mut(&id).unwrap()
}

fn air_stock(uses_total: Option<u32>) -> crate::TheaterAssetState {
    crate::TheaterAssetState {
        type_tag: "air_supply".into(),
        uses_total,
        uses_turn: 1,
        to_use: 1,
        to_use_not_used: None,
    }
}

fn cards_mut(s: &mut GameState) -> &mut BattleCardBudget {
    s.battle_resources.cards.as_mut().unwrap()
}

// Override only the fields relevant to this case, before session validation.
macro_rules! fixture {
    ($prestige:expr, $meta:expr $(, $field:ident: $value:expr)* $(,)?) => {
        with_card($prestige, BattleDeckCard { $($field: $value,)* ..card($meta) })
    };
}

fn card(meta: &str) -> BattleDeckCard {
    BattleDeckCard {
        card_type: CardTypeTag("sample".into()),
        meta_type: meta.into(),
        persistent: false,
        reward: None,
        secondary_reward: None,
        unit: Some(UnitId(9)),
        used: false,
        is_free: false,
        recoup: 7,
    }
}

fn with_card(prestige: i64, card: BattleDeckCard) -> GameState {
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

fn sample_card(s: &mut GameState) -> &mut BattleDeckCard {
    cards_mut(s).deck.get_mut(&CardPosition(2)).unwrap()
}

fn state(prestige: i64) -> GameState {
    fixture!(prestige, "arty_prep")
}

#[test]
fn hq_emergency_spends_cp_only_after_resolving_target_and_undoes_both() {
    let mut s = state(0);
    let id = UnitId(1);
    let h = HqId(4);
    let at = HexId(1);
    let action = GameAction::EmergencySupply {
        hq_id: h,
        unit_id: id,
    };
    add_hq(&mut s, h, at, 1, 3);
    let fails = |s: &mut GameState, error| assert_failure(s, action.clone(), error);
    let missing = SimulationError::NotImplemented("action_supply_emergency");
    let u = s.units.get_mut(&id).unwrap();
    u.at = Some(at);
    u.hq = Some(h);
    u.supply_level = 1;
    fails(&mut s, missing.clone());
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
    fails(&mut s, RuleRejection::InsufficientResources.into());
    s.hqs.get_mut(&h).unwrap().command_points = 3;
    fails(&mut s, RuleRejection::UnitIneligible.into());
    s.emergency_hqs.get_mut(&h).unwrap().area.insert(at);
    // Branch and target gates are independent of knowing a reachable hex.
    let terms = s.emergency_hqs.get_mut(&h).unwrap().action.take().unwrap();
    let locked = crate::HqActionTerms {
        level: 0,
        ..terms.clone()
    };
    for branch in [None, Some(locked)] {
        s.emergency_hqs.get_mut(&h).unwrap().action = branch;
        fails(&mut s, RuleRejection::HqActionUnavailable.into());
    }
    s.emergency_hqs.get_mut(&h).unwrap().action = Some(terms);
    s.units.get_mut(&id).unwrap().hq = None;
    fails(&mut s, RuleRejection::UnitIneligible.into());
    s.units.get_mut(&id).unwrap().hq = Some(h);
    for (level, expected) in [
        (-1, missing.clone()),
        (3, RuleRejection::UnitIneligible.into()),
        (4, missing.clone()),
    ] {
        let mut invalid = s.clone();
        invalid.units.get_mut(&id).unwrap().supply_level = level;
        fails(&mut invalid, expected);
    }
    round_trip(&mut s, action.clone(), |s, _, before| {
        assert_eq!(s.hqs[&h].command_points, 1);
        assert_eq!(
            (s.units[&id].supply_level, s.units[&id].supplied_by),
            (3, 1)
        );
        assert_eq!(s.battle_resources, before.battle_resources);
        fails(s, missing);
    });
}
#[test]
fn hq_supply_live_bridge_and_second_command_round_trip() {
    use uoc_domain::HexEdge;
    let mut s = state(0);
    let h = HqId(7);
    let origin = HexId(1);
    let target = HexId(3);
    let edge = HexEdge::new(origin, target).unwrap();
    let faction = s.turn().active_faction;
    add_hq(&mut s, h, origin, 3, 3);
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
    assert_failure(&mut s, act(2), RuleRejection::UnitIneligible.into());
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
        let mut s = state(0);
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
        let missing = SimulationError::MissingActionInputs(action.kind());
        rejections!(&mut s; action.clone() => RuleRejection::InsufficientResources);
        cards_mut(&mut s).player_assets.push(air_stock(Some(2)));
        s.units.get_mut(&id).unwrap().suppressed_steps = 2;
        assert_failure(&mut s, action.clone(), missing.clone());
        s.units.get_mut(&id).unwrap().suppressed_steps = 0;
        round_trip(&mut s, action.clone(), |s, _, _| {
            let u = &s.units[&id];
            assert_eq!((u.supply_level, u.supplied_by), (3, 2));
            assert_eq!(u.action_points, if level < 2 { 3 } else { 1 });
            assert_eq!(u.move_points, if level == 0 { 3 } else { 2 });
            let a = &s.battle_resources.cards.as_ref().unwrap().player_assets[0];
            assert_eq!((a.to_use, a.uses_total), (0, Some(1)));
        });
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
            if supported {
                round_trip(&mut s, action.clone(), |s, _, before| {
                    let u = &s.units[&id];
                    assert_eq!((u.active_steps, u.suppressed_steps), (2 + suppressed, 0));
                    assert_eq!(u.specialists, before.units[&id].specialists);
                });
            } else {
                assert_failure(&mut s, action.clone(), missing.clone());
            }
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
    let [towed, mobile] = ["towed", "mobile"].map(|tag| SpecialistState {
        type_tag: tag.into(),
        active: false,
        captured: false,
    });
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
            .with_unit_losses(id, 1, vec![towed.clone(), mobile.clone()], invalid)
            .is_err()
    );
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
    s.battle_resources
        .theater_assets
        .insert(faction, vec![air_stock(None)]);
    round_trip(&mut s, GameAction::AirSupply { unit_id: id }, |s, _, _| {
        let unit = &s.units[&id];
        assert!(!unit.specialists[0].active && unit.specialists[1].active);
        assert_eq!(unit.suppressed_steps, 1);
        assert_eq!(
            unit.recovery_queue.as_ref().unwrap().inactive,
            [Step, Specialist(0)]
        );
    });
}
#[test]
fn recovery_uses_current_hex_relief_and_catalog_movement() {
    use uoc_scenario::{RecoveryMovement as Movement, terrain_supply::TerrainRelief as Relief};
    let mut s = state(0);
    let id = UnitId(1);
    let at = uoc_domain::HexId(1);
    let faction = s.turn().active_faction;
    cards_mut(&mut s).player_assets.push(air_stock(None));
    for (relief, movement, xp, count) in [
        (Relief::Mountain, Some(Movement::Other), 0, 3),
        (Relief::Other, None, 0, 1),
        (Relief::Mountain, Some(Movement::Other), 100, 1),
        (Relief::Mountain, Some(Movement::Mountain), 100, 2),
        (Relief::Alpine, None, 100, 2),
        (Relief::Other, None, 100, 2),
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
        round_trip(&mut s, GameAction::AirSupply { unit_id: id }, |s, _, _| {
            let unit = &s.units[&id];
            assert_eq!(
                (unit.active_steps, unit.suppressed_steps),
                (1 + count, 3 - count)
            );
        });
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
        rejections!(&mut s;
            GameAction::LongRangeRecon { uv: HexId(0) } => RuleRejection::InvalidReconPosition,
        );
        round_trip(&mut s, action.clone(), |s, _, before| {
            assert_eq!(s.visibility.hidden_hexes, before.visibility.hidden_hexes);
            assert_eq!(s.visibility.intel_markers[&faction], [HexId(3)].into());
            assert_eq!(s.visibility.intel_positions[&faction], [HexId(4)].into());
            let a = &s.battle_resources.theater_assets[&faction][0];
            assert_eq!(a.uses_total, total.map(|n| n - 1));
            assert_eq!(a.to_use, 1);
            round_trip(s, action.clone(), |s, _, surveyed| {
                assert_eq!(s.visibility, surveyed.visibility);
                rejections!(s; action.clone() => RuleRejection::InsufficientResources);
            });
        });
    }
}
#[test]
fn espionage_reveals_only_the_active_view_and_enemy_defenses() {
    use uoc_domain::{FactionId, HexId};
    let mut s = state(1);
    let action = GameAction::CardEspionage {
        position: CardPosition(2),
    };
    rejections!(&mut s; action.clone() => RuleRejection::WrongCardMetaType);
    sample_card(&mut s).meta_type = "espionage".into();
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
        round_trip(&mut s, action.clone(), |s, t, _| {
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
        });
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
    let mut s = state(12);
    rejections!(&mut s; action.clone() => RuleRejection::WrongCardMetaType);
    let b = cards_mut(&mut s);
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
    let hq = HqId(4);
    add_hq(&mut s, hq, HexId(3), 1, 2);
    round_trip(&mut s, action.clone(), |s, t, _| {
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
    });
    let Some(BattleConferenceStores::Active(fronts)) = &mut cards_mut(&mut s).conference_stores
    else {
        unreachable!()
    };
    fronts.get_mut("B").unwrap().store.push(offer(u64::MAX));
    let overflow = SimulationError::InvariantViolation {
        reason: "elite store price overflow",
    };
    assert_failure(&mut s, action.clone(), overflow);
    cards_mut(&mut s).conference_stores = Some(BattleConferenceStores::NoFront);
    round_trip(&mut s, action, |s, _, _| {
        assert!(s.battle_resources.cards.as_ref().unwrap().deck.is_empty());
    });
}
#[test]
fn truck_card_without_hq_increments_only_current_slot() {
    use uoc_logistics::trucks::TruckQueue;
    let mut s = fixture!(1, "truck");
    let faction = s.turn().active_faction;
    let action = GameAction::CardTruck {
        position: CardPosition(2),
        hq_id: uoc_domain::HqId(0),
    };
    s.battle_resources
        .truck_queues
        .insert(faction, TruckQueue::from_slots(vec![2, 4]));
    round_trip(&mut s, action, |s, t, _| {
        assert_eq!(s.battle_resources.truck_queues[&faction].slots(), &[3, 4]);
        assert!(s.battle_resources.cards.as_ref().unwrap().deck.is_empty());
        assert_eq!(t.events(), &[DomainEvent::TrucksChanged { faction }]);
    });
}
#[test]
fn truck_card_hq_flag_and_unit_assignments_commit_together() {
    let mut s = fixture!(1, "truck");
    let id = HqId(3);
    let u = UnitId(1);
    let action = GameAction::CardTruck {
        position: CardPosition(2),
        hq_id: id,
    };
    let hq = add_hq(&mut s, id, HexId(1), 0, 3);
    hq.supply = 0;
    hq.motor_pool_branch = Some((0, 1));
    rejections!(&mut s; action.clone() => RuleRejection::HqCannotMotorPool);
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
        round_trip(&mut s, action.clone(), |s, t, _| {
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
        });
    }
}
#[test]
fn pending_card_consumption_and_unit_creation_round_trip() {
    for limit in [1, 3] {
        for unit in [None, Some(UnitId(27))] {
            let mut s = fixture!(10, "arty_prep", used: true);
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
            rejections!(&mut s;
                action(2, Some(UnitId(99))) => RuleRejection::CardPositionOccupied,
                action(0, Some(UnitId(99))) => RuleRejection::NoPendingReward,
            );
            round_trip(&mut s, action(0, unit), |s, t, _| {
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
            });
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
        let mut s = state(10);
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
        round_trip(&mut s, action, |s, _, _| {
            let deck = &s.battle_resources.cards.as_ref().unwrap().deck;
            assert!(deck.contains_key(&CardPosition(expected)));
        });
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
            let mut state = fixture!(10, "arty_prep", persistent: persistent);
            state.battle_resources.arty_prep = previous_flag;
            let action = GameAction::CardArtyPrep {
                position: CardPosition(2),
            };
            round_trip(&mut state, action, |state, t, _| {
                assert!(state.battle_resources.arty_prep);
                let deck = &state.battle_resources.cards.as_ref().unwrap().deck;
                assert_eq!(
                    deck.get(&CardPosition(2)).map(|c| c.used),
                    persistent.then_some(true)
                );
                assert_eq!(t.events(), &[DomainEvent::CardDeckChanged]);
            });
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
        let mut state = fixture!(10, "other", used: used);
        state.turn.phase_index = phase;
        state.turn.active_faction = state.turn_sequence[phase];
        let action = GameAction::CardArtyPrep {
            position: CardPosition(position),
        };
        assert_failure(&mut state, action, rejection.into());
    }
}
#[test]
fn power_hq_refills_current_cp_and_undoes_card_and_hq() {
    let mut s = fixture!(1, "power_hq", persistent: true);
    let hq = HqId(7);
    add_hq(&mut s, hq, HexId(3), 1, 4);
    let action = GameAction::CardPowerHq {
        position: CardPosition(2),
        hq_id: hq,
    };
    round_trip(&mut s, action, |s, t, _| {
        assert_eq!(s.hqs[&hq].command_points, 4);
        assert!(sample_card(s).used);
        assert_eq!(t.events(), &[DomainEvent::HqChanged { hq }]);
        // Undo restores CP first. A later deck mismatch must replay that CP edit.
        let mut divergent = s.clone();
        divergent.battle_resources.cards.as_mut().unwrap().prestige += 1;
        let divergent_before = divergent.clone();
        assert_eq!(
            crate::transition::undo_delta(&mut divergent, t.delta()),
            Err(SimulationError::InvalidPatch("card budget mismatch"))
        );
        assert_eq!(divergent, divergent_before);
    });
}

#[test]
fn power_hq_rejects_target_without_mutating_card_or_hq() {
    use uoc_domain::{FactionId, HqId};
    let hq = HqId(8);
    for (faction, supply, cp, rejection) in [
        (FactionId(2), 3, 1, RuleRejection::ForeignHq),
        (FactionId(1), 2, 1, RuleRejection::HqCannotRefill),
        (FactionId(1), 3, 4, RuleRejection::HqCannotRefill),
    ] {
        let mut s = fixture!(1, "power_hq");
        let target = add_hq(&mut s, hq, HexId(3), cp, 4);
        target.faction = faction;
        target.supply = supply;
        let action = GameAction::CardPowerHq {
            position: CardPosition(2),
            hq_id: hq,
        };
        assert_failure(&mut s, action, rejection.into());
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
        let mut s = fixture!(1, "arty_prep",
            reward: Some(reward(first)), secondary_reward: Some(reward(second)),
            persistent: total.is_some(),
        );
        let action = GameAction::PlayCard {
            position: CardPosition(2),
        };
        round_trip(&mut s, action, |s, t, _| {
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
        });
    }
}
#[test]
fn play_card_restores_waiting_uses_and_rejects_atomically() {
    check_waiting_uses(0, 2, 1);
    check_waiting_uses(u32::MAX - 2, 0, 3);
}

proptest::proptest! {
    #[test]
    fn total_rewards_restore_only_waiting_uses(
        stock in proptest::prop_oneof![0..=100u32, (u32::MAX - 3)..=u32::MAX],
        waiting in 0..=12u32, triple in proptest::bool::ANY,
    ) {
        check_waiting_uses(stock, waiting, if triple { 3 } else { 1 });
    }

    #[test]
    fn moving_then_recouping_is_reversible(
        used in proptest::bool::ANY, free in proptest::bool::ANY,
        prestige in 0..=i64::MAX, refund in 0..=i64::MAX,
        to in proptest::prop_oneof![0..2usize, 3..=usize::MAX],
    ) {
        check_move_and_recoup(used, free, prestige, refund, to);
    }
}

fn check_waiting_uses(stock: u32, waiting: u32, added: u32) {
    let mut s = state(1);
    let action = GameAction::PlayCard {
        position: CardPosition(2),
    };
    rejections!(&mut s; action.clone() => RuleRejection::InvalidCardReward);
    let cards = s.battle_resources.cards.as_mut().unwrap();
    let card = cards.deck.get_mut(&CardPosition(2)).unwrap();
    card.reward = Some(reward(&format!("uses_{added}")));
    card.secondary_reward = Some(reward("bad"));
    cards.player_assets.push(crate::TheaterAssetState {
        type_tag: "air".into(),
        uses_turn: waiting + 1,
        to_use: 0,
        uses_total: Some(stock),
        to_use_not_used: Some(waiting),
    });
    let total = stock.checked_add(added);
    let reason = if total.is_none() {
        "theater asset counter overflow"
    } else {
        "invalid secondary theater asset reward"
    };
    rejections!(&mut s; action.clone() => SimulationError::InvariantViolation { reason });
    let Some(total) = total else { return };
    sample_card(&mut s).secondary_reward = None;
    round_trip(&mut s, action, |s, _, _| {
        let asset = &s.battle_resources.cards.as_ref().unwrap().player_assets[0];
        assert_eq!(asset.uses_total, Some(total));
        assert_eq!(asset.uses_turn, waiting + 1);
        assert_eq!(asset.to_use, waiting.min(added));
        assert_eq!(asset.to_use_not_used, Some(waiting.saturating_sub(added)));
    });
}
fn recoup(at: usize) -> GameAction {
    GameAction::RecoupCard {
        position: CardPosition(at),
    }
}
#[test]
fn moving_card_rekeys_without_changing_card_or_prestige() {
    check_move_and_recoup(true, true, 12, 7, 0);
}

fn check_move_and_recoup(used: bool, free: bool, prestige: i64, refund: i64, to: usize) {
    let mut state = fixture!(prestige, "arty_prep", used: used, is_free: free, recoup: refund);
    round_trip(&mut state, move_card(2, to), |state, t, before| {
        let cards = state.battle_resources().cards.as_ref().unwrap();
        assert_eq!(cards.deck.len(), 1);
        assert_eq!(
            cards.deck[&CardPosition(to)],
            before.battle_resources().cards.as_ref().unwrap().deck[&CardPosition(2)]
        );
        assert_eq!(cards.prestige, prestige);
        assert_eq!(t.events(), &[DomainEvent::CardDeckChanged]);
        rejections!(state; recoup(2) => RuleRejection::NoCard);
        if let Some(expected) = prestige.checked_add(if used || free { 0 } else { refund }) {
            round_trip(state, recoup(to), |state, recouped, _| {
                let cards = state.battle_resources().cards.as_ref().unwrap();
                assert!(cards.deck.is_empty());
                assert_eq!(cards.prestige, expected);
                let mut events = vec![DomainEvent::CardDeckChanged];
                if !used {
                    events.push(DomainEvent::PrestigeChanged);
                }
                assert_eq!(recouped.events(), events);
            });
        } else {
            rejections!(state;
                recoup(to) => SimulationError::InvariantViolation { reason: "prestige overflow" },
            );
        }
    });
}
#[test]
fn move_undo_checks_both_slots_before_transferring_the_card() {
    let mut s = state(12);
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
    let mut s = state(12);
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
            check_move_and_recoup(used, free, 12, 7, 0);
            check_move_and_recoup(used, free, i64::MAX, 1, usize::MAX);
        }
    }
}
#[test]
fn deck_refusals_follow_source_order_and_are_atomic() {
    let mut state = state(i64::MAX);
    state.turn.phase_index = 0;
    state.turn.active_faction = state.turn_sequence[0];
    rejections!(&mut state;
        move_card(3, 2) => RuleRejection::NoCard,
        move_card(2, 2) => RuleRejection::CardPositionOccupied,
        recoup(3) => RuleRejection::NoCard,
        recoup(2) => SimulationError::InvariantViolation { reason: "prestige overflow" },
    );
    state.turn.phase_index = 1;
    state.turn.active_faction = state.turn_sequence[1];
    rejections!(&mut state;
        recoup(3) => RuleRejection::InvalidPhase,
        move_card(3, 2) => RuleRejection::InvalidPhase,
    );
}

#[test]
fn air_supply_from_faction_stock_restores_the_ordered_queue_and_undoes() {
    use uoc_domain::{ActionIntent, FactionId};
    let id = UnitId(1);
    let actor = FactionId(1);
    let mut scenario = uoc_scenario::fixtures::synthetic_duel();
    scenario.initial_units[0].recovery_movement = Some(uoc_scenario::RecoveryMovement::Mountain);
    let stock = air_stock(Some(1));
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
