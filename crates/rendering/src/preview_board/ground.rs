//! One shared material per ground index, with continuous map-space UVs.
use super::*;
use crate::{
    art::{Error, image},
    scene::StaticBoard,
    texture::TextureRole,
};
use bevy::{
    asset::{AssetPath, embedded_asset, embedded_path},
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    pbr::{ExtendedMaterial, MaterialExtension},
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(super) struct WeatherSurface {
    #[texture(110, dimension = "3d")]
    #[sampler(111)]
    lut: Option<Handle<Image>>,
    #[texture(100)]
    #[sampler(101)]
    soil: Handle<Image>,
    #[texture(102)]
    noise: Handle<Image>,
    // xy scales the existing continuous map UVs, z selects snow or mud.
    #[uniform(103)]
    weather: Vec4,
}

impl crate::colorgrade::Graded for WeatherSurface {
    fn terrain_slot(&mut self) -> Option<&mut Option<Handle<Image>>> {
        Some(&mut self.lut)
    }
}

impl MaterialExtension for WeatherSurface {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("ground.wesl")).with_source("embedded"),
        )
    }
}

type WeatherMaterial = ExtendedMaterial<StandardMaterial, WeatherSurface>;

#[derive(Clone)]
pub(super) enum GroundMaterial {
    Base(crate::colorgrade::Paint),
    Weather(Handle<WeatherMaterial>),
}

fn upload(
    world: &mut World,
    texture: uoc_assets::texture::Texture,
    role: TextureRole,
) -> Result<Handle<Image>, Error> {
    let mut image = image(texture, role)?;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    Ok(world.resource_mut::<Assets<Image>>().add(image))
}

#[derive(Resource)]
pub(super) struct Ground(pub(super) BTreeMap<HexId, Patch>);
pub(super) struct Patch {
    pub(super) material: GroundMaterial,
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
// Cache both a successful upload and an absent optional noise map.
#[derive(Default)]
enum Noise {
    #[default]
    Unloaded,
    Missing,
    Ready {
        image: Handle<Image>,
        weather: Vec4,
    },
}

impl Noise {
    fn extension(
        &mut self,
        world: &mut World,
        map: &crate::scene::MapAssets,
        index: u8,
    ) -> Result<Option<WeatherSurface>, Error> {
        if matches!(self, Self::Missing) {
            return Ok(None);
        }
        let Some(dry) = map.dry_underlay(index)? else {
            return Ok(None);
        };
        if matches!(self, Self::Unloaded) {
            *self = match map.ground_noise()? {
                Some((pixels, [x, y])) => Self::Ready {
                    image: upload(world, pixels, TextureRole::Noise)?,
                    weather: Vec4::new(x, y, if map.weather() == "snow" { 1. } else { 0. }, 0.),
                },
                None => Self::Missing,
            };
        }
        let Self::Ready { image, weather } = self else {
            return Ok(None);
        };
        Ok(Some(WeatherSurface {
            lut: crate::colorgrade::terrain(world),
            soil: upload(world, dry, TextureRole::Diffuse)?,
            noise: image.clone(),
            weather: *weather,
        }))
    }
}

pub(super) fn install_ground(app: &mut App, battle: &StaticBoard) -> Result<(), Error> {
    let map = &battle.map;
    let mut noise = Noise::default();
    if matches!(map.weather(), "snow" | "mud") {
        embedded_asset!(app, "ground.wesl");
        crate::colorgrade::register::<WeatherSurface>(app);
    }
    let world = app.world_mut();
    let mut patches = BTreeMap::new();
    let mut materials: BTreeMap<u8, Option<GroundMaterial>> = BTreeMap::new();
    let scale = battle.map.ground_scale;
    for &(id, uv) in &battle.coordinates {
        if matches!(
            battle.terrain_by_hex.get(&id),
            None | Some(BoardTerrain::Sea)
        ) {
            continue;
        }
        let Some(index) = battle.map.ground_index(uv)? else {
            continue;
        };
        let material = match materials.entry(index) {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => {
                let Some(texture) = battle.map.ground_texture(index)? else {
                    e.insert(None);
                    continue;
                };
                let base = StandardMaterial {
                    base_color_texture: Some(upload(world, texture, TextureRole::Diffuse)?),
                    perceptual_roughness: 0.94,
                    ..default()
                };
                let material = match noise.extension(world, map, index)? {
                    Some(extension) => GroundMaterial::Weather(
                        world
                            .resource_mut::<Assets<WeatherMaterial>>()
                            .add(ExtendedMaterial { base, extension }),
                    ),
                    None => GroundMaterial::Base(crate::colorgrade::Paint::new(world, base, false)),
                };
                e.insert(Some(material))
            }
        };
        if let Some(handle) = material {
            patches.insert(
                id,
                Patch {
                    material: handle.clone(),
                    center_uv: battle.center(uv) * scale,
                    uv_per_unit: battle.pitch() * scale,
                },
            );
        }
    }
    world.insert_resource(Ground(patches));
    Ok(())
}
