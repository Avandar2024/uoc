//! Trusted Runtime save adapter. This is feature-gated until the codecs and worker exist.
//! Do not expose raw persistence details or any checkpoint bytes to Bevy UI.
use uoc_persistence::worker::{SaveReply, SaveRequestId, SaveWorkerHandle};
use uoc_persistence::{PersistenceError, PersistenceResult};
use uoc_simulation::{SimulationSession, Transition};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PublicSaveStatus {
    Queued,
    Writing,
    Saved { revision: u64 },
    Failed,
}

/// Not a public Bevy Resource. The trusted Runtime constructs and owns it.
pub(crate) struct TrustedSaveCoordinator {
    worker: SaveWorkerHandle,
}
impl TrustedSaveCoordinator {
    pub(crate) fn new(worker: SaveWorkerHandle) -> Self {
        Self { worker }
    }
    /// Must only be called after a successful authoritative commit. Can eventually
    /// checkpoint using `session.export_checkpoint()`, never by reading its GameState.
    pub(crate) fn enqueue_committed(
        &self,
        _transition: &Transition,
        _session: &SimulationSession,
    ) -> PersistenceResult<SaveRequestId> {
        Err(PersistenceError::NotImplemented(
            "committed transition -> save job",
        ))
    }
    /// Reduce raw save errors to an unprivileged status. Keep full chain in trusted logs.
    pub(crate) fn sanitize_reply(reply: &SaveReply) -> PublicSaveStatus {
        match reply {
            SaveReply::Created { .. } => PublicSaveStatus::Queued,
            SaveReply::Committed { receipt, .. } => PublicSaveStatus::Saved {
                revision: receipt.durable_head_revision,
            },
            SaveReply::Loaded { .. } => PublicSaveStatus::Queued,
            SaveReply::Failed { .. } => PublicSaveStatus::Failed,
        }
    }
    pub(crate) fn poll(&self) -> PersistenceResult<Option<SaveReply>> {
        self.worker.try_recv()
    }
}
