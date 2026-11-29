//! Async-to-ECS boundary using bounded queues; API only, worker deliberately not started.
//! SQLite connections belong to the worker thread. Game UI must never block on disk I/O.
use crate::model::{EncodedJournalEntry, EncodedSnapshot, SaveId, SaveManifest};
use crate::store::{CommitReceipt, LoadedSave};
use crate::{PersistenceError, PersistenceResult};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SaveRequestId(pub u64);

/// A prepared append contains a committed transition's already-encoded action.
/// No raw UI command is accepted by the persistence writer.
#[derive(Debug)]
pub struct PreparedAppend {
    pub save_id: SaveId,
    pub expected_head: u64,
    pub entry: EncodedJournalEntry,
    pub optional_checkpoint: Option<EncodedSnapshot>,
}

#[derive(Debug)]
pub enum SaveJob {
    Create {
        id: SaveRequestId,
        manifest: SaveManifest,
        initial: EncodedSnapshot,
    },
    Append {
        id: SaveRequestId,
        request: PreparedAppend,
    },
    Load {
        id: SaveRequestId,
        save_id: SaveId,
    },
}

#[derive(Debug)]
pub enum SaveReply {
    Created {
        id: SaveRequestId,
    },
    Committed {
        id: SaveRequestId,
        receipt: CommitReceipt,
    },
    Loaded {
        id: SaveRequestId,
        save: LoadedSave,
    },
    Failed {
        id: SaveRequestId,
        error: PersistenceError,
    },
}

pub struct SaveWorkerHandle {
    _private: (),
}
impl SaveWorkerHandle {
    /// Intended implementation: std::sync::mpsc::sync_channel with backpressure,
    /// worker-owned rusqlite Connection, explicit shutdown and status polling.
    pub fn spawn(_sqlite_path: &Path, _queue_capacity: usize) -> PersistenceResult<Self> {
        Err(PersistenceError::NotImplemented(
            "bounded persistence worker",
        ))
    }
    pub fn submit(&self, _job: SaveJob) -> PersistenceResult<()> {
        Err(PersistenceError::NotImplemented(
            "nonblocking save-job enqueue",
        ))
    }
    pub fn try_recv(&self) -> PersistenceResult<Option<SaveReply>> {
        Err(PersistenceError::NotImplemented("save completion polling"))
    }
}
