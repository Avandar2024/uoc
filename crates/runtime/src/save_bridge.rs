//! Trusted Runtime save adapter. The commit hook is still disabled.
//! Do not expose raw persistence details or any checkpoint bytes to Bevy UI.
use uoc_persistence::worker::{SaveReply, SaveRequestId, SaveWorkerHandle};
use uoc_persistence::{PersistenceError, PersistenceResult};
use uoc_simulation::{SimulationSession, Transition};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "No live save status publisher yet.")
)]
pub(crate) enum PublicSaveStatus {
    Queued,
    Saved { revision: u64 },
    Failed,
}

/// Not a public Bevy Resource. The trusted Runtime constructs and owns it.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "The live runtime has no save worker yet.")
)]
pub(crate) struct TrustedSaveCoordinator {
    worker: SaveWorkerHandle,
}
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "The live commit hook is still disabled.")
)]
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use uoc_domain::{ActionIntent, GameAction};
    use uoc_persistence::{CommitReceipt, LoadedSave, SaveId, SaveManifest};

    #[test]
    fn only_durable_receipts_report_a_saved_revision() {
        let id = SaveRequestId(37);
        let sanitize = TrustedSaveCoordinator::sanitize_reply;
        assert_eq!(
            sanitize(&SaveReply::Created { id }),
            PublicSaveStatus::Queued
        );
        assert_eq!(
            sanitize(&SaveReply::Committed {
                id,
                receipt: CommitReceipt {
                    save_id: SaveId::parse("private-slot").unwrap(),
                    durable_head_revision: 8,
                },
            }),
            PublicSaveStatus::Saved { revision: 8 }
        );
        assert_eq!(
            sanitize(&SaveReply::Failed {
                id,
                error: PersistenceError::Io {
                    path: "private-path".into(),
                    source: std::io::Error::other("private details"),
                },
            }),
            PublicSaveStatus::Failed
        );
    }

    #[test]
    fn untrusted_load_cannot_publish_its_claimed_revision() {
        let save = LoadedSave {
            manifest: SaveManifest {
                save_id: SaveId::parse("unverified").unwrap(),
                scenario_id: 1,
                scenario_digest: [1; 32],
                ruleset_digest: [2; 32],
                format: Default::default(),
                head_revision: 99,
                head_digest: [3; 32],
                latest_checkpoint_revision: None,
            },
            checkpoint: None,
            trailing_records: Vec::new(),
        };
        let reply = SaveReply::Loaded {
            id: SaveRequestId(1),
            save: Box::new(save),
        };
        assert_eq!(
            TrustedSaveCoordinator::sanitize_reply(&reply),
            PublicSaveStatus::Queued
        );
    }

    #[test]
    #[ignore = "requires the installed St. Vith scenario and converted Parquet maps"]
    fn installed_commit_hook_fails_without_submitting_a_save() {
        let mut battle = uoc_simulation::LocalBattle::load(
            Path::new(&std::env::var_os("UOC_SOURCE_ROOT").unwrap()),
            Path::new(&std::env::var_os("UOC_PARQUET_ROOT").unwrap()),
            Path::new("_packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith"),
        )
        .unwrap();
        let transition = battle
            .session
            .player_seat(battle.first_faction)
            .submit(ActionIntent::new(0, GameAction::Surrender))
            .unwrap();
        let worker = SaveWorkerHandle::spawn(Path::new(":memory:"), 1).unwrap();
        let coordinator = TrustedSaveCoordinator::new(worker);
        assert!(matches!(
            coordinator.enqueue_committed(&transition, &battle.session),
            Err(PersistenceError::NotImplemented(_))
        ));
        assert!(coordinator.poll().unwrap().is_none());
        coordinator
            .worker
            .shutdown(|_| panic!("unexpected save job"))
            .unwrap();
    }
}
