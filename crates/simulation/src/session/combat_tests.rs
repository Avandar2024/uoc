mod movement;
use crate::*;
use uoc_domain::*;
const F: FactionId = FactionId(1);
const E: FactionId = FactionId(2);
const A: UnitId = UnitId(1);
const D: UnitId = UnitId(2);
const H: HqId = HqId(1);
const FROM: HexId = HexId(1);
const TARGET: HexId = HexId(3);
const BACK: HexId = HexId(4);
fn battle(kind: ActionKind) -> SimulationSession {
    let mut sc = uoc_scenario::fixtures::synthetic_duel();
    let mut cells = sc.map.cells().clone();
    for c in cells.values_mut() {
        c.land_sea = Some(uoc_spatial::LandSea::Land);
    }
    sc.map = uoc_spatial::HexMap::from_parts(cells, sc.map.edges().clone()).unwrap();
    sc.initial_ownership.insert(BACK, Some(E));
    sc.initial_fow.get_mut(&F).unwrap().remove(&TARGET);
    sc.initial_units[0].hq = Some(H);
    sc.initial_hqs.push(uoc_scenario::InitialHq {
        id: H,
        faction: F,
        at: Some(FROM),
        supply: 3,
        max_cp: 3,
        cp: 3,
        motor_pool_branch: None,
        motor_pool_flag: false,
    });
    sc.initial_map_objects = Some(Default::default());
    sc.initial_supply_hubs = Some(vec![uoc_scenario::InitialSupplyHub {
        id: SupplyHubId(1),
        faction: E,
        at: TARGET,
        trucks: 2,
        value: 100,
    }]);
    let map = CombatMap {
        topology: sc.map.to_topology().unwrap(),
        cover: sc.playable_hexes.iter().map(|h| (*h, 0)).collect(),
        coast: [FROM, TARGET].into(),
        roads: [HexEdge::new(TARGET, BACK).unwrap()].into(),
        blocked: Default::default(),
    };
    let mut inputs = OrderInputs {
        combat: Some(map),
        terms: [(
            (H, kind),
            HqActionTerms {
                level: 1,
                required_level: 1,
                cost: 2,
            },
        )]
        .into(),
        ..Default::default()
    };
    if kind == ActionKind::AssaultCrossing {
        inputs.rivers.insert(HexEdge::new(FROM, TARGET).unwrap());
    }
    let assets = [
        "air_attack",
        "saturation_strike",
        "flying_artillery",
        "naval_bombardment",
        "naval_assault",
    ]
    .map(|tag| TheaterAssetState {
        type_tag: tag.into(),
        uses_total: Some(2),
        uses_turn: 2,
        to_use: 2,
        to_use_not_used: None,
    });
    let cond = InitialSupplyCondition {
        level: 3,
        xp: 100,
        ap: 3,
        mp: 4,
    };
    let mut s = SimulationSession::from_scenario(&sc)
        .unwrap()
        .with_initial_stragglers([])
        .unwrap()
        .with_supply_conditions(Default::default(), [(A, cond), (D, cond)].into())
        .unwrap()
        .with_theater_stocks([(F, assets.into())].into())
        .unwrap()
        .with_emergency_hq_inputs(
            H,
            EmergencyHqInputs {
                area: [FROM].into(),
                action: None,
            },
        )
        .unwrap()
        .with_order_inputs(inputs)
        .unwrap();
    for (id, n) in [(A, 8), (D, 2)] {
        s = s
            .with_unit_losses(
                id,
                n,
                vec![],
                RecoveryQueue {
                    inactive: vec![],
                    tow_blocked: Default::default(),
                },
            )
            .unwrap();
    }
    s.with_combat_seed(
        0,
        [ObjectiveState {
            id: ObjectiveId(1),
            at: Some(TARGET),
            controlling_faction: Some(E),
            player_faction: Some(E),
            primary: true,
        }],
    )
    .unwrap()
}
#[test]
fn ten_actions_reject_hidden_targets_preview_commit_and_undo() {
    use GameAction::*;
    let (att_id, dfe_id, hq_id) = (A, D, H);
    for a in [
        Combat { att_id, dfe_id },
        AssaultCrossing {
            hq_id,
            att_id,
            dfe_id,
        },
        Pindown {
            hq_id,
            att_id,
            dfe_id,
        },
        SetPieceAttack {
            hq_id,
            att_id,
            dfe_id,
        },
        SuppressiveFire {
            hq_id,
            att_id,
            dfe_id,
        },
        NavalAssault { att_id, dfe_id },
        AirAttack { dfe_id },
        SaturationStrike { dfe_id },
        FlyingArtillery { dfe_id },
        NavalBombardment { dfe_id },
    ] {
        let mut s = battle(a.kind());
        let intent = || ActionIntent::new(0, a.clone());
        s.state
            .visibility
            .hidden_hexes
            .get_mut(&F)
            .unwrap()
            .insert(TARGET);
        let hidden = s.state.clone();
        assert!(matches!(
            s.player_seat(F).submit(intent()),
            Err(SimulationError::Rejected(RuleRejection::UnitIneligible))
        ));
        assert_eq!(s.state, hidden);
        s.state
            .visibility
            .hidden_hexes
            .get_mut(&F)
            .unwrap()
            .remove(&TARGET);
        let before = s.state.clone();
        let preview = s.preview_combat(intent()).unwrap();
        assert_eq!(s.state, before);
        let t = s.player_seat(F).submit(intent()).unwrap();
        assert_eq!(s.observe(F).unwrap(), preview);
        assert_eq!(
            s.state.rng.state_bytes,
            0x78dde6e5fd29f054_u64.to_le_bytes()
        );
        assert!(s.state.units[&D].active_steps < 2);
        let hq = matches!(
            a,
            Pindown { .. }
                | AssaultCrossing { .. }
                | SetPieceAttack { .. }
                | SuppressiveFire { .. }
        );
        assert_eq!(s.state.hqs[&H].command_points, if hq { 1 } else { 3 });
        let support = matches!(
            a,
            AirAttack { .. }
                | FlyingArtillery { .. }
                | SaturationStrike { .. }
                | NavalBombardment { .. }
        );
        assert_eq!(s.state.units[&A].action_points, if support { 3 } else { 0 });
        let spent = s.state.battle_resources.theater_assets[&F]
            .iter()
            .filter(|x| x.to_use == 1 && x.uses_total == Some(1))
            .count();
        assert_eq!(
            spent,
            usize::from(support || matches!(a, NavalAssault { .. }))
        );
        if matches!(a, Combat { .. }) {
            assert_eq!(s.state.ownership.hex_owner[&TARGET], Some(F));
            assert_eq!(
                s.state.objectives[&ObjectiveId(1)].controlling_faction,
                Some(F)
            );
            assert_eq!(s.state.supply_hubs[&SupplyHubId(1)].faction, F);
        }
        crate::transition::undo_delta(&mut s.state, t.delta()).unwrap();
        assert_eq!(s.state, before);
        assert_eq!(s.player_seat(F).submit(intent()).unwrap(), t);
    }
}

