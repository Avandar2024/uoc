//! Display and asset errors; never include privileged rule state.
use thiserror::Error;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum TerrainError {
    #[error("terrain mesh construction is not implemented")]
    NotImplemented,
    #[error("invalid tile layout")]
    InvalidTileLayout,
    #[error("invalid terrain normals")]
    InvalidNormals,
    #[error("non-finite terrain height sample")]
    NonFiniteSample,
}
#[derive(Debug, Error)]
pub enum RenderingError {
    #[error("terrain renderer failed: {0}")]
    Terrain(#[from] TerrainError),
    #[error("render asset unavailable: {kind}")]
    AssetUnavailable { kind: &'static str },
    #[error("render projection is not initialized")]
    MissingProjection,
    #[error("the render layout contains a duplicate hex")]
    DuplicateHex,
    #[error("the render layout contains non-finite coordinates")]
    NonFinitePosition,
    #[error("rendering feature is not implemented")]
    NotImplemented,
}
pub type RenderingResult<T> = Result<T, RenderingError>;
pub type TerrainResult<T> = Result<T, TerrainError>;
