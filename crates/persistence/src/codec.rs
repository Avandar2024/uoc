//! Journal mappings and bounded compression of sealed authority payloads.
//! Do not serialize GameState directly: its layout is internal and version-unstable.
use crate::integrity::Digest;
use crate::model::{EncodedJournalEntry, EncodedSnapshot};
use crate::{PersistenceError, PersistenceResult};
use uoc_simulation::{CommittedCheckpoint, Transition};

#[derive(Clone, PartialEq, Eq)]
pub struct RestoreImage {
    format_version: u32,
    revision: u64,
    bytes: Vec<u8>,
}
impl std::fmt::Debug for RestoreImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RestoreImage")
            .field("revision", &self.revision)
            .field("payload_len", &self.bytes.len())
            .finish_non_exhaustive()
    }
}
impl RestoreImage {
    pub fn format_version(&self) -> u32 {
        self.format_version
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

pub trait SnapshotCodec: Send + Sync {
    fn encode(&self, checkpoint: &CommittedCheckpoint) -> PersistenceResult<EncodedSnapshot>;
    fn decode(&self, snapshot: &EncodedSnapshot) -> PersistenceResult<RestoreImage>;
}

pub trait JournalCodec: Send + Sync {
    /// Explicit action tags only. Unresolved debug payloads are rejected.
    fn encode_transition(
        &self,
        transition: &Transition,
        previous_digest: Digest,
    ) -> PersistenceResult<EncodedJournalEntry>;
}

/// CBOR for a versioned, inspectable schema, zstd for compact snapshots.
#[derive(Clone, Debug)]
pub struct CborZstdSnapshotCodec {
    pub max_uncompressed_bytes: u64,
    pub compression_level: i32,
}
impl Default for CborZstdSnapshotCodec {
    fn default() -> Self {
        Self {
            max_uncompressed_bytes: 256 * 1024 * 1024,
            compression_level: 3,
        }
    }
}
mod snapshot;

#[derive(Clone, Debug, Default)]
pub struct CborActionCodec;
mod journal;
