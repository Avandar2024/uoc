use crate::*;
use uoc_domain::*;
use uoc_spatial::{HexMap, LandSea, legacy_grid::LegacyGrid};

const F: FactionId = FactionId(1);
const H: HqId = HqId(7);
const U: UnitId = UnitId(1);
const A: HexId = HexId(1);
const B: HexId = HexId(4);
fn grid() -> LegacyGrid {
    LegacyGrid::new(2, 3, 6).unwrap()
}
fn side() -> LegacyUvt {
    let p = grid().edge_uvt(A, B).unwrap();
    LegacyUvt {
        u: p.u as i32,
        v: p.v as i32,
        t: p.t as i32,
    }
}
fn battle(
    action: &GameAction,
    deployment: bool,
    ap: i32,
    edit: impl FnOnce(&mut OrderInputs),
) -> SimulationSession {
    let mut scenario = uoc_scenario::fixtures::synthetic_duel();
    let mut cells = scenario.map.cells().clone();
    let mut extra = cells[&A].clone();
    extra.id = HexId(0);
    cells.insert(extra.id, extra.clone());
    extra.id = HexId(5);
    cells.insert(extra.id, extra);
    for (id, c) in &mut cells {
        let uv = grid().uv(*id).unwrap();
        c.coord.u = uv.u as i32;
        c.coord.v = uv.v as i32;
        c.land_sea = Some(LandSea::Land);
    }
    let edge = HexEdge::new(A, B).unwrap();
    let river = scenario.map.edges()[&HexEdge::new(A, HexId(3)).unwrap()].clone();
    scenario.map = HexMap::from_parts(cells, [(edge, river)].into()).unwrap();
    scenario.initial_ownership.insert(B, Some(F));
    scenario.deployment_enabled.insert(F, deployment);
    scenario.initial_units[0].hq = Some(H);
    scenario.initial_hqs.push(uoc_scenario::InitialHq {
        id: H,
        faction: F,
        at: Some(A),
        supply: 3,
        max_cp: 3,
        cp: 3,
        motor_pool_branch: None,
        motor_pool_flag: false,
    });
    let mut objects = uoc_scenario::InitialMapObjects::default();
    if action.kind() == ActionKind::BridgeRepair {
        objects.permanent_bridges.insert(edge);
        objects.destroyed_bridges.insert(edge);
    }
    scenario.initial_map_objects = Some(objects);
    let budget = BattleCardBudget {
        deck: Default::default(),
        prestige: 5,
        player_assets: vec![],
        pending_rewards: None,
        conference_stores: None,
    };
    let session = SimulationSession::from_scenario_with_cards(&scenario, budget)
        .unwrap()
        .with_recon_inputs(grid(), Default::default())
        .unwrap()
        .with_emergency_hq_inputs(
            H,
            EmergencyHqInputs {
                area: [A].into(),
                action: None,
            },
        )
        .unwrap()
        .with_supply_conditions(
            WeatherState::default(),
            [(
                U,
                InitialSupplyCondition {
                    level: 3,
                    xp: 100,
                    ap,
                    mp: 4,
                },
            )]
            .into(),
        )
        .unwrap()
        .with_unit_losses(
            U,
            3,
            vec![],
            RecoveryQueue {
                inactive: vec![],
                tow_blocked: Default::default(),
            },
        )
        .unwrap();
    let mut record = scenario.initial_units[0].clone();
    record.legacy_id = UnitId(9);
    let unit = Arrival::from_record(&record, [A, B].into(), false);
    let term = HqActionTerms {
        level: 1,
        required_level: 1,
        cost: 2,
    };
    let mut data = OrderInputs {
        terms: [
            ((H, action.kind()), term.clone()),
            ((H, ActionKind::MotorPool), term),
        ]
        .into(),
        motor_pool_mp: Some(3),
        movement: [(U, 4), (record.legacy_id, 6)].into(),
        mobile_armor: [U].into(),
        elastic_terrain: [A].into(),
        enemy_zoc: [(F, [A].into())].into(),
        rivers: [edge].into(),
        arrivals: [(record.legacy_id, unit)].into(),
        upgrades: [(
            H,
            [UpgradeOffer {
                cp_costs: [(3, 5)].into(),
                paid: Some((ActionKind::MotorPool, vec![3, 4])),
                free: Some(ActionKind::MotorPool),
                prestige: Some(7),
            }]
            .into(),
        )]
        .into(),
        ..Default::default()
    };
    edit(&mut data);
    session.with_order_inputs(data).unwrap()
}
fn submit(s: &mut SimulationSession, a: GameAction) -> SimulationResult<Transition> {
    let intent = ActionIntent::new(s.revision(), a);
    s.player_seat(F).submit(intent)
}
fn success(mut s: SimulationSession, a: GameAction, check: impl FnOnce(&GameState)) {
    let before = s.state_for_tests().clone();
    let kind = a.kind();
    let t = submit(&mut s, a).unwrap();
    if matches!(
        kind,
        ActionKind::SupplyDump
            | ActionKind::Entrench
            | ActionKind::NoRetreat
            | ActionKind::Rearguard
            | ActionKind::ElasticDefense
            | ActionKind::BridgeRepair
            | ActionKind::MotorPool
    ) {
        assert!(
            !t.delta()
                .patches
                .iter()
                .any(|p| matches!(p, crate::transition::StatePatch::BattleResources(_)))
        );
    }
    let mut after = s.state_for_tests().clone();
    check(&after);
    crate::transition::undo_delta(&mut after, t.delta()).unwrap();
    assert_eq!(after, before);
}
fn reject(mut s: SimulationSession, a: GameAction) {
    let before = s.state_for_tests().clone();
    assert!(matches!(
        submit(&mut s, a),
        Err(SimulationError::Rejected(_))
    ));
    assert_eq!(s.state_for_tests(), &before);
}
#[test]
fn hq_orders_spend_once_and_preserve_distinct_flags() {
    let (hq_id, unit_id) = (H, U);
    for a in [
        GameAction::MotorPool { hq_id, unit_id },
        GameAction::SupplyDump { hq_id, unit_id },
        GameAction::Entrench { hq_id, unit_id },
        GameAction::NoRetreat { hq_id, unit_id },
        GameAction::Rearguard { hq_id, unit_id },
        GameAction::ElasticDefense { hq_id, unit_id },
    ] {
        let kind = a.kind();
        reject(
            battle(&a, false, 3, |d| {
                d.terms.get_mut(&(H, kind)).unwrap().cost = 4
            }),
            a.clone(),
        );
        success(battle(&a, false, 3, |_| {}), a, |s| {
            assert_eq!(s.hqs[&H].command_points, 1);
            let u = &s.units[&U];
            let flags = &s.battle_resources.orders;
            match kind {
                ActionKind::MotorPool => {
                    assert_eq!(u.motor_pool, Some(crate::state::MotorPoolState::Available))
                }
                ActionKind::Entrench => {
                    assert_eq!(u.entrenchment, 1);
                    assert!(flags.entrenched.contains(&U))
                }
                ActionKind::SupplyDump => assert!(flags.dumps.contains(&U)),
                _ => {
                    assert!(u.has_defense_flag);
                    assert_eq!(flags.defenses[&U], kind)
                }
            }
            assert_eq!(
                (u.action_points, u.move_points),
                if matches!(kind, ActionKind::MotorPool | ActionKind::Entrench) {
                    (3, 4)
                } else {
                    (0, 0)
                }
            );
        });
    }
}
#[test]
fn exceptional_unit_conditions() {
    let (hq_id, unit_id) = (H, U);
    let a = GameAction::MotorPool { hq_id, unit_id };
    reject(battle(&a, false, 2, |_| {}), a.clone());
    success(battle(&a, false, 1, |_| {}), a, |s| {
        assert_eq!(s.units[&U].move_points, 7);
        assert_eq!(
            s.units[&U].motor_pool,
            Some(crate::state::MotorPoolState::Used)
        )
    });
    let a = GameAction::Entrench { hq_id, unit_id };
    reject(battle(&a, false, 1, |_| {}), a.clone());
    success(battle(&a, true, 1, |_| {}), a, |s| {
        assert_eq!(s.units[&U].entrenchment, 1)
    });
    let a = GameAction::SupplyDump { hq_id, unit_id };
    for (deploying, expected) in [(false, (3, 4)), (true, (0, 0))] {
        success(
            battle(&a, deploying, 3, |d| {
                d.oversupply.insert(H);
            }),
            a.clone(),
            |s| {
                let unit = &s.units[&U];
                assert_eq!((unit.action_points, unit.move_points), expected);
                assert!(s.battle_resources.orders.dumps.contains(&U));
            },
        );
    }
    let a = GameAction::ElasticDefense { hq_id, unit_id };
    reject(battle(&a, false, 3, |d| d.elastic_terrain.clear()), a);
}
#[test]
fn bridges_require_control_and_stay_pending() {
    for a in [
        GameAction::BridgeCreate {
            hq_id: H,
            uvt: side(),
        },
        GameAction::BridgeRepair {
            hq_id: H,
            uvt: side(),
        },
    ] {
        reject(
            battle(&a, false, 3, |d| {
                d.enemy_zoc.get_mut(&F).unwrap().insert(B);
            }),
            a.clone(),
        );
        let repair = a.kind() == ActionKind::BridgeRepair;
        success(battle(&a, false, 3, |_| {}), a, |s| {
            let edge = HexEdge::new(A, B).unwrap();
            assert_eq!(s.hqs[&H].command_points, 1);
            if repair {
                assert!(s.battle_resources.orders.repairing.contains(&edge));
                assert!(s.infrastructure.destroyed_bridges.contains(&edge));
            } else {
                assert_eq!(s.infrastructure.pontoon_bridges[&edge], true)
            }
        });
    }
}
#[test]
fn upgrades_consume_one_choice_and_reverse_costs() {
    for (choice, prestige, cp, cost) in [
        ("cp_upgrade", 0, 4, 2),
        ("paid_specialization", 2, 3, 1),
        ("free_specialization", 5, 3, 1),
        ("prestige", 12, 3, 2),
    ] {
        let a = GameAction::HqUpgrade {
            hq_id: H,
            desc: UpgradeDescription(choice.into()),
        };
        reject(battle(&a, false, 3, |d| d.upgrades.clear()), a.clone());
        let session = battle(&a, false, 3, |d| {
            if choice == "prestige" {
                d.upgrades.get_mut(&H).unwrap()[0].free = None;
            }
        });
        success(session, a, |s| {
            let data = s.battle_resources.orders.inputs.as_ref().unwrap();
            assert!(data.upgrades[&H].is_empty());
            assert_eq!(data.terms[&(H, ActionKind::MotorPool)].cost, cost);
            assert_eq!(
                s.battle_resources.cards.as_ref().unwrap().prestige,
                prestige
            );
            assert_eq!((s.hqs[&H].command_points, s.hqs[&H].max_cp), (cp, cp));
        });
    }
}
#[test]
fn arrivals_use_resolved_record_and_owned_vacancy() {
    let id = UnitId(9);
    let a = GameAction::EnrouteUnit { unit_id: id, uv: B };
    reject(
        battle(&a, false, 3, |_| {}),
        GameAction::EnrouteUnit { unit_id: id, uv: A },
    );
    success(battle(&a, false, 1, |_| {}), a, |s| {
        let u = &s.units[&id];
        assert_eq!(
            (u.at, u.move_points, u.action_points, u.supply_level),
            (Some(B), 6, 3, 3)
        );
        assert!(!s.battle_resources.enroute_units.contains(&id));
        assert!(s.battle_resources.orders.new_campaign_units.contains(&id));
    });
}

