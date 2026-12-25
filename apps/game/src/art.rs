//! Application-level asset contracts. Only display tags and static map data cross them.
pub mod installed;
mod ktx;
pub mod model;
use bevy::prelude::*;
use std::{fs, path::Path};
use uoc_domain::HexId;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid installed asset format: {0}")]
    Format(&'static str),
    #[error("installed asset unavailable: {0}")]
    Io(#[from] std::io::Error),
    #[error("installed texture: {0}")]
    Image(#[from] image::ImageError),
    #[error("installed KTX2 material map {path}")]
    Ktx {
        path: std::path::PathBuf,
        #[source]
        source: ktx::TextureError,
    },
    #[error("installed asset metadata: {0}")]
    Yaml(#[from] serde_yaml_ng::Error),
    #[error("installed model archive: {0}")]
    Archive(#[from] zip::result::ZipError),
    #[error("installed ground data: {0}")]
    Ground(#[from] uoc_numerics::terrain_raster::TerrainRasterError),
}

// Legacy metadata still names DDS files. Prefer converted siblings, and
// never hide corrupt KTX2 data by silently loading an older texture.
pub(crate) fn texture_path(path: &Path) -> Result<std::path::PathBuf, Error> {
    let converted = path.with_extension("ktx2");
    Ok(if converted.try_exists()? {
        converted
    } else {
        path.to_owned()
    })
}

pub(crate) fn diffuse(path: &Path) -> Result<Image, Error> {
    texture(path, uoc_rendering::texture::TextureRole::Diffuse)
}

fn texture(path: &Path, role: uoc_rendering::texture::TextureRole) -> Result<Image, Error> {
    if path.extension().is_some_and(|ext| ext == "ktx2") {
        return ktx::decode(&fs::read(path)?, role).map_err(|source| Error::Ktx {
            path: path.to_owned(),
            source,
        });
    }
    Ok(Image::from_dynamic(
        image::open(path)?,
        matches!(role, uoc_rendering::texture::TextureRole::Diffuse),
        default(),
    ))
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
