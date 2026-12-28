//! Replay-only saves bind an immutable local bootstrap to the complete journal.
//! No database payload is ever deserialized into mutable battle authority.
use crate::{
    CborActionCodec, CborZstdSnapshotCodec, Digest, EncodedSnapshot, LoadedSave, PersistenceError,
    PersistenceResult, SNAPSHOT_FORMAT_VERSION, SaveFormat, SaveId, SaveManifest, SnapshotCodec,
    SnapshotMeta, hash_bytes,
};
use serde::Serialize;
mod campaign;
pub use campaign::CampaignSettlement;
use uoc_domain::{PhaseKind, ScenarioId};
use uoc_simulation::{ReplayOrigin, SimulationSession};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ReplayIdentity {
    pub scenario: ScenarioId,
    pub assets: Digest,
    pub rules: Digest,
}
type FogLayer = Vec<(u32, Vec<u32>)>;
#[derive(Serialize)]
struct Origin<'a> {
    kind: &'static str,
    version: u32,
    slot: &'a str,
    scenario: u32,
    assets: [u8; 32],
    rules: [u8; 32],
    seats: Vec<u32>,
    turn: u32,
    phase: &'static str,
    phase_index: u64,
    active: u32,
    ordinal: u64,
    algorithm: &'a str,
    random: &'a [u8],
    hidden: FogLayer,
    markers: FogLayer,
    positions: FogLayer,
}
impl ReplayIdentity {
    fn bytes(&self, id: &SaveId, origin: ReplayOrigin<'_>) -> PersistenceResult<Vec<u8>> {
        let turn = origin.turn();
        let [hidden, markers, positions] = origin.fog().map(|layer| {
            layer
                .iter()
                .map(|(side, hexes)| (side.0, hexes.iter().map(|h| h.0).collect()))
                .collect::<FogLayer>()
        });
        let dto = Origin {
            kind: "local-battle-replay",
            version: SNAPSHOT_FORMAT_VERSION,
            slot: id.as_str(),
            scenario: self.scenario.0,
            assets: self.assets.0,
            rules: self.rules.0,
            seats: origin.seats().iter().map(|s| s.0).collect(),
            turn: turn.turn,
            phase: match turn.phase_kind {
                PhaseKind::Playing => "playing",
                PhaseKind::Deployment => "deployment",
                PhaseKind::AwaitingTurnStart => "awaiting_turn_start",
                PhaseKind::Completed => "completed",
            },
            phase_index: turn.phase_index as u64,
            active: turn.active_faction.0,
            ordinal: turn.action_ordinal,
            algorithm: &origin.rng().algorithm_tag,
            random: &origin.rng().state_bytes,
            hidden,
            markers,
            positions,
        };
        let mut raw = Vec::new();
        ciborium::into_writer(&dto, &mut raw).map_err(|_| PersistenceError::InvalidFormat)?;
        Ok(raw)
    }

    pub fn create(
        &self,
        id: SaveId,
        session: &SimulationSession,
    ) -> PersistenceResult<(SaveManifest, EncodedSnapshot)> {
        let raw = self.bytes(&id, session.replay_origin()?)?;
        let compressed_bytes = CborZstdSnapshotCodec::default().compress(&raw)?;
        let snapshot = EncodedSnapshot {
            meta: SnapshotMeta {
                revision: 0,
                format_version: SNAPSHOT_FORMAT_VERSION,
                uncompressed_len: raw.len() as u64,
                payload_digest: hash_bytes(&compressed_bytes).0,
                journal_head_digest: [0; 32],
            },
            compressed_bytes,
        };
        let manifest = SaveManifest {
            save_id: id,
            scenario_id: self.scenario.0,
            scenario_digest: self.assets.0,
            ruleset_digest: self.rules.0,
            format: SaveFormat::default(),
            head_revision: 0,
            head_digest: [0; 32],
            latest_checkpoint_revision: Some(0),
        };
        Ok((manifest, snapshot))
    }

    /// Recompute the complete origin DTO from local inputs instead of trusting
    /// serialized fog or random state. Failure consumes the isolated session.
    pub fn restore(
        &self,
        id: &SaveId,
        fresh: SimulationSession,
        save: &LoadedSave,
    ) -> PersistenceResult<SimulationSession> {
        self.verify_origin(id, &fresh, save)?;
        let m = &save.manifest;
        CborActionCodec.replay_tail(
            fresh,
            Digest::ZERO,
            &save.trailing_records,
            m.head_revision,
            Digest(m.head_digest),
        )
    }