#[test]
fn consecutive_upgrades_recompute_free_eligibility_and_preserve_the_queue_on_rejection() {
    let action = |name: &str| GameAction::HqUpgrade {
        hq_id: H,
        desc: UpgradeDescription(name.into()),
    };
    let free = action("free_specialization");
    let mut session = battle(&free, false, 3, |d| {
        let q = d.upgrades.get_mut(&H).unwrap();
        q.push_back(q[0].clone());
    });
    let start = session.state_for_tests().clone();
    assert_eq!(
        submit(&mut session, action("prestige")),
        Err(RuleRejection::InvalidUpgrade.into())
    );
    assert_eq!(session.state_for_tests(), &start);
    let first = submit(&mut session, free.clone()).unwrap();
    let middle = session.state_for_tests().clone();
    assert_eq!(
        submit(&mut session, free),
        Err(RuleRejection::InvalidUpgrade.into())
    );
    assert_eq!(session.state_for_tests(), &middle);
    let second = submit(&mut session, action("prestige")).unwrap();
    let mut after = session.state_for_tests().clone();
    assert_eq!(after.battle_resources.cards.as_ref().unwrap().prestige, 12);
    crate::transition::undo_delta(&mut after, second.delta()).unwrap();
    assert_eq!(after, middle);
    crate::transition::undo_delta(&mut after, first.delta()).unwrap();
    assert_eq!(after, start);
}
#[test]
fn missing_inputs_and_repeated_arrivals_do_not_commit() {
    let motor = GameAction::MotorPool {
        hq_id: H,
        unit_id: U,
    };
    let mut session = battle(&motor, false, 1, |d| d.motor_pool_mp = None);
    let before = session.state_for_tests().clone();
    assert_eq!(
        submit(&mut session, motor),
        Err(SimulationError::MissingActionInputs(ActionKind::MotorPool))
    );
    assert_eq!(session.state_for_tests(), &before);
    let arrival = GameAction::EnrouteUnit {
        unit_id: UnitId(9),
        uv: B,
    };
    submit(&mut session, arrival.clone()).unwrap();
    reject(session, arrival);
}

