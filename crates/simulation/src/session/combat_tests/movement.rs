//! Headless movement fixtures on the four-cell diamond 1 → {2, 3} → 4.
use super::*;

const VIA: HexId = HexId(2);

fn orders(s: &mut SimulationSession) -> &mut OrderInputs {
    std::sync::Arc::make_mut(s.state.battle_resources.orders.inputs.as_mut().unwrap())
}

fn open_diamond() -> SimulationSession {
    let mut s = marching_session();
    s.state.units.remove(&D);
    s.state.visibility.hidden_hexes.get_mut(&F).unwrap().clear();
    s
}

fn intent(route: &[HexId]) -> ActionIntent {
    ActionIntent::new(
        0,
        GameAction::Move {
            unit_id: A,
            route: route.to_vec(),
        },
    )
}

fn reject(s: &mut SimulationSession, route: &[HexId]) {
    let before = s.state.clone();
    assert_eq!(
        s.player_seat(F).submit(intent(route)),
        Err(RuleRejection::IllegalRoute.into()),
        "route {route:?}"
    );
    assert_eq!(s.state, before);
}

#[test]
fn equal_cost_ties_and_cheaper_detours_preserve_the_submitted_path() {
    let mut s = open_diamond();
    let via_two = [FROM, VIA, BACK];
    let via_three = [FROM, TARGET, BACK];
    assert_eq!(s.movement_route(F, A, BACK).unwrap().unwrap(), via_two);
    orders(&mut s).combat.as_mut().unwrap().cover.insert(VIA, 2);
    assert_eq!(s.movement_route(F, A, BACK).unwrap().unwrap(), via_three);

    // Legal player routes need not be shortest. Charge and capture along the
    // actual route, even if the planner preferred the other arm.
    s.state.units.get_mut(&A).unwrap().entrenchment = 2;
    s.state.stragglers.insert(
        TARGET,
        StragglersState {
            at: TARGET,
            faction: E,
            steps: 1,
        },
    );
    let before = s.state.clone();
    for (route, remaining) in [(via_two, 0), (via_three, 2)] {
        let t = s.player_seat(F).submit(intent(&route)).unwrap();
        let unit = &s.state.units[&A];
        assert_eq!(
            (unit.at, unit.move_points, unit.action_points),
            (Some(BACK), remaining, 1)
        );
        assert_eq!((unit.entrenchment, unit.ap_start_turn), (0, false));
        assert_eq!(s.state.ownership.hex_owner[&route[1]], Some(F));
        assert_eq!(s.state.ownership.hex_owner[&BACK], Some(F));
        let owner = if route[1] == TARGET { F } else { E };
        assert_eq!(
            s.state.objectives[&ObjectiveId(1)].controlling_faction,
            Some(owner)
        );
        assert_eq!(s.state.supply_hubs[&SupplyHubId(1)].faction, owner);
        assert_eq!(s.state.stragglers.contains_key(&TARGET), owner == E);
        assert_eq!(
            s.state.ownership.hex_owner[&VIA],
            (route[1] == VIA).then_some(F)
        );
        assert_eq!(s.state.rng, before.rng);
        let record = s.state.action_history().last().unwrap();
        assert_eq!(record.ordinal(), before.turn.action_ordinal);
        assert_eq!(
            record.action(),
            &GameAction::Move {
                unit_id: A,
                route: route.to_vec()
            }
        );
        assert!(
            t.events()
                .contains(&DomainEvent::UnitMoved { unit: A, to: BACK })
        );
        crate::transition::undo_delta(&mut s.state, t.delta()).unwrap();
        assert_eq!(s.state, before);
    }
}

fn check_direct_step(s: &mut SimulationSession, allowed: bool) {
    let before = s.state.clone();
    let view = s.tactical_observation(F).unwrap();
    assert_eq!(view.tactics().unwrap().moves.contains(&(A, VIA)), allowed);
    let route = [FROM, VIA];
    assert_eq!(
        s.movement_route(F, A, VIA).unwrap(),
        allowed.then(|| route.to_vec())
    );
    assert_eq!(s.state, before);
    if allowed {
        let t = s.player_seat(F).submit(intent(&route)).unwrap();
        crate::transition::undo_delta(&mut s.state, t.delta()).unwrap();
        assert_eq!(s.state, before);
    } else {
        reject(s, &route);
    }
}

#[test]
fn river_requires_a_live_crossing_even_on_a_road() {
    let mut s = marching_session();
    let edge = HexEdge::new(FROM, VIA).unwrap();
    orders(&mut s).rivers.insert(edge);
    orders(&mut s).combat.as_mut().unwrap().roads.insert(edge);
    check_direct_step(&mut s, false);
    s.state
        .map_object_baseline
        .as_mut()
        .unwrap()
        .permanent_bridges
        .insert(edge);
    check_direct_step(&mut s, true);
    s.state.infrastructure.destroyed_bridges.insert(edge);
    check_direct_step(&mut s, false);
    s.state.infrastructure.pontoon_bridges.insert(edge, true);
    check_direct_step(&mut s, false);
    s.state.infrastructure.pontoon_bridges.insert(edge, false);
    check_direct_step(&mut s, true);
    orders(&mut s).combat.as_mut().unwrap().blocked.insert(edge);
    check_direct_step(&mut s, false);
}

#[test]
fn occupancy_and_control_use_the_current_visible_position() {
    let mut s = marching_session();
    s.state.units.get_mut(&D).unwrap().at = Some(VIA);
    check_direct_step(&mut s, false);
    s.state.units.get_mut(&D).unwrap().faction = F;
    check_direct_step(&mut s, false);
    s.state.units.remove(&D);
    let mut hq = s.state.hqs[&H].clone();
    hq.id = HqId(2);
    hq.at = Some(VIA);
    hq.faction = E;
    s.state.hqs.insert(hq.id, hq);
    check_direct_step(&mut s, false);
    s.state.hqs.get_mut(&HqId(2)).unwrap().faction = F;
    check_direct_step(&mut s, true);
}