#[test]
fn late_combat_failure_discards_staged_draws_and_payment() {
    for action in [
        GameAction::SetPieceAttack {
            hq_id: H,
            att_id: A,
            dfe_id: D,
        },
        GameAction::AirAttack { dfe_id: D },
    ] {
        let mut s = battle(action.kind());
        // The queue exists at targeting time, but fails consistency checks on hit.
        s.state
            .units
            .get_mut(&D)
            .unwrap()
            .recovery_queue
            .as_mut()
            .unwrap()
            .inactive
            .push(RecoveryLoss::Step);
        let before = s.state.clone();
        assert_eq!(
            s.player_seat(F).submit(ActionIntent::new(0, action)),
            Err(SimulationError::InvalidPatch("invalid combat queue"))
        );
        assert_eq!(s.state, before);
    }
}

#[test]
fn wrong_hq_attachment_precedes_combat_debit() {
    let mut s = battle(ActionKind::SetPieceAttack);
    s.state.units.get_mut(&A).unwrap().hq = None;
    s.state.hqs.get_mut(&H).unwrap().command_points = 0;
    let before = s.state.clone();
    let action = GameAction::SetPieceAttack {
        hq_id: H,
        att_id: A,
        dfe_id: D,
    };
    assert_eq!(
        s.player_seat(F).submit(ActionIntent::new(0, action)),
        Err(RuleRejection::UnitIneligible.into())
    );
    assert_eq!(s.state, before);
}

