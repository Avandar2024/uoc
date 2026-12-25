#![forbid(unsafe_code)]
//! Trusted, offline, local persistence. No Bevy World, UI observation or AI state here.
//!
//! Boundary: SimulationSession -> private CommittedCheckpoint / Transition -> codec ->
//! repository. Restoring always re-enters Simulation validation; decoded bytes are NEVER
//! treated as an authoritative GameState by this crate.
//!
//! Journal v1 and snapshot compression are available. Full save/restore
//! remains disabled until Simulation registers its sealed checkpoint schema.

pub mod codec;
pub mod error;
pub mod integrity;
pub mod model;
pub mod replay;
pub mod store;
pub mod worker;

pub use codec::{CborActionCodec, CborZstdSnapshotCodec, JournalCodec, SnapshotCodec};
pub use error::{PersistenceError, PersistenceResult};
pub use integrity::{Digest, chain_hash, hash_bytes, verify_hash};
pub use model::{
    DB_SCHEMA_VERSION, EncodedJournalEntry, EncodedSnapshot, JOURNAL_FORMAT_VERSION, JournalMeta,
    SNAPSHOT_FORMAT_VERSION, SaveFormat, SaveId, SaveManifest, SnapshotMeta,
};
pub use store::{CommitReceipt, LoadedSave, SaveRepository, SqliteSaveRepository};
