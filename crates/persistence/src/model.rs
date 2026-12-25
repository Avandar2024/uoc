//! Stable envelope DTOs; these are NOT direct serde derives on GameState/GameAction.
use crate::{PersistenceError, PersistenceResult};
use serde::{Deserialize, Deserializer, Serialize};
use std::fmt;

/// SQL schema has a real version; snapshot v1 anchors revision-zero replay only.
pub const DB_SCHEMA_VERSION: u32 = 1;
pub const SNAPSHOT_FORMAT_VERSION: u32 = 1;
pub const JOURNAL_FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct SaveId(String);
impl SaveId {
    pub fn parse(id: impl Into<String>) -> PersistenceResult<Self> {
        let id = id.into();
        if id.is_empty()
            || id.len() > 96
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err(PersistenceError::InvalidId);
        }
        Ok(Self(id))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl<'de> Deserialize<'de> for SaveId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Self::parse(value).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveFormat {
    pub database: u32,
    pub snapshot: u32,
    pub journal: u32,
}
impl Default for SaveFormat {
    fn default() -> Self {
        Self {
            database: DB_SCHEMA_VERSION,
            snapshot: SNAPSHOT_FORMAT_VERSION,
            journal: JOURNAL_FORMAT_VERSION,
        }
    }
}

/// Metadata persisted without exposing hidden in-game state to view-layer crates.
/// `ruleset_digest` must identify exact rule semantics, not merely the executable version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveManifest {
    pub save_id: SaveId,
    pub scenario_id: u32,
    pub scenario_digest: [u8; 32],
    pub ruleset_digest: [u8; 32],
    pub format: SaveFormat,
    pub head_revision: u64,
    pub head_digest: [u8; 32],
    pub latest_checkpoint_revision: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotMeta {
    pub revision: u64,
    pub format_version: u32,
    pub uncompressed_len: u64,
    pub payload_digest: [u8; 32],
    pub journal_head_digest: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JournalMeta {
    pub expected_revision: u64,
    pub committed_revision: u64,
    pub format_version: u32,
    pub previous_digest: [u8; 32],
    pub record_digest: [u8; 32],
}

/// Only the codec creates these records. No general-purpose `Vec<u8>` bypass.
#[derive(Clone, PartialEq, Eq)]
pub struct EncodedSnapshot {
    pub(crate) meta: SnapshotMeta,
    pub(crate) compressed_bytes: Vec<u8>,
}
impl fmt::Debug for EncodedSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EncodedSnapshot")
            .field("revision", &self.meta.revision)
            .field("compressed_len", &self.compressed_bytes.len())
            .finish_non_exhaustive()
    }
}
impl EncodedSnapshot {
    pub fn metadata(&self) -> &SnapshotMeta {
        &self.meta
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct EncodedJournalEntry {
    pub(crate) meta: JournalMeta,
    pub(crate) encoded_action: Vec<u8>,
}
impl fmt::Debug for EncodedJournalEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EncodedJournalEntry")
            .field("revision", &self.meta.committed_revision)
            .field("encoded_len", &self.encoded_action.len())
            .finish_non_exhaustive()
    }
}
impl EncodedJournalEntry {
    pub fn metadata(&self) -> &JournalMeta {
        &self.meta
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_bad_save_ids() {
        assert!(SaveId::parse("../bad").is_err());
        assert!(SaveId::parse("").is_err());
        assert!(SaveId::parse("slot_001").is_ok());
    }
    #[test]
    fn metadata_cbor_roundtrip() {
        let manifest = SaveManifest {
            save_id: SaveId::parse("local-1").unwrap(),
            scenario_id: 7,
            scenario_digest: [1; 32],
            ruleset_digest: [2; 32],
            format: SaveFormat::default(),
            head_revision: 0,
            head_digest: [0; 32],
            latest_checkpoint_revision: None,
        };
        let mut bytes = Vec::new();
        ciborium::into_writer(&manifest, &mut bytes).unwrap();
        let decoded: SaveManifest = ciborium::from_reader(bytes.as_slice()).unwrap();
        assert_eq!(manifest, decoded);
        let mut wrong = Vec::new();
        ciborium::into_writer(&"../forged", &mut wrong).unwrap();
        assert!(ciborium::from_reader::<SaveId, _>(wrong.as_slice()).is_err());
    }
    #[test]
    fn secret_payloads_are_not_debug_printed() {
        let snapshot = EncodedSnapshot {
            meta: SnapshotMeta {
                revision: 1,
                format_version: 0,
                uncompressed_len: 6,
                payload_digest: [1; 32],
                journal_head_digest: [2; 32],
            },
            compressed_bytes: b"secret".to_vec(),
        };
        assert!(!format!("{snapshot:?}").contains("secret"));
    }
}