fn attack(s: &mut SimulationSession) -> SimulationResult<Transition> {
    s.player_seat(F).submit(ActionIntent::new(
        0,
        GameAction::Combat {
            att_id: A,
            dfe_id: D,
        },
    ))
}

#[test]
fn withdrawal_orders_determine_advance_and_straggler_location() {
    for stance in [
        None,
        Some(ActionKind::Rearguard),
        Some(ActionKind::NoRetreat),
    ] {
        let mut s = battle(ActionKind::Combat);
        // Third draw 0x987bbcbf converts the first ordinary loss into a straggler.
        s.state.rng.state_bytes = 2u64.to_le_bytes().to_vec();
        if let Some(order) = stance {
            s.state.battle_resources.orders.defenses.insert(D, order);
            s.state.units.get_mut(&D).unwrap().has_defense_flag = true;
        }
        let before = s.state.clone();
        let t = attack(&mut s).unwrap();
        let pos = if stance == Some(ActionKind::NoRetreat) {
            TARGET
        } else {
            BACK
        };
        assert_eq!(s.state.units[&D].at, Some(pos));
        assert_eq!(s.state.units[&D].retreated, i32::from(pos == BACK));
        assert_eq!(s.state.stragglers[&pos].steps, 1);
        assert_eq!(s.state.stragglers[&pos].faction, E);
        assert_eq!(
            s.state.units[&A].at,
            Some(if stance.is_none() { TARGET } else { FROM })
        );
        assert_eq!(
            s.state.supply_hubs[&SupplyHubId(1)].faction,
            if stance.is_none() { F } else { E }
        );
        crate::transition::undo_delta(&mut s.state, t.delta()).unwrap();
        assert_eq!(s.state, before);
    }
}

#[test]
fn river_requires_live_crossing_or_authorized_assault() {
    let edge = HexEdge::new(FROM, TARGET).unwrap();
    let mut s = battle(ActionKind::AssaultCrossing);
    s.state
        .map_object_baseline
        .as_mut()
        .unwrap()
        .permanent_bridges
        .insert(edge);
    s.state.infrastructure.destroyed_bridges.insert(edge);
    s.state.infrastructure.pontoon_bridges.insert(edge, true);
    s.state.hqs.get_mut(&H).unwrap().command_points = 1;
    let before = s.state.clone();
    assert_eq!(
        attack(&mut s),
        Err(SimulationError::Rejected(RuleRejection::IllegalRoute))
    );
    let assault = GameAction::AssaultCrossing {
        hq_id: H,
        att_id: A,
        dfe_id: D,
    };
    assert_eq!(
        s.player_seat(F).submit(ActionIntent::new(0, assault)),
        Err(SimulationError::Rejected(
            RuleRejection::InsufficientResources
        ))
    );
    assert_eq!(s.state, before);
    s.state.infrastructure.pontoon_bridges.insert(edge, false);
    let t = attack(&mut s).unwrap();
    crate::transition::undo_delta(&mut s.state, t.delta()).unwrap();
    s.state.infrastructure.pontoon_bridges.clear();
    s.state.infrastructure.destroyed_bridges.clear();
    attack(&mut s).unwrap();
}

#[test]
fn missing_queue_or_empty_stock_never_advances_draws() {
    let mut s = battle(ActionKind::AirAttack);
    s.state.battle_resources.theater_assets.get_mut(&F).unwrap()[0].to_use = 0;
    let before = s.state.clone();
    let intent = ActionIntent::new(0, GameAction::AirAttack { dfe_id: D });
    assert_eq!(
        s.player_seat(F).submit(intent),
        Err(SimulationError::Rejected(
            RuleRejection::InsufficientResources
        ))
    );
    assert_eq!(s.state, before);
    s.state.units.get_mut(&A).unwrap().recovery_queue = None;
    let before = s.state.clone();
    assert_eq!(
        attack(&mut s),
        Err(SimulationError::MissingActionInputs(ActionKind::Combat))
    );
    assert_eq!(s.state, before);
}

