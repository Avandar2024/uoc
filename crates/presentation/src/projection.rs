//! A real ECS projection adapter (not a game rules implementation).
//! Handles spawn/update/despawn on changes to faction-filtered observation snapshots.
use crate::{ProjectionError, VisibleFrame};
use bevy::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use uoc_domain::{HexId, HqId, ObjectiveId, UnitId};
use uoc_observation::PlayerObservation;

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
    entities: BTreeMap<VisibleKey, Entity>,
}

pub(crate) fn collect(
    frame: &PlayerObservation,
) -> Result<BTreeMap<VisibleKey, (HexId, ViewDetails)>, ProjectionError> {
    let mut result = BTreeMap::new();
    let mut unit_ids = BTreeSet::new();
    for unit in frame.own_units() {
        if !unit_ids.insert(unit.id) {
            return Err(ProjectionError::EntityMappingInvariant);
        }
        if let Some(at) = unit.at {
            if result
                .insert(
                    VisibleKey::OwnUnit(unit.id),
                    (
                        at,
                        ViewDetails::OwnUnit {
                            active_steps: unit.active_steps,
                            suppressed_steps: unit.suppressed_steps,
                            supply_level: unit.supply_level,
                            move_points: unit.move_points,
                            action_points: unit.action_points,
                        },
                    ),
                )
                .is_some()
            {
                return Err(ProjectionError::EntityMappingInvariant);
            }
        }
    }
    for enemy in frame.enemy_contacts() {
        if !unit_ids.insert(enemy.id) {
            return Err(ProjectionError::EntityMappingInvariant);
        }
        if result
            .insert(
                VisibleKey::EnemyContact(enemy.id),
                (enemy.last_seen_at, ViewDetails::EnemyContact),
            )
            .is_some()
        {
            return Err(ProjectionError::EntityMappingInvariant);
        }
    }
    for hq in frame.visible_hqs() {
        if let Some(at) = hq.at {
            if result
                .insert(
                    VisibleKey::Headquarters(hq.id),
                    (at, ViewDetails::Headquarters),
                )
                .is_some()
            {
                return Err(ProjectionError::EntityMappingInvariant);
            }
        }
    }
    for objective in frame.visible_objectives() {
        if let Some(at) = objective.at {
            if result
                .insert(
                    VisibleKey::Objective(objective.id),
                    (at, ViewDetails::Objective),
                )
                .is_some()
            {
                return Err(ProjectionError::EntityMappingInvariant);
            }
        }
    }
    Ok(result)
}

/// Diff against *visible* identities only. ECS entities are ephemeral and never used as UnitId.
/// Commands are deferred; dependent visual systems must run after the Project set.
pub(crate) fn synchronize(
    mut commands: Commands,
    frame: Res<VisibleFrame>,
    mut index: ResMut<ProjectionIndex>,
    existing: Query<(&VisibleHex, &ViewDetails), With<ProjectedObject>>,
    mut cues: MessageWriter<PresentationCue>,
) {
    if index.last_generation == Some(frame.generation()) {
        return;
    }

    let candidate = match frame.current() {
        Some(observation) => match collect(observation) {
            Ok(candidate) => candidate,
            Err(_) => {
                // A malformed filtered snapshot must not leave a partial or stale view.
                for (_, entity) in std::mem::take(&mut index.entities) {
                    commands.entity(entity).despawn();
                }
                index.last_generation = Some(frame.generation());
                return;
            }
        },
        None => BTreeMap::new(),
    };

    let retired: Vec<_> = index
        .entities
        .iter()
        .filter(|(key, _)| !candidate.contains_key(key))
        .map(|(key, id)| (*key, *id))
        .collect();
    for (key, entity) in retired {
        index.entities.remove(&key);
        commands.entity(entity).despawn();
        cues.write(PresentationCue::Disappeared { id: key });
    }

    for (key, (location, details)) in candidate {
        if let Some(&entity) = index.entities.get(&key) {
            if let Ok((old_location, old_details)) = existing.get(entity) {
                if old_location.0 != location {
                    cues.write(PresentationCue::Relocated {
                        id: key,
                        from: old_location.0,
                        to: location,
                    });
                }
                if old_location.0 != location || *old_details != details {
                    commands
                        .entity(entity)
                        .insert((VisibleHex(location), details));
                }
                continue;
            }
            // Another presentation system may have despawned the view. Repair identity.
            index.entities.remove(&key);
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
    index.last_generation = Some(frame.generation());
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
