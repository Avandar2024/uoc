//! Bounded local save worker. Both jobs and completion replies are backpressured.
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
        /// Keep the full load payload out of the queue slots for write receipts.
        save: Box<LoadedSave>,
    },
    Failed {
        id: SaveRequestId,
        error: PersistenceError,
    },
}

use crate::{SaveRepository, SqliteSaveRepository};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread::JoinHandle;

pub struct SaveWorkerHandle {
    jobs: SyncSender<SaveJob>,
    replies: Receiver<SaveReply>,
    worker: JoinHandle<()>,
}

fn execute(repo: &mut SqliteSaveRepository, job: SaveJob) -> SaveReply {
    let (id, result) = match job {
        SaveJob::Create {
            id,
            manifest,
            initial,
        } => (
            id,
            repo.create_slot(&manifest, &initial)
                .map(|()| SaveReply::Created { id }),
        ),
        SaveJob::Append { id, request: r } => (
            id,
            repo.append_committed(
                &r.save_id,
                r.expected_head,
                &r.entry,
                r.optional_checkpoint.as_ref(),
            )
            .map(|receipt| SaveReply::Committed { id, receipt }),
        ),
        SaveJob::Load { id, save_id } => (
            id,
            repo.load_untrusted(&save_id).map(|save| SaveReply::Loaded {
                id,
                save: Box::new(save),
            }),
        ),
    };
    result.unwrap_or_else(|error| SaveReply::Failed { id, error })
}

impl SaveWorkerHandle {
    /// Blocking wait for a trusted terminal host with one outstanding request.
    pub fn wait_reply(&self) -> PersistenceResult<SaveReply> {
        self.replies
            .recv()
            .map_err(|_| PersistenceError::WorkerStopped)
    }
    pub fn spawn(path: &Path, capacity: usize) -> PersistenceResult<Self> {
        if !(1..=1024).contains(&capacity) {
            return Err(PersistenceError::InvalidCapacity);
        }
        let (jobs, rx) = mpsc::sync_channel(capacity);
        let (tx, replies) = mpsc::sync_channel(capacity);
        let (ready, start) = mpsc::sync_channel(1);
        let file = path.to_owned();
        let worker = std::thread::Builder::new()
            .name("uoc-save".into())
            .spawn(move || {
                let mut repo = match SqliteSaveRepository::open(&file) {
                    Ok(repo) => repo,
                    Err(error) => {
                        let _ = ready.send(Err(error));
                        return;
                    }
                };
                if ready.send(Ok(())).is_err() {
                    return;
                }
                for job in rx {
                    // Finish accepted writes even if the owner has dropped its reply channel.
                    let _ = tx.send(execute(&mut repo, job));
                }
            })
            .map_err(|source| PersistenceError::Io {
                path: path.to_owned(),
                source,
            })?;
        start
            .recv()
            .map_err(|_| PersistenceError::WorkerStopped)??;
        Ok(Self {
            jobs,
            replies,
            worker,
        })
    }

    /// A failed submission returns the complete job for explicit retry.
    pub fn submit(&self, job: SaveJob) -> Result<(), (PersistenceError, Box<SaveJob>)> {
        self.jobs.try_send(job).map_err(|err| match err {
            mpsc::TrySendError::Full(job) => (PersistenceError::Backpressure, Box::new(job)),
            mpsc::TrySendError::Disconnected(job) => {
                (PersistenceError::WorkerStopped, Box::new(job))
            }
        })
    }
    pub fn try_recv(&self) -> PersistenceResult<Option<SaveReply>> {
        match self.replies.try_recv() {
            Ok(reply) => Ok(Some(reply)),
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(mpsc::TryRecvError::Disconnected) => Err(PersistenceError::WorkerStopped),
        }
    }
    /// Drain before joining so a full reply queue cannot deadlock shutdown.
    pub fn shutdown(self, mut receive: impl FnMut(SaveReply)) -> PersistenceResult<()> {
        drop(self.jobs);
        for reply in self.replies {
            receive(reply);
        }
        self.worker
            .join()
            .map_err(|_| PersistenceError::WorkerStopped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drains_failures_with_request_identity() -> PersistenceResult<()> {
        let worker = SaveWorkerHandle::spawn(Path::new(":memory:"), 1)?;
        worker
            .submit(SaveJob::Load {
                id: SaveRequestId(42),
                save_id: SaveId::parse("missing")?,
            })
            .expect("first request");
        let mut ids = vec![];
        worker.shutdown(|reply| {
            if let SaveReply::Failed { id, .. } = reply {
                ids.push(id)
            }
        })?;
        assert_eq!(ids, [SaveRequestId(42)]);
        Ok(())
    }
}