#[test]
fn advance_updates_both_masks_and_retires_obsolete_intel() {
    let mut s = battle(ActionKind::Combat);
    s.state.visibility.intel_markers.insert(F, [BACK].into());
    let before = s.state.clone();
    let t = attack(&mut s).unwrap();
    assert!(!s.state.visibility.hidden_hexes[&F].contains(&BACK));
    assert!(s.state.visibility.intel_markers[&F].is_empty());
    assert!(s.state.visibility.hidden_hexes[&E].contains(&TARGET));
    assert!(s.state.visibility.hidden_hexes[&E].contains(&BACK));
    for faction in [E, F] {
        assert!(
            t.events()
                .contains(&DomainEvent::VisibilityChanged { faction })
        );
    }
    crate::transition::undo_delta(&mut s.state, t.delta()).unwrap();
    assert_eq!(s.state, before);
}

#[test]
fn absent_enemy_mask_stays_absent() {
    let mut s = battle(ActionKind::Combat);
    s.state.visibility.hidden_hexes.remove(&E);
    attack(&mut s).unwrap();
    assert!(!s.state.visibility.hidden_hexes.contains_key(&E));
}

#[test]
fn lightweight_session_cannot_claim_raster_configuration() {
    let s = SimulationSession::from_scenario(&uoc_scenario::fixtures::synthetic_duel()).unwrap();
    assert!(matches!(
        s.with_routed_combat(Default::default(), 0, []),
        Err(SimulationError::UnsupportedAction(_))
    ));
}

fn marching_session() -> SimulationSession {
    let mut s = battle(ActionKind::Combat);
    let orders = s.state.battle_resources.orders.inputs.as_mut().unwrap();
    std::sync::Arc::make_mut(orders).movement = [(A, 4), (D, 3)].into();
    s
}

#[test]
fn multi_step_capture_ends_in_enemy_control_and_undo_restores_both_hexes() {
    let mut s = marching_session();
    s.state
        .visibility
        .hidden_hexes
        .get_mut(&F)
        .unwrap()
        .remove(&BACK);
    let before = s.state.clone();
    let route = s.movement_route(F, A, BACK).unwrap().unwrap();
    assert_eq!(route, [FROM, HexId(2), BACK]);
    let action = GameAction::Move { unit_id: A, route };
    let transition = s
        .player_seat(F)
        .submit(ActionIntent::new(0, action))
        .unwrap();
    assert_eq!(s.state.units[&A].move_points, 0);
    for hex in [HexId(2), BACK] {
        assert_eq!(s.state.ownership.hex_owner[&hex], Some(F));
    }
    crate::transition::undo_delta(&mut s.state, transition.delta()).unwrap();
    assert_eq!(s.state, before);
}

#[test]
fn road_and_cover_costs_agree_across_options_search_and_submission() {
    let goal = HexId(2);
    for (road, budget, expected_remaining) in
        [(false, 3, None), (false, 4, Some(0)), (true, 3, Some(2))]
    {
        let mut s = marching_session();
        s.state.units.get_mut(&A).unwrap().move_points = budget;
        let orders = s.state.battle_resources.orders.inputs.as_mut().unwrap();
        let map = std::sync::Arc::make_mut(orders).combat.as_mut().unwrap();
        map.cover.insert(goal, 3);
        if road {
            map.roads.insert(HexEdge::new(FROM, goal).unwrap());
        }
        let before = s.state.clone();
        let view = s.tactical_observation(F).unwrap();
        let route = vec![FROM, goal];
        assert_eq!(
            view.tactics().unwrap().moves.contains(&(A, goal)),
            expected_remaining.is_some()
        );
        assert_eq!(
            s.movement_route(F, A, goal).unwrap(),
            expected_remaining.map(|_| route.clone())
        );
        assert_eq!(s.state, before);
        let action = GameAction::Move { unit_id: A, route };
        let result = s.player_seat(F).submit(ActionIntent::new(0, action));
        if let Some(remaining) = expected_remaining {
            let transition = result.unwrap();
            assert_eq!(s.state.units[&A].move_points, remaining);
            crate::transition::undo_delta(&mut s.state, transition.delta()).unwrap();
        } else {
            assert!(matches!(
                result,
                Err(SimulationError::Rejected(RuleRejection::IllegalRoute))
            ));
        }
        assert_eq!(s.state, before);
    }
}

