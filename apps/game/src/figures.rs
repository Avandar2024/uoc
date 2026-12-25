//! Bind one shared visual per approved friendly tag. The projected
//! parent carries only the transform and visibility, never a base mesh.
use crate::art::{Error, FigureSource};
use bevy::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use uoc_domain::{FactionId, UnitId};
use uoc_presentation::{BridgeStage, ProjectedObject, VisibleFrame, VisibleHex, VisibleKey};
use uoc_rendering::{RenderBound, RenderStage};

struct Figure {
    name: String,
    mesh: Handle<Mesh>,
    paint: Handle<StandardMaterial>,
    poses: Vec<Transform>,
}
#[derive(Resource)]
struct Figures {
    viewer: FactionId,
    tags: BTreeMap<UnitId, String>,
    catalog: BTreeMap<String, Figure>,
}

pub fn install(
    app: &mut App,
    viewer: FactionId,
    tags: &BTreeMap<UnitId, String>,
    sources: &[&dyn FigureSource],
) -> Result<(), Error> {
    let mut catalog = BTreeMap::new();
    for tag in tags.values().collect::<BTreeSet<_>>() {
        for source in sources {
            let Some(asset) = source.load(tag)? else {
                continue;
            };
            if asset.poses.is_empty() || asset.poses.iter().any(|pose| !pose.is_finite()) {
                return Err(Error::Format("invalid formation"));
            }
            let mut material = asset.material;
            if let Some(img) = asset.diffuse {
                material.base_color_texture =
                    Some(app.world_mut().resource_mut::<Assets<Image>>().add(img));
            }
            if let Some(img) = asset.normal_specular {
                let map = app.world_mut().resource_mut::<Assets<Image>>().add(img);
                material.normal_map_texture = Some(map.clone());
                material.specular_texture = Some(map);
            }
            let mesh = app
                .world_mut()
                .resource_mut::<Assets<Mesh>>()
                .add(asset.mesh);
            let paint = app
                .world_mut()
                .resource_mut::<Assets<StandardMaterial>>()
                .add(material);
            catalog.insert(
                tag.clone(),
                Figure {
                    name: asset.name,
                    mesh,
                    paint,
                    poses: asset.poses,
                },
            );
            break;
        }
        if !catalog.contains_key(tag) {
            eprintln!("Unsupported model {tag}, using a flag");
        }
    }
    let names: BTreeMap<_, _> = tags
        .iter()
        .filter_map(|(&id, tag)| Some((id, catalog.get(tag)?.name.clone())))
        .collect();
    eprintln!(
        "{} friendly units, {} model types",
        names.len(),
        catalog.len()
    );
    app.insert_resource(uoc_interface::OwnUnitLabels { viewer, names })
        .insert_resource(Figures {
            viewer,
            tags: tags.clone(),
            catalog,
        })
        .add_systems(
            Update,
            attach
                .in_set(BridgeStage::Animate)
                .after(RenderStage::AttachPose)
                .before(RenderStage::BindMesh),
        )
        .add_systems(
            Update,
            ground
                .in_set(BridgeStage::Animate)
                .after(RenderStage::Position)
                .before(RenderStage::Visibility),
        );
    Ok(())
}

fn attach(
    mut commands: Commands,
    frame: Res<VisibleFrame>,
    figures: Res<Figures>,
    objects: Query<(Entity, &ProjectedObject), Without<RenderBound>>,
) {
    if frame.viewer() != Some(figures.viewer) {
        return;
    }
    for (entity, object) in &objects {
        let VisibleKey::OwnUnit(id) = object.0 else {
            continue;
        };
        let Some(figure) = figures
            .tags
            .get(&id)
            .and_then(|tag| figures.catalog.get(tag))
        else {
            continue;
        };
        commands.entity(entity).insert((
            Transform::IDENTITY,
            Visibility::Hidden,
            RenderBound,
            ModelParent,
        ));
        for &pose in &figure.poses {
            commands.spawn((
                ChildOf(entity),
                GroundOffset(pose.translation.y),
                Mesh3d(figure.mesh.clone()),
                MeshMaterial3d(figure.paint.clone()),
                pose,
            ));
        }
    }
}

#[derive(Component)]
struct ModelParent;
#[derive(Component)]
struct GroundOffset(f32);

fn ground(
    relief: Option<Res<crate::relief::Relief>>,
    parents: Query<(Ref<VisibleHex>, Ref<Children>), With<ModelParent>>,
    mut models: Query<(&GroundOffset, &mut Transform)>,
) {
    let Some(relief) = relief else { return };
    for (hex, children) in &parents {
        if !hex.is_changed() && !children.is_changed() && !relief.is_changed() {
            continue;
        }
        for child in children.iter() {
            let Ok((offset, mut transform)) = models.get_mut(child) else {
                continue;
            };
            let p = transform.translation;
            let ray = Ray3d::new(Vec3::new(p.x, 2., p.z), Dir3::NEG_Y);
            transform.translation.y =
                offset.0 + relief.hit(hex.0, Vec3::ZERO, ray).map_or(0., |d| 2. - d);
        }
    }
}

#[cfg(test)]
mod tests;
