//! View-facing material handles and visibility-safe render bindings.
//! Placeholders are explicitly opt-in, shared assets; no one mesh/material per unit.
use bevy::prelude::*;
use uoc_presentation::{ProjectedObject, ViewDetails};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisualKind {
    OwnUnit,
    EnemyContact,
    Headquarters,
    Objective,
}
impl VisualKind {
    pub fn for_details(details: &ViewDetails) -> Self {
        match details {
            ViewDetails::OwnUnit { .. } => Self::OwnUnit,
            ViewDetails::EnemyContact => Self::EnemyContact,
            ViewDetails::Headquarters => Self::Headquarters,
            ViewDetails::Objective => Self::Objective,
        }
    }
}

/// Visual pose is a *display* position, not authoritative hex coordinates.
/// `Unresolved` never results in a visible renderable entity.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub enum RenderPose {
    Unresolved,
    Located(Vec3),
}
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderBound;

#[derive(Resource, Clone)]
pub struct VisualAssetCatalog {
    shared_mesh: Handle<Mesh>,
    own_unit: Handle<StandardMaterial>,
    enemy_contact: Handle<StandardMaterial>,
    headquarters: Handle<StandardMaterial>,
    objective: Handle<StandardMaterial>,
}
impl VisualAssetCatalog {
    /// The only accepted handles are Bevy assets; not raw file paths or model state.
    pub fn new(
        shared_mesh: Handle<Mesh>,
        own_unit: Handle<StandardMaterial>,
        enemy_contact: Handle<StandardMaterial>,
        headquarters: Handle<StandardMaterial>,
        objective: Handle<StandardMaterial>,
    ) -> Self {
        Self {
            shared_mesh,
            own_unit,
            enemy_contact,
            headquarters,
            objective,
        }
    }
    fn material(&self, kind: VisualKind) -> Handle<StandardMaterial> {
        match kind {
            VisualKind::OwnUnit => self.own_unit.clone(),
            VisualKind::EnemyContact => self.enemy_contact.clone(),
            VisualKind::Headquarters => self.headquarters.clone(),
            VisualKind::Objective => self.objective.clone(),
        }
    }
}

/// First attach a CPU-only pose; this works in headless ECS tests without a GPU.
pub(crate) fn attach_poses(
    mut commands: Commands,
    missing: Query<Entity, (With<ProjectedObject>, Without<RenderPose>)>,
) {
    for entity in &missing {
        commands.entity(entity).insert(RenderPose::Unresolved);
    }
}

type UnboundMarkers<'w, 's> =
    Query<'w, 's, (Entity, &'static ViewDetails), (With<ProjectedObject>, Without<RenderBound>)>;

/// When the application has installed a shared asset catalog, attach render handles.
/// Default: no catalog => no visible primitives; it never fabricates game art.
pub(crate) fn attach_meshes(
    mut commands: Commands,
    catalog: Option<Res<VisualAssetCatalog>>,
    missing: UnboundMarkers,
) {
    let Some(catalog) = catalog else {
        return;
    };
    for (entity, details) in &missing {
        let kind = VisualKind::for_details(details);
        commands.entity(entity).insert((
            Mesh3d(catalog.shared_mesh.clone()),
            MeshMaterial3d(catalog.material(kind)),
            Transform::IDENTITY,
            Visibility::Hidden,
            RenderBound,
        ));
    }
}

type ProjectedPoses<'w, 's> = Query<
    'w,
    's,
    (
        Ref<'static, uoc_presentation::VisibleHex>,
        &'static mut RenderPose,
        Option<&'static mut Transform>,
        Option<&'static mut Visibility>,
    ),
    With<ProjectedObject>,
>;

/// A view can lose visibility at any moment, including missing/unverified layout.
/// In those cases the renderer fails closed rather than showing stale coordinates.
pub(crate) fn synchronize_poses(
    layout: Res<crate::RenderSpatialLayout>,
    frame: Option<Res<uoc_presentation::VisibleFrame>>,
    mut last_mask: Local<Option<u64>>,
    mut query: ProjectedPoses,
) {
    let mask = frame.as_ref().map(|f| f.mask_generation());
    let refresh = *last_mask != mask;
    *last_mask = mask;
    for (hex, mut pose, transform, visibility) in &mut query {
        // Late mesh binding and external component edits also require a sync.
        if !refresh
            && !layout.is_changed()
            && !hex.is_changed()
            && !pose.is_changed()
            && !transform.as_ref().is_some_and(|t| t.is_changed())
            && !visibility.as_ref().is_some_and(|v| v.is_changed())
        {
            continue;
        }
        match layout.position(hex.0) {
            Some(position) => {
                pose.set_if_neq(RenderPose::Located(position));
                if let Some(mut transform) = transform
                    && transform.translation != position
                {
                    transform.translation = position;
                }
                if let Some(mut visibility) = visibility {
                    // An approved objective may have a known pose outside the
                    // current ground mask. Keep its pose without drawing it.
                    let visible = frame.as_ref().is_none_or(|f| {
                        f.scope()
                            .is_some_and(|s| s.visible_hexes().contains(&hex.0))
                    });
                    visibility.set_if_neq(if visible {
                        Visibility::Visible
                    } else {
                        Visibility::Hidden
                    });
                }
            }
            None => {
                pose.set_if_neq(RenderPose::Unresolved);
                if let Some(mut visibility) = visibility {
                    visibility.set_if_neq(Visibility::Hidden);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unchanged_pose_keeps_change_tick_and_late_binding_syncs() {
        use uoc_domain::{HexId, UnitId};
        use uoc_presentation::{VisibleHex, VisibleKey};
        let mut app = App::new();
        app.insert_resource(
            crate::RenderSpatialLayout::from_positions([(HexId(1), Vec3::X)]).unwrap(),
        )
        .add_systems(Update, synchronize_poses);
        let id = app
            .world_mut()
            .spawn((
                ProjectedObject(VisibleKey::OwnUnit(UnitId(1))),
                VisibleHex(HexId(1)),
                RenderPose::Unresolved,
            ))
            .id();
        app.update();
        let tick = app
            .world()
            .entity(id)
            .get_ref::<RenderPose>()
            .unwrap()
            .last_changed();
        app.update();
        assert_eq!(
            app.world()
                .entity(id)
                .get_ref::<RenderPose>()
                .unwrap()
                .last_changed(),
            tick
        );
        app.world_mut()
            .entity_mut(id)
            .insert((Transform::IDENTITY, Visibility::Hidden));
        app.update();
        assert_eq!(
            app.world().get::<Transform>(id).unwrap().translation,
            Vec3::X
        );
        assert_eq!(
            app.world().get::<Visibility>(id),
            Some(&Visibility::Visible)
        );
        app.insert_resource(crate::RenderSpatialLayout::default());
        app.update();
        assert_eq!(app.world().get::<Visibility>(id), Some(&Visibility::Hidden));
    }
    #[test]
    fn visual_kind_uses_only_sanitized_fields() {
        assert_eq!(
            VisualKind::for_details(&ViewDetails::EnemyContact),
            VisualKind::EnemyContact
        );
        assert_eq!(
            VisualKind::for_details(&ViewDetails::Headquarters),
            VisualKind::Headquarters
        );
    }
}