#[test]
fn route_and_commit_share_costs_and_undo_preserves_the_snapshot() {
    let mut s = marching_session();
    let goal = HexId(2);
    let before = s.state.clone();
    let route = s.movement_route(F, A, goal).unwrap().unwrap();
    assert_eq!(route, [FROM, goal]);
    assert_eq!(s.state, before);
    for invalid in [vec![goal], vec![FROM, TARGET], vec![FROM, goal, FROM]] {
        let action = GameAction::Move {
            unit_id: A,
            route: invalid,
        };
        assert!(matches!(
            s.player_seat(F).submit(ActionIntent::new(0, action)),
            Err(SimulationError::Rejected(RuleRejection::IllegalRoute))
        ));
        assert_eq!(s.state, before);
    }
    let action = GameAction::Move { unit_id: A, route };
    let t = s
        .player_seat(F)
        .submit(ActionIntent::new(0, action))
        .unwrap();
    assert_eq!(s.state.units[&A].at, Some(goal));
    assert_eq!(s.state.units[&A].move_points, 3);
    assert_eq!(s.state.units[&A].action_points, 1);
    assert_eq!(s.state.ownership.hex_owner[&goal], Some(F));
    assert_eq!(s.state.rng, before.rng);
    crate::transition::undo_delta(&mut s.state, t.delta()).unwrap();
    assert_eq!(s.state, before);
}

#[test]
fn late_start_turn_failure_preserves_construction_units_and_phase() {
    use uoc_logistics::trucks::TruckQueue;
    let mut s = marching_session();
    let end = ActionIntent::new(s.revision(), GameAction::EndTurn);
    s.player_seat(F).submit(end).unwrap();
    let edge = HexEdge::new(FROM, TARGET).unwrap();
    s.state.infrastructure.pontoon_bridges.insert(edge, true);
    s.state.units.get_mut(&D).unwrap().move_points = 0;
    s.state
        .battle_resources
        .truck_queues
        .insert(E, TruckQueue::from_slots(vec![u32::MAX, 1]));
    let before = s.state.clone();
    let start = ActionIntent::new(s.revision(), GameAction::StartTurn { complete: false });
    assert_eq!(
        s.player_seat(E).submit(start),
        Err(SimulationError::Logistics(
            uoc_logistics::LogisticsError::TruckQueueOverflow
        ))
    );
    assert_eq!(s.state, before);
}

#[test]
fn start_turn_finishes_bridges_and_advances_only_incoming_trucks() {
    use uoc_logistics::trucks::TruckQueue;
    let mut s = marching_session();
    let end = ActionIntent::new(s.revision(), GameAction::EndTurn);
    s.player_seat(F).submit(end).unwrap();
    let edge = HexEdge::new(FROM, TARGET).unwrap();
    s.state.infrastructure.pontoon_bridges.insert(edge, true);
    for side in [F, E] {
        s.state
            .battle_resources
            .truck_queues
            .insert(side, TruckQueue::from_slots(vec![2, 1, 4]));
    }
    let before = s.state.clone();
    let start = ActionIntent::new(s.revision(), GameAction::StartTurn { complete: false });
    let t = s.player_seat(E).submit(start).unwrap();
    assert!(!s.state.infrastructure.pontoon_bridges[&edge]);
    assert_eq!(s.state.battle_resources.truck_queues[&E].slots(), &[3, 4]);
    assert_eq!(
        s.state.battle_resources.truck_queues[&F].slots(),
        &[2, 1, 4]
    );
    crate::transition::undo_delta(&mut s.state, t.delta()).unwrap();
    assert_eq!(s.state, before);
}

