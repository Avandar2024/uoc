//! Upload the installed wave maps once per board for rivers and open water.
use crate::{
    art::{self, Error},
    scene::StaticBoard,
    texture::TextureRole,
};
use bevy::{
    asset::{AssetPath, embedded_asset, embedded_path},
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

pub(super) struct Waves {
    pub normals: [Handle<Image>; 2],
    pub flows: [Vec4; 2],
}

impl Waves {
    pub(super) fn load(world: &mut World, board: &StaticBoard) -> Result<Option<Self>, Error> {
        let Some(layers) = board.map.water_layers()? else {
            return Ok(None);
        };
        let flows = layers.each_ref().map(|layer| {
            let [u, v] = layer.velocity;
            Vec4::new(u, v, layer.scale_per_pitch, 0.)
        });
        let mut images = world.resource_mut::<Assets<Image>>();
        let [first, second] = layers.map(|layer| {
            let mut image = art::image(layer.normal, TextureRole::NormalSpecular)?;
            image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                ..ImageSamplerDescriptor::linear()
            });
            Ok::<_, Error>(images.add(image))
        });
        Ok(Some(Self {
            normals: [first?, second?],
            flows,
        }))
    }
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(super) struct SeaSurface {
    #[texture(110, dimension = "3d")]
    #[sampler(111)]
    lut: Option<Handle<Image>>,
    #[texture(100)]
    #[sampler(101)]
    first_normal: Handle<Image>,
    #[texture(102)]
    second_normal: Handle<Image>,
    #[uniform(103)]
    first_flow: Vec4,
    #[uniform(104)]
    second_flow: Vec4,
    #[uniform(105)]
    water_level: f32,
}

impl crate::colorgrade::Graded for SeaSurface {
    fn terrain_slot(&mut self) -> Option<&mut Option<Handle<Image>>> {
        Some(&mut self.lut)
    }
}

impl MaterialExtension for SeaSurface {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("sea.wesl")).with_source("embedded"),
        )
    }
}

type SeaMaterial = ExtendedMaterial<StandardMaterial, SeaSurface>;

#[derive(Resource)]
pub(super) struct Sea(pub(super) Handle<SeaMaterial>);

pub(super) fn install(app: &mut App, waves: &Waves, water_level: f32) {
    embedded_asset!(app, "sea.wesl");
    crate::colorgrade::register::<SeaSurface>(app);
    let [first_normal, second_normal] = waves.normals.clone();
    let [first_flow, second_flow] = waves.flows;
    let lut = crate::colorgrade::terrain(app.world());
    let material = app
        .world_mut()
        .resource_mut::<Assets<SeaMaterial>>()
        .add(ExtendedMaterial {
            base: StandardMaterial {
                base_color: Color::srgb(0.115, 0.31, 0.405),
                perceptual_roughness: 0.28,
                reflectance: 0.35,
                ..default()
            },
            extension: SeaSurface {
                lut,
                first_normal,
                second_normal,
                first_flow,
                second_flow,
                water_level,
            },
        });
    app.insert_resource(Sea(material));
}
