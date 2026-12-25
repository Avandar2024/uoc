//! GPU conversion and presentation contracts for installed art.
use bevy::{
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use uoc_assets::{
    model::Geometry,
    texture::{Texture, TextureRole},
};
use uoc_domain::HexId;
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Asset(#[from] uoc_assets::Error),
    #[error(transparent)]
    Pixels(#[from] crate::texture::InvalidMipChain),
    #[error("invalid display asset: {0}")]
    Format(&'static str),
}
pub(crate) fn mesh(data: Geometry) -> Mesh {
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, data.positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, data.normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, data.uv);
    if let Some(indices) = data.indices {
        mesh.insert_indices(Indices::U16(indices));
    }
    mesh
}
pub(crate) fn image(t: Texture, role: TextureRole) -> Result<Image, Error> {
    Ok(crate::texture::material_rgba(
        role, t.width, t.height, t.levels, t.rgba,
    )?)
}
/// A source decodes CPU assets. None means this tag is unsupported. Invalid
/// assets return an error, so corruption cannot silently choose different art.
pub trait FigureSource {
    fn load(&self, tag: &str) -> Result<Option<FigureAsset>, Error>;
}

pub struct FigureAsset {
    pub name: String,
    pub mesh: Mesh,
    pub material: StandardMaterial,
    pub diffuse: Option<Image>,
    pub normal_specular: Option<Image>,
    /// Ground-relative transforms, one per instance in the formation.
    pub poses: Vec<Transform>,
}

/// Installed before startup. Terrain geometry and visibility remain board-owned.
pub trait BoardArt: Send + Sync + 'static {
    fn attach(&self, commands: &mut Commands, parent: Entity, id: HexId);
}

#[derive(Resource)]
pub struct BoardSkin(pub Box<dyn BoardArt>);

pub use uoc_assets::catalog::Installed;
impl FigureSource for Installed {
    fn load(&self, tag: &str) -> Result<Option<FigureAsset>, Error> {
        let Some(p) = self.figure(tag)? else {
            return Ok(None);
        };
        let mut parts = p.parts.into_iter().map(mesh);
        let mut mesh = parts.next().ok_or(Error::Format("empty model"))?;
        for part in parts {
            mesh.merge(&part)
                .map_err(|_| Error::Format("incompatible model parts"))?;
        }
        let normal_specular = p
            .normal_specular
            .map(|t| image(t, TextureRole::NormalSpecular))
            .transpose()?;
        if normal_specular.is_some() {
            mesh.generate_tangents()
                .map_err(|_| Error::Format("unit tangent basis"))?;
        }
        let image = image(p.diffuse, TextureRole::Diffuse)?;
        let (foot, spacing, pitch, name) = (p.foot, p.spacing, p.pitch, p.name);
        // Source: common/decompiled_unit_object.py:30–37,97–105. Static
        // diagnostic facing only; the observation does not publish heading.

        let groups: &[(f32, f32)] = if foot {
            &[(0., 0.), (120., -20.), (240., 20.)]
        } else {
            &[(0., 0.)]
        };

        let yaw = -0.78f32;
        let poses = groups
            .iter()
            .map(|&(angle, facing)| {
                let a = yaw + angle.to_radians();
                let off = if foot {
                    Vec3::new(a.sin(), 0., a.cos()) * spacing
                } else {
                    Vec3::ZERO
                };
                Transform::from_translation((off + Vec3::from(p.offset)) / pitch)
                    .with_rotation(Quat::from_rotation_y(
                        yaw + (p.rotation + facing).to_radians(),
                    ))
                    .with_scale(Vec3::splat(p.scale / pitch))
            })
            .collect();
        Ok(Some(FigureAsset {
            name,
            mesh,
            diffuse: Some(image),
            normal_specular,
            material: StandardMaterial {
                perceptual_roughness: 0.78,
                ..default()
            },
            poses,
        }))
    }
}
