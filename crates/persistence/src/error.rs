//! Save failures must not be collapsed into gameplay rule rejection or shown verbatim to players.
use std::{io, path::PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PersistenceError {
    #[error("save worker queue is full")]
    Backpressure,
    #[error("save worker stopped")]
    WorkerStopped,
    #[error("invalid save queue capacity")]
    InvalidCapacity,
    #[error("persistence feature is not implemented: {0}")]
    NotImplemented(&'static str),
    #[error("invalid save slot identifier")]
    InvalidId,
    #[error("invalid or truncated save data")]
    InvalidFormat,
    #[error("unsupported {kind} format version {found} (current {current})")]
    UnsupportedVersion {
        kind: &'static str,
        found: u32,
        current: u32,
    },
    #[error("save is incompatible with this scenario or ruleset")]
    IncompatibleRuleset,
    #[error("snapshot or journal digest mismatch")]
    IntegrityMismatch,
    #[error("save head revision mismatch: expected {expected}, found {found}")]
    RevisionConflict { expected: u64, found: u64 },
    #[error("journal has a gap or duplicate at revision {revision}")]
    JournalSequence { revision: u64 },
    #[error("replay diverged at revision {revision}")]
    ReplayDivergence { revision: u64 },
    #[error("payload exceeds configured size limit ({limit_bytes} bytes)")]
    SizeLimit { limit_bytes: u64 },
    #[error("save I/O error for {path:?}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("save database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("save codec failed: {source}")]
    Codec {
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    #[error("simulation restore or replay failed: {0}")]
    Simulation(#[from] uoc_simulation::SimulationError),
}
pub type PersistenceResult<T> = Result<T, PersistenceError>;