#[test]
fn turn_start_requires_incoming_seat_and_round_trips_both_sides() {
    let mut s = marching_session();
    let u = s.state.units.get_mut(&D).unwrap();
    u.action_points = 0;
    u.move_points = 0;
    u.suppressed_steps = 1;
    u.recovery_queue
        .as_mut()
        .unwrap()
        .inactive
        .push(RecoveryLoss::Step);
    let initial = s.state.clone();
    let mut log = Vec::new();
    for (outgoing, incoming) in [(F, E), (E, F)] {
        let end = ActionIntent::new(s.revision(), GameAction::EndTurn);
        log.push(s.player_seat(outgoing).submit(end).unwrap());
        let pending = s.state.clone();
        assert_eq!(pending.turn.phase_kind, PhaseKind::AwaitingTurnStart);
        let start = GameAction::StartTurn { complete: false };
        let revision = s.revision();
        assert_eq!(
            s.player_seat(outgoing)
                .submit(ActionIntent::new(revision, start.clone())),
            Err(SimulationError::PermissionDenied)
        );
        assert_eq!(s.state, pending);
        let intent = ActionIntent::new(revision, start);
        log.push(s.player_seat(incoming).submit(intent).unwrap());
        assert_eq!(s.state.turn.phase_kind, PhaseKind::Playing);
        assert_eq!(s.state.turn.active_faction, incoming);
        assert_eq!(s.state.action_history.len(), 1);
        assert_eq!(s.state.turn.action_ordinal, pending.turn.action_ordinal + 1);
    }
    assert_eq!(s.state.turn.turn, 2);
    assert_eq!(s.state.units[&D].action_points, 3);
    assert_eq!(s.state.units[&D].move_points, 3);
    assert_eq!(s.state.units[&D].suppressed_steps, 0);
    for t in log.iter().rev() {
        crate::transition::undo_delta(&mut s.state, t.delta()).unwrap();
    }
    assert_eq!(s.state, initial);
}

#[test]
fn final_phase_settles_goal_and_reward_in_one_reversible_transition() {
    use uoc_scenario::scenario_rasters::battle::{GoalCondition, ObjectiveRule, Reward};

    let mut s = marching_session();
    s.state.num_turns = 1;
    let id = ObjectiveId(1);
    let objective = s.state.objectives.get_mut(&id).unwrap();
    objective.at = Some(FROM);
    objective.player_faction = Some(F);
    objective.controlling_faction = Some(F);
    s.state.battle_resources.goals.insert(
        id,
        BattleGoal {
            primary: true,
            rule: ObjectiveRule {
                deadline: 1,
                condition: GoalCondition::ThroughEnd,
                reward: Some(Reward::HqUpgrade),
            },
            status: GoalStatus::Pending,
        },
    );

    let end = ActionIntent::new(s.revision(), GameAction::EndTurn);
    s.player_seat(F).submit(end).unwrap();
    assert_eq!(
        s.state.battle_resources.goals[&id].status,
        GoalStatus::Holding { since: 1 }
    );
    assert!(!s.state.battle_resources.command_bonus.contains_key(&F));
    let start = ActionIntent::new(s.revision(), GameAction::StartTurn { complete: false });
    s.player_seat(E).submit(start).unwrap();

    let goal = s.state.battle_resources.goals.get_mut(&id).unwrap();
    goal.rule.reward = Some(Reward::Card {
        card_type: "unsupported_fixture_card".into(),
        unit_id: None,
    });
    let end = ActionIntent::new(s.revision(), GameAction::EndTurn);
    let before_rejection = s.state.clone();
    assert!(matches!(
        s.player_seat(E).submit(end.clone()),
        Err(SimulationError::UnsupportedAction(_))
    ));
    assert_eq!(s.state, before_rejection);

    let goal = s.state.battle_resources.goals.get_mut(&id).unwrap();
    goal.rule.reward = Some(Reward::HqUpgrade);
    let before_settlement = s.state.clone();
    let transition = s.player_seat(E).submit(end.clone()).unwrap();
    assert_eq!(s.state.turn.phase_kind, PhaseKind::Completed);
    assert_eq!(
        s.state.battle_resources.goals[&id].status,
        GoalStatus::Achieved
    );
    assert_eq!(s.state.battle_resources.command_bonus[&F], 1);
    assert_eq!(
        s.state.battle_resources.outcome,
        Some(BattleOutcome::Victory)
    );

    crate::transition::undo_delta(&mut s.state, transition.delta()).unwrap();
    assert_eq!(s.state, before_settlement);
    assert_eq!(s.player_seat(E).submit(end).unwrap(), transition);
}