#[test]
fn visible_control_stops_a_route_and_cannot_be_crossed_directly() {
    let mut s = marching_session();
    // Enemy at 3 controls 1 and 4. Add the 3 → 2 arc only, so that control
    // at 2 depends on the enemy's outgoing adjacency, not the reverse.
    let edge = |x, y| HexEdge::new(HexId(x), HexId(y)).unwrap();
    orders(&mut s).combat.as_mut().unwrap().topology =
        uoc_spatial::topology::CsrTopology::from_parts(
            vec![FROM, VIA, TARGET, BACK],
            vec![0, 2, 4, 7, 9],
            vec![
                (1, edge(1, 2)),
                (2, edge(1, 3)),
                (0, edge(1, 2)),
                (3, edge(2, 4)),
                (0, edge(1, 3)),
                (1, edge(2, 3)),
                (3, edge(3, 4)),
                (1, edge(2, 4)),
                (2, edge(3, 4)),
            ],
        )
        .unwrap();
    check_direct_step(&mut s, false);
    let map = orders(&mut s).combat.as_mut().unwrap();
    map.blocked.extend([edge(1, 3), edge(3, 4)]);
    s.state.visibility.hidden_hexes.get_mut(&F).unwrap().clear();
    assert_eq!(s.movement_route(F, A, BACK).unwrap(), None);
    reject(&mut s, &[FROM, VIA, BACK]);
    let before = s.state.clone();
    let t = s.player_seat(F).submit(intent(&[FROM, VIA])).unwrap();
    assert_eq!(s.state.units[&A].move_points, 0);
    crate::transition::undo_delta(&mut s.state, t.delta()).unwrap();
    assert_eq!(s.state, before);
    s.state
        .visibility
        .hidden_hexes
        .get_mut(&F)
        .unwrap()
        .insert(TARGET);
    assert_eq!(
        s.movement_route(F, A, BACK).unwrap().unwrap(),
        [FROM, VIA, BACK]
    );
}

#[test]
fn late_rejections_never_publish_intermediate_captures() {
    let mut s = open_diamond();
    assert_eq!(
        s.movement_route(E, A, BACK),
        Err(SimulationError::PermissionDenied)
    );
    assert_eq!(s.movement_route(F, A, FROM).unwrap(), None);
    for route in [
        vec![],
        vec![VIA, BACK],
        vec![FROM, BACK],
        vec![FROM, VIA, BACK, VIA],
    ] {
        reject(&mut s, &route);
    }
    s.state.units.get_mut(&A).unwrap().move_points = 1;
    reject(&mut s, &[FROM, TARGET, BACK]);
    s.state.units.get_mut(&A).unwrap().move_points = 4;
    s.state
        .visibility
        .hidden_hexes
        .get_mut(&F)
        .unwrap()
        .insert(TARGET);
    reject(&mut s, &[FROM, TARGET, BACK]);
    s.state.ownership.hex_owner.remove(&BACK);
    let before = s.state.clone();
    assert_eq!(
        s.player_seat(F).submit(intent(&[FROM, VIA, BACK])),
        Err(SimulationError::MissingActionInputs(ActionKind::Move))
    );
    assert_eq!(s.state, before);
}

#[test]
fn movement_requires_available_points_and_rechecks_them_after_each_commit() {
    for (ap, mp) in [(0, 4), (2, 4), (3, 0), (1, 0)] {
        let mut s = marching_session();
        let unit = s.state.units.get_mut(&A).unwrap();
        unit.action_points = ap;
        unit.move_points = mp;
        let before = s.state.clone();
        let view = s.tactical_observation(F).unwrap();
        assert!(!view.tactics().unwrap().moves.contains(&(A, VIA)));
        assert_eq!(
            s.movement_route(F, A, VIA),
            Err(RuleRejection::UnitIneligible.into())
        );
        assert_eq!(
            s.player_seat(F).submit(intent(&[FROM, VIA])),
            Err(RuleRejection::UnitIneligible.into())
        );
        assert_eq!(s.state, before);
    }

    let mut s = marching_session();
    s.state.visibility.intel_positions.insert(F, [BACK].into());
    s.state.visibility.intel_markers.insert(F, [BACK].into());
    let original = s.state.clone();
    assert_eq!(s.movement_route(F, A, BACK).unwrap(), None);
    let first = s.player_seat(F).submit(intent(&[FROM, VIA])).unwrap();
    assert_eq!(
        (
            s.state.units[&A].action_points,
            s.state.units[&A].move_points
        ),
        (1, 3)
    );
    assert!(!s.state.visibility.hidden_hexes[&F].contains(&BACK));
    assert!(!s.state.visibility.intel_positions[&F].contains(&BACK));
    assert!(!s.state.visibility.intel_markers[&F].contains(&BACK));
    let middle = s.state.clone();
    let route = s.movement_route(F, A, BACK).unwrap().unwrap();
    assert_eq!(route, [VIA, BACK]);
    let action = GameAction::Move { unit_id: A, route };
    let second = s
        .player_seat(F)
        .submit(ActionIntent::new(1, action))
        .unwrap();
    assert_eq!(
        (
            s.state.units[&A].action_points,
            s.state.units[&A].move_points
        ),
        (1, 0)
    );
    assert_eq!(s.state.revision(), 2);
    crate::transition::undo_delta(&mut s.state, second.delta()).unwrap();
    assert_eq!(s.state, middle);
    crate::transition::undo_delta(&mut s.state, first.delta()).unwrap();
    assert_eq!(s.state, original);
}
