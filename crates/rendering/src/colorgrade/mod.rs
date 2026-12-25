//! Shared, non-sRGB 3D lookup tables. Only projected objects receive materials.
use bevy::{
    asset::{AssetPath, RenderAssetUsages, embedded_asset, embedded_path},
    ecs::system::EntityCommands,
    image::{ImageSampler, ImageSamplerDescriptor},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::{ShaderRef, load_shader_library},
};
use uoc_assets::colorgrade::{Grades, Lut};

fn volume(lut: Lut) -> Image {
    let [width, height, depth_or_array_layers] = lut.size;
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers,
        },
        TextureDimension::D3,
        lut.rgba,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
    image
}

#[derive(Resource, Default)]
struct Tables {
    terrain: Option<Handle<Image>>,
    units: Option<Handle<Image>>,
    fog: Option<Handle<Image>>,
    outside: Option<Handle<Image>>,
}

pub(crate) fn install(
    app: &mut App,
    map: &crate::scene::MapAssets,
    environment: &str,
) -> Result<(), uoc_assets::Error> {
    let mut tables = Tables::default();
    if let Some(Grades {
        terrain,
        units,
        tables: decoded,
    }) = Grades::load(map.root(), environment)?
    {
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        for (name, lut) in decoded {
            let id = images.add(volume(lut));
            if name == terrain {
                tables.terrain = Some(id.clone());
            }
            if name == units {
                tables.units = Some(id.clone());
            }
            if name == "cg_fow" {
                tables.fog = Some(id.clone());
            }
            if name == "cg_unplayable" {
                tables.outside = Some(id);
            }
        }
    }
    load_shader_library!(app, "lut.wesl");
    embedded_asset!(app, "surface.wesl");
    app.insert_resource(tables);
    register::<Surface>(app);
    Ok(())
}

pub(crate) fn terrain(world: &World) -> Option<Handle<Image>> {
    world.get_resource::<Tables>()?.terrain.clone()
}

pub(crate) trait Graded: MaterialExtension {
    fn terrain_slot(&mut self) -> Option<&mut Option<Handle<Image>>>;
}

pub(crate) fn register<E: Graded>(app: &mut App)
where
    MaterialPlugin<ExtendedMaterial<StandardMaterial, E>>: Plugin,
{
    app.add_plugins(MaterialPlugin::<ExtendedMaterial<StandardMaterial, E>>::default())
        .add_systems(Update, preview::<E>);
}

// Audition alternative terrain grades on already-visible meshes only. No fog
// geometry or ownership information is requested or inferred by this system.
fn preview<E: Graded>(
    keys: Res<ButtonInput<KeyCode>>,
    tables: Res<Tables>,
    mut materials: ResMut<Assets<ExtendedMaterial<StandardMaterial, E>>>,
) {
    let [fog, outside] = [KeyCode::F6, KeyCode::F7];
    if ![fog, outside]
        .into_iter()
        .any(|key| keys.just_pressed(key) || keys.just_released(key))
    {
        return;
    }
    let selected = if keys.pressed(outside) {
        tables.outside.as_ref()
    } else if keys.pressed(fog) {
        tables.fog.as_ref()
    } else {
        None
    };
    let table = selected.or(tables.terrain.as_ref());
    for (_, material) in materials.iter_mut() {
        if let Some(slot) = material.extension.terrain_slot() {
            *slot = table.cloned();
        }
    }
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(crate) struct Surface {
    #[texture(110, dimension = "3d")]
    #[sampler(111)]
    lut: Option<Handle<Image>>,
    unit: bool,
}
impl Graded for Surface {
    fn terrain_slot(&mut self) -> Option<&mut Option<Handle<Image>>> {
        if self.unit { None } else { Some(&mut self.lut) }
    }
}
impl MaterialExtension for Surface {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("surface.wesl")).with_source("embedded"),
        )
    }
}
type Material = ExtendedMaterial<StandardMaterial, Surface>;

#[derive(Clone)]
pub(crate) enum Paint {
    Plain(Handle<StandardMaterial>),
    Graded(Handle<Material>),
}
impl Paint {
    pub(crate) fn new(world: &mut World, base: StandardMaterial, unit: bool) -> Self {
        let lut = world.get_resource::<Tables>().and_then(|t| {
            if unit {
                t.units.clone()
            } else {
                t.terrain.clone()
            }
        });
        if lut.is_none() {
            return Self::Plain(world.resource_mut::<Assets<StandardMaterial>>().add(base));
        }
        Self::Graded(
            world
                .resource_mut::<Assets<Material>>()
                .add(ExtendedMaterial {
                    base,
                    extension: Surface { lut, unit },
                }),
        )
    }

    pub(crate) fn attach(&self, entity: &mut EntityCommands) {
        match self {
            Self::Plain(handle) => {
                entity.insert(MeshMaterial3d(handle.clone()));
            }
            Self::Graded(handle) => {
                entity.insert(MeshMaterial3d(handle.clone()));
            }
        }
    }
}