#[test]
fn visible_attack_candidates_do_not_disclose_defender_suppression() {
    let mut s = marching_session();
    let active_view = s.tactical_observation(F).unwrap();
    let candidates = &active_view.tactics().unwrap().attacks;
    assert!(candidates.contains(&(A, D)));
    let before = s.state.clone();
    let transition = attack(&mut s).unwrap();
    crate::transition::undo_delta(&mut s.state, transition.delta()).unwrap();
    assert_eq!(s.state, before);

    let defender = s.state.units.get_mut(&D).unwrap();
    defender.suppressed_steps = defender.active_steps;
    defender.active_steps = 0;
    defender.action_points = 0;
    defender.move_points = 0;
    defender.recovery_queue.as_mut().unwrap().inactive =
        vec![RecoveryLoss::Step; defender.suppressed_steps as usize];

    let before = s.state.clone();
    let suppressed_view = s.tactical_observation(F).unwrap();
    assert_eq!(
        suppressed_view.enemy_contacts(),
        active_view.enemy_contacts()
    );
    assert_eq!(&suppressed_view.tactics().unwrap().attacks, candidates);
    assert_eq!(attack(&mut s), Err(RuleRejection::UnitIneligible.into()));
    assert_eq!(s.state, before);
}

#[test]
fn zero_movement_points_still_allow_an_adjacent_attack() {
    let mut s = marching_session();
    s.state.units.get_mut(&A).unwrap().move_points = 0;
    let before = s.state.clone();
    let view = s.tactical_observation(F).unwrap();
    let options = view.tactics().unwrap();
    assert!(options.moves.iter().all(|(unit, _)| *unit != A));
    assert!(options.attacks.contains(&(A, D)));
    let transition = attack(&mut s).unwrap();
    crate::transition::undo_delta(&mut s.state, transition.delta()).unwrap();
    assert_eq!(s.state, before);
}

#[test]
fn tactical_observation_is_unchanged_by_hidden_enemy_state() {
    let mut s = marching_session();
    s.state
        .visibility
        .hidden_hexes
        .get_mut(&F)
        .unwrap()
        .extend([TARGET, BACK]);
    assert_eq!(
        s.tactical_observation(E),
        Err(SimulationError::PermissionDenied)
    );

    let before = s.tactical_observation(F).unwrap();
    assert!(before.enemy_contacts().is_empty());
    let options = before.tactics().unwrap();
    assert!(options.attacks.is_empty());
    assert!(options.moves.contains(&(A, HexId(2))));
    assert!(!options.coordinates.contains_key(&TARGET));
    assert!(!options.coordinates.contains_key(&BACK));

    let hidden = s.state.units.get_mut(&D).unwrap();
    hidden.at = Some(BACK);
    hidden.active_steps = 1;
    assert_eq!(s.tactical_observation(F).unwrap(), before);

    s.state.units.get_mut(&D).unwrap().at = Some(TARGET);
    s.state
        .visibility
        .hidden_hexes
        .get_mut(&F)
        .unwrap()
        .remove(&TARGET);
    let revealed = s.tactical_observation(F).unwrap();
    assert!(revealed.tactics().unwrap().attacks.contains(&(A, D)));
}

