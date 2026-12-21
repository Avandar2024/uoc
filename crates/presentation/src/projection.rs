//! A real ECS projection adapter (not a game rules implementation).
//! Handles spawn/update/despawn on changes to faction-filtered observation snapshots.
#[cfg(test)]
use crate::ProjectionError;
use crate::VisibleFrame;
use bevy::prelude::*;
use std::collections::BTreeMap;
use uoc_domain::{HexId, HqId, ObjectiveId, UnitId};
#[cfg(test)]
use uoc_observation::PlayerObservation;
use uoc_observation::{EnemyContact, OwnUnitView, VisibleHq, VisibleObjective};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VisibleKey {
    OwnUnit(UnitId),
    EnemyContact(UnitId),
    Headquarters(HqId),
    Objective(ObjectiveId),
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectedObject(pub VisibleKey);

/// Ephemeral HUD focus on a projected entity. Contains no cached map position.
#[derive(Component)]
pub struct InspectedObject;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct VisibleHex(pub HexId);

/// Sanitized display attributes, NOT the underlying UnitState.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub enum ViewDetails {
    OwnUnit {
        active_steps: i32,
        suppressed_steps: i32,
        supply_level: i32,
        move_points: i32,
        action_points: i32,
    },
    EnemyContact,
    Headquarters,
    Objective,
}

#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub enum PresentationCue {
    Appeared {
        id: VisibleKey,
        at: HexId,
    },
    Relocated {
        id: VisibleKey,
        from: HexId,
        to: HexId,
    },
    Disappeared {
        id: VisibleKey,
    },
}

#[derive(Resource, Default)]
struct ProjectionIndex {
    last_generation: Option<u64>,
    epoch: u64,
    revision: Option<u64>,
    entities: BTreeMap<VisibleKey, Entity>,
}

/// Clear transient effects once per resynchronization, before Animate reads new cues.
#[derive(Event)]
pub struct ProjectionReset;

fn rows<'a>(
    units: &'a [OwnUnitView],
    contacts: &'a [EnemyContact],
    hqs: &'a [VisibleHq],
    objectives: &'a [VisibleObjective],
) -> impl Iterator<Item = (VisibleKey, Option<HexId>, ViewDetails)> + 'a {
    units
        .iter()
        .map(|u| {
            (
                VisibleKey::OwnUnit(u.id),
                u.at,
                ViewDetails::OwnUnit {
                    active_steps: u.active_steps,
                    suppressed_steps: u.suppressed_steps,
                    supply_level: u.supply_level,
                    move_points: u.move_points,
                    action_points: u.action_points,
                },
            )
        })
        .chain(contacts.iter().map(|e| {
            (
                VisibleKey::EnemyContact(e.id),
                Some(e.last_seen_at),
                ViewDetails::EnemyContact,
            )
        }))
        .chain(hqs.iter().map(|h| {
            (
                VisibleKey::Headquarters(h.id),
                h.at,
                ViewDetails::Headquarters,
            )
        }))
        .chain(
            objectives
                .iter()
                .map(|o| (VisibleKey::Objective(o.id), o.at, ViewDetails::Objective)),
        )
}

fn retire(
    key: VisibleKey,
    index: &mut ProjectionIndex,
    commands: &mut Commands,
    cues: &mut Messages<PresentationCue>,
) {
    if let Some(entity) = index.entities.remove(&key) {
        commands.entity(entity).despawn();
        cues.write(PresentationCue::Disappeared { id: key });
    }
}

