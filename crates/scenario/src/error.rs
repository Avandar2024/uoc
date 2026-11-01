//! Scenario import errors are for *data or I/O*; do not assume incomplete source rules.
use std::{io, path::PathBuf};
use thiserror::Error;
use uoc_spatial::error::TopologyError;
#[derive(Debug, Error)]
pub enum ScenarioImportError {
    #[error("legacy scenario import is not implemented")]
    NotImplemented,
    #[error("missing scenario asset: {0}")]
    MissingAsset(String),
    #[error("unsupported scenario format: {0}")]
    UnsupportedFormat(String),
    #[error("scenario data is malformed: {reason}")]
    InvalidData { reason: &'static str },
    #[error("failed to access scenario file {path:?}: {source}")]
    Io { path: PathBuf, #[source] source: io::Error },
    #[error("scenario topology is invalid: {0}")]
    Topology(#[from] TopologyError),
}
pub type ScenarioResult<T> = Result<T, ScenarioImportError>;