#[test]
fn objective_rewards_are_atomic_reversible_and_paid_once() {
    use uoc_scenario::scenario_rasters::battle::{GoalCondition, ObjectiveRule, Reward};

    let mut s = marching_session();
    s.state.num_turns = 2;
    let location = ObjectiveId(1);
    let kill = ObjectiveId(2);
    let obj = s.state.objectives.get_mut(&location).unwrap();
    obj.at = Some(FROM);
    obj.player_faction = Some(F);
    obj.controlling_faction = Some(F);
    s.state.objectives.insert(
        kill,
        ObjectiveState {
            id: kill,
            at: None,
            player_faction: Some(F),
            controlling_faction: None,
            primary: false,
        },
    );
    s.state.battle_resources.kill_targets.insert(kill, D);
    for (id, condition, reward) in [
        (
            location,
            GoalCondition::Capture,
            Reward::Prestige { prestige: 30 },
        ),
        (
            kill,
            GoalCondition::UnitKill,
            Reward::Specialist {
                spec_type: "fixture".into(),
            },
        ),
    ] {
        s.state.battle_resources.goals.insert(
            id,
            BattleGoal {
                primary: id == location,
                rule: ObjectiveRule {
                    deadline: 2,
                    condition,
                    reward: Some(reward),
                },
                status: GoalStatus::Pending,
            },
        );
    }
    let end = ActionIntent::new(s.revision(), GameAction::EndTurn);
    let original = s.state.clone();
    let target = s.state.units.get_mut(&D).unwrap();
    target.active_steps = 0;
    target.action_points = 0;
    target.move_points = 0;
    target.suppressed_steps = 2;
    target.recovery_queue.as_mut().unwrap().inactive = vec![RecoveryLoss::Step; 2];
    let pending = s.player_seat(F).submit(end.clone()).unwrap();
    assert_eq!(
        s.state.battle_resources.goals[&kill].status,
        GoalStatus::Pending
    );
    assert!(s.state.battle_resources.specialist_reserves.is_empty());
    crate::transition::undo_delta(&mut s.state, pending.delta()).unwrap();

    s.state = original;
    let target = s.state.units.get_mut(&D).unwrap();
    target.active_steps = 0;
    target.action_points = 0;
    target.move_points = 0;
    target.at = None;
    s.state
        .battle_resources
        .objective_prestige
        .insert(F, i64::MAX);
    let before = s.state.clone();
    assert!(matches!(
        s.player_seat(F).submit(end.clone()),
        Err(SimulationError::InvalidPatch(_))
    ));
    assert_eq!(s.state, before);
    s.state.battle_resources.objective_prestige.clear();
    let initial = s.state.clone();
    let first = s.player_seat(F).submit(end).unwrap();
    assert_eq!(
        s.state.battle_resources.goals[&kill].status,
        GoalStatus::Achieved
    );
    let start = ActionIntent::new(s.revision(), GameAction::StartTurn { complete: false });
    let second = s.player_seat(E).submit(start).unwrap();
    assert_eq!(s.objective_prestige(F), None);
    let end = ActionIntent::new(s.revision(), GameAction::EndTurn);
    let third = s.player_seat(E).submit(end).unwrap();
    assert_eq!(s.objective_prestige(F), Some(30));
    assert_eq!(
        s.state.battle_resources.specialist_reserves[&F],
        ["fixture"]
    );
    for transition in [third, second, first] {
        crate::transition::undo_delta(&mut s.state, transition.delta()).unwrap();
    }
    assert_eq!(s.state, initial);
}

#[test]
fn a_preview_cannot_authorize_another_unit_or_an_equal_revision_snapshot() {
    let mut s = marching_session();
    let goal = HexId(2);
    let route = s.movement_route(F, A, goal).unwrap().unwrap();
    let action = |unit_id| {
        ActionIntent::new(
            0,
            GameAction::Move {
                unit_id,
                route: route.clone(),
            },
        )
    };
    let before = s.state.clone();
    assert_eq!(
        s.player_seat(F).submit(action(D)),
        Err(RuleRejection::UnitIneligible.into())
    );
    assert_eq!(s.state, before);

    s.state
        .visibility
        .hidden_hexes
        .get_mut(&F)
        .unwrap()
        .insert(goal);
    let hidden = s.state.clone();
    assert_eq!(s.movement_route(F, A, goal).unwrap(), None);
    assert_eq!(
        s.player_seat(F).submit(action(A)),
        Err(RuleRejection::IllegalRoute.into())
    );
    assert_eq!(s.state, hidden);
    s.state = before;
    let t = s.player_seat(F).submit(action(A)).unwrap();
    crate::transition::undo_delta(&mut s.state, t.delta()).unwrap();
    assert_eq!(s.movement_route(F, A, goal).unwrap(), Some(route));
}

#[test]
fn suppressed_steps_survive_but_do_not_authorize_movement() {
    let mut s = marching_session();
    let u = s.state.units.get_mut(&A).unwrap();
    u.suppressed_steps = u.active_steps;
    u.active_steps = 0;
    let before = s.state.clone();
    let action = GameAction::Move {
        unit_id: A,
        route: vec![FROM, HexId(2)],
    };
    assert_eq!(
        s.player_seat(F).submit(ActionIntent::new(0, action)),
        Err(RuleRejection::UnitIneligible.into())
    );
    assert_eq!(s.state, before);
}
