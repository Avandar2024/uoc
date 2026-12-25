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
        source: crate::texture::TextureError,
    },
    #[error("installed asset metadata: {0}")]
    Yaml(#[from] serde_yaml_ng::Error),
    #[error("installed model archive: {0}")]
    Archive(#[from] zip::result::ZipError),
    #[error("invalid installed heights: {0}")]
    Height(#[from] uoc_numerics::legacy_height::HeightError),
    #[error("invalid points reference in lines/{layer}.yml at entry {entry}")]
    LineReference { layer: &'static str, entry: usize },
    #[error("installed map line lines/{layer}/{stem}.npy: {source}")]
    Vector {
        layer: &'static str,
        stem: String,
        #[source]
        source: uoc_numerics::vector_raster::VectorRasterError,
    },
    #[error("installed ground data: {0}")]
    Ground(#[from] uoc_numerics::terrain_raster::TerrainRasterError),
}
