//! Authoritative faction visibility policy.
//!
//! Source evidence: `state/proxy/decompiled_visibility.py:20-40` (`VisibilityFaction`).
//! - `is_uv_visible(uv) = not fow[viewer](uv)` — the fog array's `true` entries are hidden.
//! - `is_entity_visible(e) = e.faction == viewer or not fow(e.uv)`.
//! - `can_see_hidden_data(e) = e.faction == viewer`.
//! - objectives are exposed only for the viewer's own `player_faction`.
//! - intel markers are exposed only to the currently phasing faction.
//!
//! This projects the *current* authoritative mask. Fog propagation on movement, start
//! turn and combat is NOT implemented, so the mask only changes when a rule says so.

use std::collections::BTreeSet;

use uoc_domain::FactionId;
use uoc_observation::{
    EnemyContact, OwnUnitView, PlayerObservation, VisibleHq, VisibleObjective, VisibleParts,
};

use crate::{GameState, ObservationError};

pub(crate) fn observe(
    state: &GameState,
    viewer: FactionId,
) -> Result<PlayerObservation, ObservationError> {
    if !state.factions.contains_key(&viewer) {
        return Err(ObservationError::UnknownFaction);
    }
    // Fail closed: a faction without explicit fog data sees no map hexes at all.
    // Its own units and HQs are still reported because `is_entity_visible` says so.
    let visible_hexes: BTreeSet<_> = match state.visibility.hidden_hexes.get(&viewer) {
        Some(hidden) => state
            .map()
            .cells()
            .keys()
            .filter(|hex| !hidden.contains(hex))
            .copied()
            .collect(),
        None => BTreeSet::new(),
    };

    let mut own_units = Vec::new();
    let mut enemy_contacts = Vec::new();
    for unit in state.units.values() {
        if unit.faction == viewer {
            own_units.push(OwnUnitView {
                id: unit.id,
                at: unit.at,
                active_steps: unit.active_steps,
                suppressed_steps: unit.suppressed_steps,
                supply_level: unit.supply_level,
                move_points: unit.move_points,
                action_points: unit.action_points,
            });
        } else if let Some(at) = unit.at {
            // Enemies are reported only as a minimal contact; never as hidden fields.
            if visible_hexes.contains(&at) {
                enemy_contacts.push(EnemyContact {
                    id: unit.id,
                    last_seen_at: at,
                });
            }
        }
    }

    let visible_hqs = state
        .hqs
        .values()
        .filter_map(|hq| {
            let at = hq.at?;
            (hq.faction == viewer || visible_hexes.contains(&at)).then_some(VisibleHq {
                id: hq.id,
                at: Some(at),
            })
        })
        .collect();

    let visible_objectives = state
        .objectives
        .values()
        .filter_map(|objective| {
            // `Gamelike.get_objectives` filters by the viewer's own `player_faction`; it does
            // not apply a fog test, so own objectives remain known while located.
            let at = objective.at?;
            (objective.player_faction == Some(viewer)).then_some(VisibleObjective {
                id: objective.id,
                at: Some(at),
            })
        })
        .collect();

    let intel_markers = if state.turn.active_faction == viewer {
        state
            .visibility
            .intel_markers
            .get(&viewer)
            .cloned()
            .unwrap_or_default()
    } else {
        BTreeSet::new()
    };

    Ok(PlayerObservation::from_filtered_parts(
        viewer,
        state.revision(),
        VisibleParts {
            visible_hexes,
            own_units,
            enemy_contacts,
            visible_hqs,
            visible_objectives,
            intel_markers,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FactionState, GameState, HqState, ObjectiveState, TurnState};
    use std::sync::Arc;
    use uoc_domain::{HexId, HqId, ObjectiveId, PhaseKind, UnitId};
    use uoc_scenario::fixtures;
    use uoc_spatial::HexMap;

    fn bootstrapped() -> GameState {
        let scenario = fixtures::synthetic_duel();
        let session = crate::SimulationSession::from_scenario(&scenario).unwrap();
        session.state_for_tests().clone()
    }

    #[test]
    fn own_units_are_always_reported_but_enemy_units_in_fog_are_not() {
        let state = bootstrapped();
        let view = observe(&state, FactionId(1)).unwrap();
        assert_eq!(view.own_units().len(), 1);
        assert_eq!(view.own_units()[0].id, UnitId(1));
        // Faction 2's unit sits on hex 3, which the fixture marks hidden for faction 1.
        assert!(view.enemy_contacts().is_empty());
        assert!(!view.visible_hexes().contains(&HexId(3)));
        assert!(view.visible_hexes().contains(&HexId(1)));
    }

    #[test]
    fn enemy_in_a_visible_hex_is_a_contact_without_hidden_fields() {
        let mut state = bootstrapped();
        state
            .visibility
            .hidden_hexes
            .get_mut(&FactionId(1))
            .unwrap()
            .remove(&HexId(3));
        let view = observe(&state, FactionId(1)).unwrap();
        assert_eq!(
            view.enemy_contacts(),
            &[EnemyContact {
                id: UnitId(2),
                last_seen_at: HexId(3)
            }]
        );
    }

    #[test]
    fn hidden_changes_are_empty_and_stationary_contacts_follow_the_mask() {
        use uoc_observation::OrderedObservation;
        let mut state = bootstrapped();
        let viewer = FactionId(1);
        let project = |s: &GameState| OrderedObservation::new(observe(s, viewer).unwrap()).unwrap();
        let start = project(&state);
        state.units.get_mut(&UnitId(2)).unwrap().move_points = 123;
        state.revision += 1;
        let hidden = project(&state);
        let update = start.update_to(&hidden).unwrap();
        assert_eq!(update.upserts, VisibleParts::default());
        assert!(update.retired_contacts.is_empty());
        state
            .visibility
            .hidden_hexes
            .get_mut(&viewer)
            .unwrap()
            .remove(&HexId(3));
        state.revision += 1;
        let seen = project(&state);
        let reveal = hidden.update_to(&seen).unwrap();
        assert_eq!(
            reveal.upserts.enemy_contacts,
            [EnemyContact {
                id: UnitId(2),
                last_seen_at: HexId(3)
            }]
        );
        state
            .visibility
            .hidden_hexes
            .get_mut(&viewer)
            .unwrap()
            .insert(HexId(3));
        state.revision += 1;
        let gone = seen.update_to(&project(&state)).unwrap();
        assert_eq!(gone.retired_contacts, [UnitId(2)]);
        assert_eq!(gone.upserts, VisibleParts::default());
    }

    #[test]
    fn missing_fog_data_fails_closed_but_still_shows_own_units() {
        let mut state = bootstrapped();
        state.visibility.hidden_hexes.remove(&FactionId(1));
        let view = observe(&state, FactionId(1)).unwrap();
        assert!(view.visible_hexes().is_empty());
        assert_eq!(view.own_units().len(), 1);
        assert!(view.enemy_contacts().is_empty());
    }

    #[test]
    fn unknown_faction_is_rejected() {
        assert_eq!(
            observe(&bootstrapped(), FactionId(9)),
            Err(ObservationError::UnknownFaction)
        );
    }

    #[test]
    fn own_hqs_and_objectives_ignore_fog_but_enemy_hqs_do_not() {
        let mut state = bootstrapped();
        state.hqs.insert(
            HqId(1),
            HqState {
                id: HqId(1),
                motor_pool_branch: None,
                motor_pool_flag: false,
                max_cp: 3,
                supply: 3,
                faction: FactionId(1),
                at: Some(HexId(3)),
                command_points: 0,
                force_pool: vec![],
            },
        );
        state.hqs.insert(
            HqId(2),
            HqState {
                id: HqId(2),
                motor_pool_branch: None,
                motor_pool_flag: false,
                max_cp: 3,
                supply: 3,
                faction: FactionId(2),
                at: Some(HexId(3)),
                command_points: 0,
                force_pool: vec![],
            },
        );
        state.objectives.insert(
            ObjectiveId(1),
            ObjectiveState {
                id: ObjectiveId(1),
                at: Some(HexId(3)),
                controlling_faction: None,
                player_faction: Some(FactionId(1)),
                primary: true,
            },
        );
        state.objectives.insert(
            ObjectiveId(2),
            ObjectiveState {
                id: ObjectiveId(2),
                at: Some(HexId(3)),
                controlling_faction: None,
                player_faction: Some(FactionId(2)),
                primary: true,
            },
        );
        let view = observe(&state, FactionId(1)).unwrap();
        assert_eq!(
            view.visible_hqs(),
            &[VisibleHq {
                id: HqId(1),
                at: Some(HexId(3))
            }]
        );
        assert_eq!(
            view.visible_objectives(),
            &[VisibleObjective {
                id: ObjectiveId(1),
                at: Some(HexId(3))
            }]
        );
    }

    #[test]
    fn intel_markers_are_only_for_the_phasing_faction() {
        let mut state = bootstrapped();
        state
            .visibility
            .intel_markers
            .insert(FactionId(1), BTreeSet::from([HexId(4)]));
        state
            .visibility
            .intel_markers
            .insert(FactionId(2), BTreeSet::from([HexId(1)]));
        assert_eq!(
            observe(&state, FactionId(1)).unwrap().intel_markers(),
            &BTreeSet::from([HexId(4)])
        );
        assert!(
            observe(&state, FactionId(2))
                .unwrap()
                .intel_markers()
                .is_empty()
        );
    }

    #[test]
    fn observation_revision_tracks_the_authority() {
        let state = bootstrapped();
        assert_eq!(
            observe(&state, FactionId(1)).unwrap().revision(),
            state.revision()
        );
    }

    #[test]
    fn empty_test_state_is_not_an_omniscient_view() {
        let state = GameState::empty_for_tests(
            Arc::new(HexMap::empty_for_tests()),
            TurnState {
                turn: 1,
                phase_index: 0,
                active_faction: FactionId(1),
                phase_kind: PhaseKind::Playing,
                action_ordinal: 0,
            },
        );
        assert_eq!(
            observe(&state, FactionId(2)),
            Err(ObservationError::UnknownFaction)
        );
        let view = observe(&state, FactionId(1)).unwrap();
        assert!(view.visible_hexes().is_empty());
        assert!(view.own_units().is_empty());
        assert!(view.enemy_contacts().is_empty());
        let _ = FactionState { deployed: false };
    }
}

#[cfg(test)]
#[test]
#[ignore = "diagnostic timing, run test_progress.py --mode projection"]
fn projection_benchmark_observe() {
    use uoc_domain::UnitId;
    let scenario = uoc_scenario::fixtures::synthetic_duel();
    let session = crate::SimulationSession::from_scenario(&scenario).unwrap();
    let mut state = session.state_for_tests().clone();
    let template = state.units[&UnitId(1)].clone();
    for id in 3..=4097 {
        let mut unit = template.clone();
        unit.id = UnitId(id);
        state.units.insert(unit.id, unit);
    }
    let start = std::time::Instant::now();
    for _ in 0..40 {
        std::hint::black_box(observe(&state, FactionId(1)).unwrap());
    }
    println!(
        "bench: observe 4096 own units, four cells: {:?}/frame",
        start.elapsed() / 40
    );
}