/// Project a contiguous update only against its actual base. If multiple snapshots
/// were accepted before Project, rebuild from the latest validated snapshot.
pub(crate) fn synchronize(
    mut commands: Commands,
    frame: Res<VisibleFrame>,
    mut index: ResMut<ProjectionIndex>,
    mut existing: Query<(&mut VisibleHex, &mut ViewDetails), With<ProjectedObject>>,
    mut cues: ResMut<Messages<PresentationCue>>,
) {
    // This query has only archetypal filters. Count matching rows without
    // walking every object or registering an observer per despawn.
    let intact = existing.count() >= index.entities.len();
    if intact && index.last_generation == Some(frame.generation()) && index.epoch == frame.epoch() {
        return;
    }
    let update = frame.update.as_ref().filter(|u| {
        intact
            && index.epoch == frame.epoch()
            && index.last_generation == Some(frame.generation().wrapping_sub(1))
            && index.revision == Some(u.base_revision)
            && frame
                .scope()
                .is_some_and(|s| s.viewer() == u.viewer && s.revision() == u.revision)
    });
    if update.is_none() {
        for entity in std::mem::take(&mut index.entities).into_values() {
            commands.entity(entity).try_despawn();
        }
        if index.revision.is_some() || index.epoch != frame.epoch() {
            cues.clear();
            commands.trigger(ProjectionReset);
        }
    }
    index.last_generation = Some(frame.generation());
    index.epoch = frame.epoch();
    index.revision = frame.scope().map(|s| s.revision());
    let Some(view) = frame.current() else { return };
    let changed = if let Some(u) = update {
        let retired = u
            .retired_own
            .iter()
            .copied()
            .map(VisibleKey::OwnUnit)
            .chain(
                u.retired_contacts
                    .iter()
                    .copied()
                    .map(VisibleKey::EnemyContact),
            )
            .chain(u.retired_hqs.iter().copied().map(VisibleKey::Headquarters))
            .chain(
                u.retired_objectives
                    .iter()
                    .copied()
                    .map(VisibleKey::Objective),
            );
        for key in retired {
            retire(key, &mut index, &mut commands, &mut cues);
        }
        let p = &u.upserts;
        rows(
            &p.own_units,
            &p.enemy_contacts,
            &p.visible_hqs,
            &p.visible_objectives,
        )
    } else {
        rows(
            view.own_units(),
            view.enemy_contacts(),
            view.visible_hqs(),
            view.visible_objectives(),
        )
    };
    for (key, at, details) in changed {
        let Some(location) = at else {
            retire(key, &mut index, &mut commands, &mut cues);
            continue;
        };
        if let Some(&entity) = index.entities.get(&key) {
            if let Ok((mut hex, mut attributes)) = existing.get_mut(entity) {
                let from = hex.0;
                if hex.set_if_neq(VisibleHex(location)) {
                    cues.write(PresentationCue::Relocated {
                        id: key,
                        from,
                        to: location,
                    });
                }
                attributes.set_if_neq(details);
                continue;
            }
            commands.entity(entity).despawn();
        }
        let entity = commands
            .spawn((ProjectedObject(key), VisibleHex(location), details))
            .id();
        index.entities.insert(key, entity);
        cues.write(PresentationCue::Appeared {
            id: key,
            at: location,
        });
    }
}
pub(crate) fn install(app: &mut App) {
    app.init_resource::<ProjectionIndex>()
        .add_message::<PresentationCue>()
        .add_systems(Update, synchronize.in_set(crate::BridgeStage::Project));
}

/// The private index never exposes mutable ECS identity mapping to UI or AI.
/// The only public identity information is the read-only ProjectedObject component.
#[cfg(test)]
mod tests {
    use super::*;
    use uoc_domain::FactionId;
    use uoc_observation::{OwnUnitView, VisibleParts};
    fn frame(revision: u64, position: Option<HexId>) -> PlayerObservation {
        PlayerObservation::from_filtered_parts(
            FactionId(1),
            revision,
            VisibleParts {
                own_units: vec![OwnUnitView {
                    id: UnitId(9),
                    at: position,
                    active_steps: 2,
                    suppressed_steps: 0,
                    supply_level: 3,
                    move_points: 2,
                    action_points: 1,
                }],
                ..Default::default()
            },
        )
    }
    #[test]
    fn create_update_remove_from_sanitized_snapshots() {
        let mut app = App::new();
        app.add_plugins(crate::PresentationPlugin);
        app.world_mut()
            .resource_mut::<VisibleFrame>()
            .accept(frame(0, Some(HexId(5))))
            .unwrap();
        app.update();
        let entity = {
            let mut query = app
                .world_mut()
                .query::<(Entity, &ProjectedObject, &VisibleHex)>();
            let results: Vec<_> = query
                .iter(app.world())
                .map(|(e, key, hex)| (e, key.0, hex.0))
                .collect();
            assert_eq!(results.len(), 1);
            assert_eq!(results[0].1, VisibleKey::OwnUnit(UnitId(9)));
            assert_eq!(results[0].2, HexId(5));
            results[0].0
        };
        app.world_mut()
            .resource_mut::<VisibleFrame>()
            .accept(frame(1, Some(HexId(7))))
            .unwrap();
        app.update();
        assert_eq!(
            app.world().get::<VisibleHex>(entity),
            Some(&VisibleHex(HexId(7)))
        );
        app.world_mut()
            .resource_mut::<VisibleFrame>()
            .accept(frame(2, None))
            .unwrap();
        app.update();
        assert!(app.world().get::<ProjectedObject>(entity).is_none());
    }
    #[test]
    fn clearing_visibility_removes_entire_projection() {
        let mut app = App::new();
        app.add_plugins(crate::PresentationPlugin);
        app.world_mut()
            .resource_mut::<VisibleFrame>()
            .accept(frame(0, Some(HexId(5))))
            .unwrap();
        app.update();
        app.world_mut().resource_mut::<VisibleFrame>().clear();
        app.update();
        let mut q = app.world_mut().query::<&ProjectedObject>();
        assert_eq!(q.iter(app.world()).count(), 0);
    }
    #[test]
    fn malformed_duplicate_visible_unit_is_rejected_without_mutating_frame() {
        let mut visible = VisibleFrame::default();
        visible.accept(frame(0, Some(HexId(5)))).unwrap();
        let original_generation = visible.generation();
        let repeated = frame(1, Some(HexId(6)));
        let duplicate = repeated.own_units()[0].clone();
        let bad = PlayerObservation::from_filtered_parts(
            FactionId(1),
            1,
            VisibleParts {
                own_units: vec![duplicate.clone(), duplicate],
                ..Default::default()
            },
        );
        assert_eq!(
            visible.accept(bad),
            Err(ProjectionError::EntityMappingInvariant)
        );
        assert_eq!(visible.generation(), original_generation);
        assert_eq!(visible.current().unwrap().revision(), 0);
    }
    #[test]
    fn rejects_stale_and_cross_faction_frames() {
        let mut visible = VisibleFrame::default();
        visible.accept(frame(3, Some(HexId(5)))).unwrap();
        assert_eq!(
            visible.accept(frame(2, Some(HexId(5)))),
            Err(ProjectionError::StaleFrame {
                incoming: 2,
                current: 3
            })
        );
        let foreign =
            PlayerObservation::from_filtered_parts(FactionId(2), 4, VisibleParts::default());
        assert_eq!(visible.accept(foreign), Err(ProjectionError::ViewerChanged));
    }
}