#[test]
fn hq_move_keeps_pre_suppression_level_for_recovery_and_undo() {
    let action = GameAction::HqMove { hq_id: H, uv: B };
    let session = battle(&action, false, 3, |input| {
        input.mobility.insert(
            H,
            HqMobility {
                destinations: [B].into(),
                suppressed_levels: [(ActionKind::MotorPool, 0)].into(),
                ..Default::default()
            },
        );
    })
    .with_initial_stragglers([])
    .unwrap();
    success(session, action, |state| {
        let orders = &state.battle_resources.orders;
        let inputs = orders.inputs.as_ref().unwrap();
        assert_eq!(inputs.terms[&(H, ActionKind::MotorPool)].level, 0);
        assert_eq!(orders.recovery_levels[&H][&ActionKind::MotorPool], 1);
        assert!(inputs.mobility[&H].moved);
    });
}

#[test]
fn paid_motor_pool_reports_spending_before_unit_change() {
    let action = GameAction::MotorPool {
        hq_id: H,
        unit_id: U,
    };
    let mut session = battle(&action, false, 1, |_| {});
    let before = session.state_for_tests().clone();
    let t = submit(&mut session, action).unwrap();
    assert_eq!(
        t.events(),
        &[
            DomainEvent::HqChanged { hq: H },
            DomainEvent::UnitMotorPoolChanged { unit: U },
        ]
    );
    let mut after = session.state_for_tests().clone();
    assert_eq!(after.hqs[&H].command_points, 1);
    assert_eq!(after.battle_resources, before.battle_resources);
    crate::transition::undo_delta(&mut after, t.delta()).unwrap();
    assert_eq!(after, before);
}