    fn verify_origin(
        &self,
        id: &SaveId,
        fresh: &SimulationSession,
        save: &LoadedSave,
    ) -> PersistenceResult<()> {
        let m = &save.manifest;
        if &m.save_id != id
            || m.scenario_id != self.scenario.0
            || m.scenario_digest != self.assets.0
            || m.ruleset_digest != self.rules.0
        {
            return Err(PersistenceError::IncompatibleRuleset);
        }
        if m.format != SaveFormat::default() || m.latest_checkpoint_revision != Some(0) {
            return Err(PersistenceError::InvalidFormat);
        }
        let checkpoint = save
            .checkpoint
            .as_ref()
            .ok_or(PersistenceError::InvalidFormat)?;
        if checkpoint.metadata().revision != 0
            || checkpoint.metadata().journal_head_digest != [0; 32]
        {
            return Err(PersistenceError::IntegrityMismatch);
        }
        let image = CborZstdSnapshotCodec::default().decode(checkpoint)?;
        if image.bytes() != self.bytes(id, fresh.replay_origin()?)?.as_slice() {
            return Err(PersistenceError::IntegrityMismatch);
        }
        Ok(())
    }
}

use crate::{
    JournalCodec,
    worker::{PreparedAppend, SaveJob, SaveReply, SaveRequestId, SaveWorkerHandle},
};
use std::path::Path;
use uoc_simulation::Transition;

/// Synchronous terminal adapter. The SQLite connection stays on the worker.
/// A failed write leaves the durable cursor unchanged and must stop play.
pub struct BattleJournal {
    source: uoc_simulation::CampaignSource,
    path: std::path::PathBuf,
    identity: ReplayIdentity,
    worker: SaveWorkerHandle,
    slot: SaveId,
    head: Digest,
    revision: u64,
}
fn request(worker: &SaveWorkerHandle, job: SaveJob) -> PersistenceResult<SaveReply> {
    worker.submit(job).map_err(|(err, _)| err)?;
    match worker.wait_reply()? {
        SaveReply::Failed { error, .. } => Err(error),
        other => Ok(other),
    }
}
impl BattleJournal {
    pub fn create(
        path: &Path,
        slot: SaveId,
        identity: ReplayIdentity,
        session: &SimulationSession,
    ) -> PersistenceResult<Self> {
        let (manifest, initial) = identity.create(slot.clone(), session)?;
        let worker = SaveWorkerHandle::spawn(path, 1)?;
        let reply = request(
            &worker,
            SaveJob::Create {
                id: SaveRequestId(0),
                manifest,
                initial,
            },
        )?;
        if !matches!(
            reply,
            SaveReply::Created {
                id: SaveRequestId(0)
            }
        ) {
            return Err(PersistenceError::WorkerStopped);
        }
        Ok(Self {
            source: session.campaign_source(),
            path: path.to_owned(),
            identity,
            worker,
            slot,
            head: Digest::ZERO,
            revision: 0,
        })
    }

    pub fn resume(
        path: &Path,
        slot: SaveId,
        identity: ReplayIdentity,
        fresh: SimulationSession,
    ) -> PersistenceResult<(Self, SimulationSession)> {
        if !path.is_file() {
            return Err(PersistenceError::InvalidId);
        }
        let worker = SaveWorkerHandle::spawn(path, 1)?;
        let reply = request(
            &worker,
            SaveJob::Load {
                id: SaveRequestId(0),
                save_id: slot.clone(),
            },
        )?;
        let SaveReply::Loaded {
            id: SaveRequestId(0),
            save,
        } = reply
        else {
            return Err(PersistenceError::WorkerStopped);
        };
        let session = identity.restore(&slot, fresh, &save)?;
        let journal = Self {
            source: session.campaign_source(),
            path: path.to_owned(),
            identity,
            worker,
            slot,
            head: Digest(save.manifest.head_digest),
            revision: session.revision(),
        };
        Ok((journal, session))
    }