#[cfg(test)]
mod measurements {
    use super::*;
    use crate::BridgeStage;
    use std::time::{Duration, Instant};
    use uoc_domain::FactionId;
    use uoc_observation::{EnemyContact, VisibleParts};

    #[derive(Resource, Default, Debug, PartialEq)]
    struct Writes {
        positions: usize,
        details: usize,
        removed: usize,
    }
    fn count(
        mut totals: ResMut<Writes>,
        positions: Query<(), Changed<VisibleHex>>,
        details: Query<(), Changed<ViewDetails>>,
        mut removed: RemovedComponents<ProjectedObject>,
    ) {
        totals.positions += positions.iter().count();
        totals.details += details.iter().count();
        totals.removed += removed.read().count();
    }
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(crate::PresentationPlugin)
            .init_resource::<Writes>()
            .add_systems(Update, count.in_set(BridgeStage::Animate));
        app
    }
    fn contacts(revision: u64, n: u32) -> PlayerObservation {
        let mut parts = VisibleParts::default();
        for i in 0..n {
            let at = HexId(if i == 0 && revision % 2 == 1 {
                n + 1
            } else {
                i
            });
            parts.visible_hexes.insert(at);
            parts.enemy_contacts.push(EnemyContact {
                id: UnitId(i),
                last_seen_at: at,
            });
        }
        PlayerObservation::from_filtered_parts(FactionId(1), revision, parts)
    }
    fn publish(app: &mut App, obs: PlayerObservation) {
        app.world_mut()
            .resource_mut::<VisibleFrame>()
            .accept(obs)
            .unwrap();
        app.update();
    }
    fn snapshot(app: &mut App) -> BTreeMap<VisibleKey, (HexId, ViewDetails)> {
        let mut q = app
            .world_mut()
            .query::<(&ProjectedObject, &VisibleHex, &ViewDetails)>();
        let mut result = BTreeMap::new();
        for (k, h, d) in q.iter(app.world()) {
            assert!(result.insert(k.0, (h.0, d.clone())).is_none());
        }
        result
    }
    #[test]
    fn incremental_projection_matches_fresh_world_across_fog_and_unplacement() {
        let mut live = app();
        for (r, n) in [8, 8, 0, 2, 6, 1, 0].into_iter().enumerate() {
            let obs = contacts(r as u64, n);
            let mut fresh = app();
            publish(&mut fresh, obs.clone());
            publish(&mut live, obs);
            assert_eq!(snapshot(&mut live), snapshot(&mut fresh));
            assert_eq!(
                live.world().resource::<VisibleFrame>().current(),
                fresh.world().resource::<VisibleFrame>().current()
            );
        }
    }
    #[test]
    fn concealment_emits_only_retirement_and_reset_drops_buffered_positions() {
        let mut app = app();
        publish(&mut app, contacts(0, 1));
        let mask = app.world().resource::<VisibleFrame>().mask_generation();
        publish(&mut app, contacts(1, 0));
        assert_ne!(
            app.world().resource::<VisibleFrame>().mask_generation(),
            mask
        );
        let mut messages = app.world_mut().resource_mut::<Messages<PresentationCue>>();
        let cues = messages.drain().collect::<Vec<_>>();
        assert_eq!(
            cues.last(),
            Some(&PresentationCue::Disappeared {
                id: VisibleKey::EnemyContact(UnitId(0))
            })
        );
        assert!(
            !cues
                .iter()
                .any(|c| matches!(c, PresentationCue::Relocated { .. }))
        );
        publish(&mut app, contacts(2, 1));
        app.world_mut().resource_mut::<VisibleFrame>().clear();
        publish(
            &mut app,
            PlayerObservation::from_filtered_parts(FactionId(2), 2, VisibleParts::default()),
        );
        assert!(
            app.world()
                .resource::<Messages<PresentationCue>>()
                .is_empty()
        );
        assert!(snapshot(&mut app).is_empty());
    }
    #[test]
    fn write_only_changed_components_and_keep_entity() {
        let mut app = app();
        let own = |revision, pos, steps| {
            PlayerObservation::from_filtered_parts(
                FactionId(1),
                revision,
                VisibleParts {
                    own_units: vec![OwnUnitView {
                        id: UnitId(1),
                        at: pos,
                        active_steps: steps,
                        suppressed_steps: 0,
                        supply_level: 3,
                        move_points: 1,
                        action_points: 2,
                    }],
                    ..Default::default()
                },
            )
        };
        let key = VisibleKey::OwnUnit(UnitId(1));
        publish(&mut app, own(0, Some(HexId(1)), 1));
        let original = app.world().resource::<ProjectionIndex>().entities[&key];
        let mask = app.world().resource::<VisibleFrame>().mask_generation();
        for (r, at, steps, pos, details) in [(1, 1, 1, 1, 1), (2, 2, 1, 2, 1), (3, 2, 2, 2, 2)] {
            publish(&mut app, own(r, Some(HexId(at)), steps));
            assert_eq!(
                *app.world().resource::<Writes>(),
                Writes {
                    positions: pos,
                    details,
                    removed: 0
                }
            );
            assert_eq!(
                app.world().resource::<ProjectionIndex>().entities[&key],
                original
            );
            assert_eq!(
                app.world().resource::<VisibleFrame>().mask_generation(),
                mask
            );
        }
        publish(&mut app, own(4, None, 2));
        assert!(snapshot(&mut app).is_empty());
        publish(&mut app, own(5, Some(HexId(3)), 2));
        assert_ne!(
            app.world().resource::<ProjectionIndex>().entities[&key],
            original
        );
    }
    #[test]
    fn resets_discard_old_identity_and_missed_bases_rebuild() {
        let mut app = app();
        publish(&mut app, contacts(0, 3));
        let key = VisibleKey::EnemyContact(UnitId(0));
        let old = app.world().resource::<ProjectionIndex>().entities[&key];
        app.world_mut().resource_mut::<VisibleFrame>().clear();
        publish(&mut app, contacts(0, 3));
        let new = app.world().resource::<ProjectionIndex>().entities[&key];
        assert_ne!(old, new);
        app.world_mut().despawn(new);
        app.update();
        assert_eq!(snapshot(&mut app).len(), 3);
        app.world_mut()
            .resource_mut::<VisibleFrame>()
            .accept(contacts(1, 0))
            .unwrap();
        publish(&mut app, contacts(2, 1));
        assert_eq!(snapshot(&mut app).len(), 1);
        let last = app.world().resource::<ProjectionIndex>().entities[&key];
        publish(&mut app, contacts(7, 1));
        assert_ne!(
            last,
            app.world().resource::<ProjectionIndex>().entities[&key]
        );
        let mut frame = app.world_mut().resource_mut::<VisibleFrame>();
        assert_eq!(frame.accept(contacts(7, 1)), Ok(false));
        assert_eq!(
            frame.accept(contacts(7, 2)),
            Err(ProjectionError::SameRevisionChanged)
        );
    }
    #[test]
    #[ignore = "diagnostic timing, run test_progress.py --mode projection"]
    fn projection_benchmark_ecs() {
        for scenario in ["idle", "move", "fog"] {
            let mut app = app();
            app.world_mut()
                .resource_mut::<VisibleFrame>()
                .accept(contacts(0, 4096))
                .unwrap();
            app.update();
            *app.world_mut().resource_mut::<Writes>() = Writes::default();
            let (mut accept, mut project) = (Duration::ZERO, Duration::ZERO);
            for rev in 1..=40 {
                if scenario != "idle" {
                    let obs = contacts(
                        rev,
                        if scenario == "fog" && rev % 2 == 1 {
                            0
                        } else {
                            4096
                        },
                    );
                    let start = Instant::now();
                    app.world_mut()
                        .resource_mut::<VisibleFrame>()
                        .accept(obs)
                        .unwrap();
                    accept += start.elapsed();
                }
                let start = Instant::now();
                app.update();
                project += start.elapsed();
            }
            println!(
                "bench: {scenario} accept {:?} update {:?} per frame, 40 frames {:?}",
                accept / 40,
                project / 40,
                app.world().resource::<Writes>()
            );
        }
    }
}
