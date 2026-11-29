#![forbid(unsafe_code)]
//! Trusted, offline, local persistence. No Bevy World, UI observation or AI state here.
//!
//! Boundary: SimulationSession -> private CommittedCheckpoint / Transition -> codec ->
//! repository. Restoring always re-enters Simulation validation; decoded bytes are NEVER
//! treated as an authoritative GameState by this crate.
//!
//! Storage schemas and format metadata exist. **Gameplay state codecs, action codecs,
//! transactional append and replay are deliberately unimplemented** until game rules
//! and stable wire tags have been verified against the original game.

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
