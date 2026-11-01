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

pub use codec::{CborZstdSnapshotCodec, CborActionCodec, JournalCodec, SnapshotCodec};
pub use error::{PersistenceError, PersistenceResult};
pub use integrity::{Digest, hash_bytes, chain_hash, verify_hash};
pub use model::{SaveId, SaveManifest, SnapshotMeta, JournalMeta, EncodedSnapshot, EncodedJournalEntry,
    SaveFormat, DB_SCHEMA_VERSION, SNAPSHOT_FORMAT_VERSION, JOURNAL_FORMAT_VERSION};
pub use store::{SaveRepository, SqliteSaveRepository, CommitReceipt, LoadedSave};
