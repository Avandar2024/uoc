//! Static ground art. Visibility and mesh lifetime belong to the board.
use super::*;
use crate::art::{Error, diffuse, texture_path};
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use serde::Deserialize;
use std::{fs, path::Path};
use uoc_numerics::terrain_raster::GroundRaster;
use uoc_runtime::BattlePreview;

#[derive(Deserialize)]
struct Map {
    hexmap: Grid,
    tile_size: f32,
}

#[derive(Deserialize)]
struct Grid {
    size: [usize; 2],
    radius: f32,
}

#[derive(Deserialize)]
struct Constants {
    terrain: Catalog,
    tile: Tile,
}

#[derive(Deserialize)]
struct Catalog {
    ground_types: Vec<String>,
    weather_types: Vec<String>,
}

#[derive(Deserialize)]
struct Tile {
    ground_color_map_scale: f32,
}

#[derive(Resource)]
pub(super) struct Ground(pub(super) BTreeMap<HexId, Patch>);

pub(super) struct Patch {
    pub(super) material: Handle<StandardMaterial>,
    center_uv: Vec2,
    uv_per_unit: f32,
}

impl Patch {
    pub(super) fn map_uv(&self, mesh: &mut Mesh) {
        if let Some(vertices) = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|v| v.as_float3())
        {
            let uv = vertices
                .iter()
                .map(|p| (self.center_uv + Vec2::new(p[0], p[2]) * self.uv_per_unit).to_array())
                .collect::<Vec<_>>();
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        }
    }
}

// decompiled_world_view.py:38–59 and tools/prep/decompiled_ground.py:39–58.
// The numeric suffix is a mip level. Some surfaces have no weather qualifier.
fn load_material(
    world: &mut World,
    directory: &Path,
    name: &str,
    weather: &str,
) -> Result<Option<Handle<StandardMaterial>>, Error> {
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(Error::Format("ground material name"));
    }
    for stem in [format!("{name}_{weather}"), name.to_owned()] {
        let path = texture_path(&directory.join(format!("{stem}_d_00.dds")))?;
        if !path.try_exists()? {
            continue;
        }
        let mut image = diffuse(&path)?;
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            ..ImageSamplerDescriptor::linear()
        });
        let handle = world.resource_mut::<Assets<Image>>().add(image);
        let material = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color_texture: Some(handle),
                perceptual_roughness: 0.94,
                ..default()
            });
        return Ok(Some(material));
    }
    warn!("No local ground texture for {name} ({weather}), using terrain palette");
    Ok(None)
}

pub fn install_ground(world: &mut World, battle: &BattlePreview) -> Result<(), Error> {
    let root = &battle.map_root;
    let archive = root.join("game_data/ground.npz");
    if !archive.try_exists()? {
        return Ok(());
    }
    let base = root.join("../../..");
    let map: Map = serde_yaml_ng::from_str(&fs::read_to_string(root.join("map.yml"))?)?;
    let config: Constants =
        serde_yaml_ng::from_str(&fs::read_to_string(base.join("config/constants.yml"))?)?;
    let weather = battle.ground_weather;
    if !config.terrain.weather_types.iter().any(|w| w == weather) {
        return Err(Error::Format("unknown ground weather"));
    }
    let grid = map.hexmap;
    let raster = GroundRaster::read_npz(fs::File::open(archive)?, grid.size)?;
    let radius = grid.radius;
    let pitch = radius * 3f32.sqrt();
    let scale = config.tile.ground_color_map_scale / map.tile_size;
    if !pitch.is_finite() || pitch <= 0. || !scale.is_finite() || scale <= 0. {
        return Err(Error::Format("ground texture scale"));
    }
    let directory = base.join("assets/textures/ground_d");
    let mut materials = BTreeMap::new();
    let mut patches = BTreeMap::new();
    for &(id, [u, v]) in &battle.coordinates {
        match battle.terrain_by_hex.get(&id) {
            None | Some(BoardTerrain::Sea) => continue,
            _ => {}
        }
        let index = raster.index_at(u as usize, v as usize)?;
        let name = config
            .terrain
            .ground_types
            .get(usize::from(index))
            .ok_or(Error::Format("ground material index"))?;
        let material = match materials.entry(index) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(load_material(world, &directory, name, weather)?)
            }
        };
        let Some(material) = material.as_ref() else {
            continue;
        };
        // Same explicit map coordinates and row pitch as Relief::load.
        let center = Vec2::new(
            radius * (0.5 + 1.5 * u as f32),
            pitch * (v as f32 + 0.5 * (u & 1) as f32),
        );
        patches.insert(
            id,
            Patch {
                material: material.clone(),
                center_uv: center * scale,
                uv_per_unit: pitch * scale,
            },
        );
    }
    world.insert_resource(Ground(patches));
    Ok(())
}
