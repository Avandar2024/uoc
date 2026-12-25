//! Bind installed static placements only to their projected parent cell.
use crate::{
    art::{self, BoardArt, Error},
    scene::StaticBoard,
    texture::TextureRole,
};
use bevy::prelude::*;
use std::collections::BTreeMap;
use uoc_domain::HexId;
use uoc_numerics::legacy_hex_geometry::LegacyHexGeometry;
struct Instance {
    model: Handle<Mesh>,
    material: crate::colorgrade::Paint,
    local: Transform,
}
pub struct Scenery {
    features: BTreeMap<HexId, Vec<Instance>>,
}

fn material(world: &mut World, image: Image, cutout: bool) -> crate::colorgrade::Paint {
    let texture = world.resource_mut::<Assets<Image>>().add(image);
    crate::colorgrade::Paint::new(
        world,
        StandardMaterial {
            base_color_texture: Some(texture),
            perceptual_roughness: 0.95,
            alpha_mode: if cutout {
                AlphaMode::Mask(0.45)
            } else {
                AlphaMode::Opaque
            },
            double_sided: cutout,
            cull_mode: if cutout {
                None
            } else {
                Some(bevy::render::render_resource::Face::Back)
            },
            ..default()
        },
        false,
    )
}

impl Scenery {
    pub fn placements(&self) -> impl Iterator<Item = (HexId, usize)> + '_ {
        self.features.iter().map(|(&id, items)| (id, items.len()))
    }
    pub fn load(world: &mut World, battle: &StaticBoard) -> Result<Option<Self>, Error> {
        let Some(source) = uoc_assets::scenery::Scenery::for_map(&battle.map) else {
            return Ok(None);
        };
        let grid = &battle.map;
        let geo = LegacyHexGeometry::new(grid.size[0], grid.size[1], grid.radius)
            .map_err(|_| Error::Format("map geometry"))?;
        let pitch = battle.pitch();
        let mut ids = BTreeMap::new();
        for (&(id, [u, v]), &(key, at)) in battle.coordinates.iter().zip(&battle.positions) {
            if id != key {
                return Err(Error::Format("map registration"));
            }
            ids.insert((u as usize, v as usize), (id, battle.center([u, v]), at.y));
        }
        let trees = material(
            world,
            art::image(source.texture(true)?, TextureRole::Diffuse)?,
            true,
        );
        let buildings = material(
            world,
            art::image(source.texture(false)?, TextureRole::Diffuse)?,
            false,
        );
        let mut models: BTreeMap<String, Handle<Mesh>> = BTreeMap::new();
        let mut features: BTreeMap<_, Vec<Instance>> = BTreeMap::new();
        for f in source.features()? {
            let Ok(cell) = geo.cell(f.position) else {
                continue;
            };
            let Some(&(id, center, top)) = ids.get(&cell) else {
                continue;
            };
            if !f
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                || !f.height.is_finite()
                || !f.angle.is_finite()
                || !(0.01..10.).contains(&f.scale)
            {
                return Err(Error::Format("feature transform"));
            }
            let tree = f.name.starts_with("tree_");
            let handle = match models.entry(f.name.clone()) {
                std::collections::btree_map::Entry::Occupied(e) => e.get().clone(),
                std::collections::btree_map::Entry::Vacant(e) => {
                    let mesh = art::mesh(source.geometry(&f)?);
                    e.insert(world.resource_mut::<Assets<Mesh>>().add(mesh))
                        .clone()
                }
            };
            let delta = (Vec2::new(f.position[0] as f32, f.position[1] as f32) - center) / pitch;
            let local = Transform::from_xyz(delta.x, f.height / pitch - top, delta.y)
                .with_scale(Vec3::splat(f.scale / pitch))
                .with_rotation(Quat::from_rotation_y(-f.angle.to_radians()));
            features.entry(id).or_default().push(Instance {
                model: handle,
                material: if tree {
                    trees.clone()
                } else {
                    buildings.clone()
                },
                local,
            });
        }
        eprintln!(
            "Scenery: {} static features, {} shared meshes",
            features.values().map(Vec::len).sum::<usize>(),
            models.len()
        );
        world.insert_resource(
            bevy::light::GlobalAmbientLight {
                color: Color::srgb(0.76, 0.86, 1.),
                brightness: 1500.,
                ..default()
            },
            // false,
        );
        Ok(Some(Self { features }))
    }
}

impl BoardArt for Scenery {
    fn attach(&self, commands: &mut Commands, parent: Entity, id: HexId) {
        if let Some(features) = self.features.get(&id) {
            for f in features {
                let mut child = commands.spawn((
                    ChildOf(parent),
                    Mesh3d(f.model.clone()),
                    f.local,
                    Pickable::IGNORE,
                ));
                f.material.attach(&mut child);
            }
        }
    }
}