#[test]
fn free_supply_dump_records_the_order_without_a_spending_event() {
    let action = GameAction::SupplyDump {
        hq_id: H,
        unit_id: U,
    };
    let mut session = battle(&action, false, 3, |data| {
        data.terms
            .get_mut(&(H, ActionKind::SupplyDump))
            .unwrap()
            .cost = 0;
    });
    let before = session.state_for_tests().clone();
    let t = submit(&mut session, action).unwrap();
    assert!(t.events().is_empty());
    let mut after = session.state_for_tests().clone();
    assert_eq!(after.hqs[&H], before.hqs[&H]);
    assert!(after.battle_resources.orders.dumps.contains(&U));
    crate::transition::undo_delta(&mut after, t.delta()).unwrap();
    assert_eq!(after, before);
}

#[test]
fn free_motor_pool_emits_only_the_unit_event_and_undoes() {
    let action = GameAction::MotorPool {
        hq_id: H,
        unit_id: U,
    };
    let mut session = battle(&action, false, 3, |data| {
        data.terms
            .get_mut(&(H, ActionKind::MotorPool))
            .unwrap()
            .cost = 0;
    });
    let before = session.state_for_tests().clone();
    let t = submit(&mut session, action).unwrap();
    assert_eq!(t.events(), &[DomainEvent::UnitMotorPoolChanged { unit: U }]);
    let mut after = session.state_for_tests().clone();
    assert_eq!(after.hqs[&H].command_points, 3);
    crate::transition::undo_delta(&mut after, t.delta()).unwrap();
    assert_eq!(after, before);
}

#[test]
fn branch_and_command_points_precede_defense_terrain_checks() {
    let action = GameAction::ElasticDefense {
        hq_id: H,
        unit_id: U,
    };
    for (level, cost, rejection) in [
        (0, 4, RuleRejection::HqActionUnavailable),
        (1, 4, RuleRejection::InsufficientResources),
        (1, 2, RuleRejection::UnitIneligible),
    ] {
        let mut session = battle(&action, false, 3, |data| {
            let terms = data
                .terms
                .get_mut(&(H, ActionKind::ElasticDefense))
                .unwrap();
            terms.level = level;
            terms.cost = cost;
            data.elastic_terrain.clear();
        });
        let before = session.state_for_tests().clone();
        assert_eq!(submit(&mut session, action.clone()), Err(rejection.into()));
        assert_eq!(session.state_for_tests(), &before);
    }
}

#[test]
fn deployment_hq_move_preserves_branch_levels() {
    let action = GameAction::HqMove { hq_id: H, uv: B };
    let session = battle(&action, true, 3, |input| {
        input.mobility.insert(
            H,
            HqMobility {
                destinations: [B].into(),
                suppressed_levels: [(ActionKind::MotorPool, 0)].into(),
                ..Default::default()
            },
        );
    })
    .with_initial_stragglers([])
    .unwrap();
    success(session, action, |state| {
        let orders = &state.battle_resources.orders;
        let inputs = orders.inputs.as_ref().unwrap();
        assert_eq!(inputs.terms[&(H, ActionKind::MotorPool)].level, 1);
        assert!(!orders.recovery_levels.contains_key(&H));
        assert!(inputs.mobility[&H].moved);
        assert_eq!(state.hqs[&H].at, Some(B));
        assert_eq!(state.hqs[&H].command_points, 0);
    });
}
