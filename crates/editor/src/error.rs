//! Editor problems belong to authoring time, not to live game execution.
use std::{io, path::PathBuf};
use thiserror::Error;
#[derive(Debug, Error)]
pub enum EditorError {
    #[error("editor data invalid: {reason}")]
    InvalidDocument { reason: &'static str },
    #[error("editor operation is not implemented")]
    NotImplemented,
    #[error("failed to save authoring file {path:?}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("scenario import error: {0}")]
    Scenario(#[from] uoc_scenario::ScenarioImportError),
    #[error("spatial data error: {0}")]
    Spatial(#[from] uoc_spatial::SpatialError),
}
pub type EditorResult<T> = Result<T, EditorError>;