    pub fn head_digest(&self) -> Digest {
        self.head
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn append(&mut self, t: &Transition) -> PersistenceResult<()> {
        if t.delta().before_revision() != self.revision {
            return Err(PersistenceError::RevisionConflict {
                expected: self.revision,
                found: t.delta().before_revision(),
            });
        }
        let entry = CborActionCodec.encode_transition(t, self.head)?;
        let digest = Digest(entry.metadata().record_digest);
        let revision = entry.metadata().committed_revision;
        let reply = request(
            &self.worker,
            SaveJob::Append {
                id: SaveRequestId(revision),
                request: PreparedAppend {
                    save_id: self.slot.clone(),
                    expected_head: self.revision,
                    entry,
                    optional_checkpoint: None,
                },
            },
        )?;
        let SaveReply::Committed { id, receipt } = reply else {
            return Err(PersistenceError::WorkerStopped);
        };
        if id != SaveRequestId(revision)
            || receipt.save_id != self.slot
            || receipt.durable_head_revision != revision
        {
            return Err(PersistenceError::IntegrityMismatch);
        }
        self.head = digest;
        self.revision = revision;
        Ok(())
    }

    pub fn close(self) -> PersistenceResult<()> {
        self.worker.shutdown(|_| {})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SaveRepository, SqliteSaveRepository};
    use uoc_domain::{ActionIntent, FactionId, GameAction};
    #[test]
    fn slot_restart_validates_provenance_and_replays_a_committed_turn() -> PersistenceResult<()> {
        let scenario = uoc_scenario::fixtures::synthetic_duel();
        let fresh = || SimulationSession::from_scenario(&scenario);
        let id = SaveId::parse("battle")?;
        let identity = ReplayIdentity {
            scenario: scenario.id,
            assets: hash_bytes(b"fixture"),
            rules: hash_bytes(b"rules"),
        };
        let mut session = fresh()?;
        let mut db = SqliteSaveRepository::open(Path::new(":memory:"))?;
        let (manifest, snapshot) = identity.create(id.clone(), &session)?;
        db.create_slot(&manifest, &snapshot)?;
        let action = session
            .player_seat(FactionId(1))
            .submit(ActionIntent::new(0, GameAction::Surrender))?;
        assert!(identity.create(id.clone(), &session).is_err());
        let entry = CborActionCodec.encode_transition(&action, Digest::ZERO)?;
        db.append_committed(&id, 0, &entry, None)?;
        let save = db.load_untrusted(&id)?;
        let wrong = ReplayIdentity {
            rules: hash_bytes(b"different"),
            ..identity
        };
        assert!(matches!(
            wrong.restore(&id, fresh()?, &save),
            Err(PersistenceError::IncompatibleRuleset)
        ));
        let restored = identity.restore(&id, fresh()?, &save)?;
        assert_eq!(restored.revision(), session.revision());
        assert_eq!(restored.battle_result(), session.battle_result());
        assert_eq!(restored.active_phase(), session.active_phase());
        Ok(())
    }

    #[test]
    fn worker_reopens_slot_and_rejects_a_second_writer() -> PersistenceResult<()> {
        let file = std::env::temp_dir().join(format!(
            "uoc-replay-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let scenario = uoc_scenario::fixtures::synthetic_duel();
        let fresh = || SimulationSession::from_scenario(&scenario);
        let id = SaveId::parse("restart")?;
        let identity = ReplayIdentity {
            scenario: scenario.id,
            assets: hash_bytes(b"assets"),
            rules: hash_bytes(b"rules"),
        };
        let mut session = fresh()?;
        let mut first = BattleJournal::create(&file, id.clone(), identity, &session)?;
        let (mut stale, _) = BattleJournal::resume(&file, id.clone(), identity, fresh()?)?;
        let t = session
            .player_seat(FactionId(1))
            .submit(ActionIntent::new(0, GameAction::Surrender))?;
        first.append(&t)?;
        assert!(matches!(
            stale.append(&t),
            Err(PersistenceError::RevisionConflict { .. })
        ));
        assert_eq!(stale.revision(), 0);
        stale.close()?;
        first.close()?;
        let (journal, reopened) = BattleJournal::resume(&file, id, identity, fresh()?)?;
        assert_eq!(reopened.battle_result(), session.battle_result());
        assert_eq!(journal.revision(), 1);
        journal.close()?;
        assert_eq!(
            SqliteSaveRepository::open_read_only(&file)?
                .list_slots()?
                .len(),
            1
        );
        std::fs::remove_file(&file)
            .map_err(|source| PersistenceError::Io { path: file, source })?;
        Ok(())
    }
}
