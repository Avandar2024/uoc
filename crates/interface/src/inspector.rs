//! Browses the current projection, never retaining an object's last known details.
use bevy::{ecs::system::SystemParam, prelude::*};
use uoc_domain::FactionId;
use uoc_presentation::{
    InspectedObject, ProjectedObject, ViewDetails, VisibleFrame, VisibleHex, VisibleKey,
};

/// Optional local model metadata for a single viewer.
#[derive(Resource)]
pub struct OwnUnitLabels {
    pub viewer: FactionId,
    pub names: std::collections::BTreeMap<uoc_domain::UnitId, String>,
}

#[derive(Component)]
pub(super) struct InspectorLabel;

#[derive(Message)]
pub(super) struct PickedObject {
    key: VisibleKey,
    generation: u64,
}

pub(super) fn pick_object(
    click: On<PointerClick>,
    objects: Query<&ProjectedObject>,
    parents: Query<&ChildOf>,
    frame: Res<VisibleFrame>,
    mut picks: MessageWriter<PickedObject>,
) {
    if click.button == PointerButton::Primary
        && frame.scope().is_some()
        && click.entity == click.original_event_target()
        && let Ok(object) = objects.get(click.entity).or_else(|_| {
            // A figure mesh is an immediate child of its projected parent.
            objects.get(parents.get(click.entity)?.parent())
        })
    {
        picks.write(PickedObject {
            key: object.0,
            generation: frame.generation(),
        });
    }
}

#[derive(Default)]
struct Cursor {
    generation: Option<u64>,
    viewer: Option<FactionId>,
    selected: Option<VisibleKey>,
}

#[derive(SystemParam)]
pub(super) struct InspectorInput<'w, 's> {
    keys: Option<Res<'w, ButtonInput<KeyCode>>>,
    picks: MessageReader<'w, 's, PickedObject>,
    cursor: Local<'s, Cursor>,
}

pub(super) fn inspect_objects(
    frame: Res<VisibleFrame>,
    mut input: InspectorInput,
    types: Option<Res<OwnUnitLabels>>,
    mut commands: Commands,
    objects: Query<(Entity, &ProjectedObject, &VisibleHex, &ViewDetails)>,
    marked: Query<Entity, With<InspectedObject>>,
    mut label: Single<&mut Text, With<InspectorLabel>>,
) {
    let pressed = |key| {
        input
            .keys
            .as_ref()
            .is_some_and(|keys| keys.just_pressed(key))
    };
    let previous = pressed(KeyCode::KeyP);
    let next = pressed(KeyCode::KeyN);
    let pick = input
        .picks
        .read()
        .filter(|pick| pick.generation == frame.generation())
        .last();
    let cursor = &mut input.cursor;
    if cursor.generation == Some(frame.generation()) && !previous && !next && pick.is_none() {
        return;
    }
    cursor.generation = Some(frame.generation());
    if cursor.viewer != frame.viewer() {
        cursor.selected = None;
        cursor.viewer = frame.viewer();
    }
    if frame.scope().is_none() {
        for old in &marked {
            commands.entity(old).remove::<InspectedObject>();
        }
        label.0.clear();
        return;
    }
    let mut entries: Vec<_> = objects.iter().collect();
    entries.sort_unstable_by_key(|(_, object, _, _)| object.0);
    let count = entries.len();
    if count == 0 {
        cursor.selected = None;
        label.0 = "No visible objects".into();
        return;
    }
    let current = cursor.selected.and_then(|key| {
        entries
            .binary_search_by_key(&key, |(_, object, _, _)| object.0)
            .ok()
    });
    let picked = pick.and_then(|pick| {
        entries
            .binary_search_by_key(&pick.key, |(_, object, _, _)| object.0)
            .ok()
    });
    let index = picked.unwrap_or_else(|| match (current, previous, next) {
        (None, _, _) => 0,
        (Some(i), true, false) => (i + count - 1) % count,
        (Some(i), false, true) => (i + 1) % count,
        (Some(i), _, _) => i,
    });
    let (entity, object, hex, details) = entries[index];
    for old in &marked {
        if old != entity {
            commands.entity(old).remove::<InspectedObject>();
        }
    }
    if !marked.contains(entity) {
        commands.entity(entity).insert(InspectedObject);
    }
    cursor.selected = Some(object.0);
    let (kind, id) = match object.0 {
        VisibleKey::OwnUnit(id) => ("Own unit", id.0),
        VisibleKey::EnemyContact(id) => ("Enemy contact", id.0),
        VisibleKey::Headquarters(id) => ("Headquarters", id.0),
        VisibleKey::Objective(id) => ("Objective", id.0),
    };
    let position = if matches!(object.0, VisibleKey::EnemyContact(_)) {
        "Last seen hex"
    } else {
        "Hex"
    };
    label.0 = format!(
        "OBJECT {} / {count}   [P] Prev   [N] Next\n{kind} {id}  |  {position} {}",
        index + 1,
        hex.0.0
    );
    if let VisibleKey::OwnUnit(id) = object.0
        && let Some(types) = types.as_ref()
        && frame.viewer() == Some(types.viewer)
        && let Some(name) = types.names.get(&id)
    {
        label.0.push('\n');
        label.0.push_str(name);
    }
    if let ViewDetails::OwnUnit {
        active_steps,
        suppressed_steps,
        supply_level,
        move_points,
        action_points,
    } = details
    {
        label.0.push_str(&format!("\nSteps {active_steps} active / {suppressed_steps} suppressed\nSupply {supply_level}  |  MP {move_points}  |  AP {action_points}"));
    }
}
