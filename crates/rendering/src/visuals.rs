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

/// When the application has installed a shared asset catalog, attach render handles.
/// Default: no catalog => no visible primitives; it never fabricates game art.
pub(crate) fn attach_meshes(
    mut commands: Commands,
    catalog: Option<Res<VisualAssetCatalog>>,
    missing: Query<(Entity, &ViewDetails), (With<ProjectedObject>, Without<RenderBound>)>,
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

/// A view can lose visibility at any moment, including missing/unverified layout.
/// In those cases the renderer fails closed rather than showing stale coordinates.
pub(crate) fn synchronize_poses(
    layout: Res<crate::RenderSpatialLayout>,
    mut query: Query<
        (
            &uoc_presentation::VisibleHex,
            &mut RenderPose,
            Option<&mut Transform>,
            Option<&mut Visibility>,
        ),
        With<ProjectedObject>,
    >,
) {
    for (hex, mut pose, transform, visibility) in &mut query {
        match layout.position(hex.0) {
            Some(position) => {
                *pose = RenderPose::Located(position);
                if let Some(mut transform) = transform {
                    transform.translation = position;
                }
                if let Some(mut visibility) = visibility {
                    *visibility = Visibility::Visible;
                }
            }
            None => {
                *pose = RenderPose::Unresolved;
                if let Some(mut visibility) = visibility {
                    *visibility = Visibility::Hidden;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
