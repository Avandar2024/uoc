//! Optional local route metadata. Battle checkpoints and action records stay separate.
use super::*;
use crate::{CborZstdSnapshotCodec, Digest, hash_bytes};
use serde::{Deserialize, Serialize};

const LIMIT: u64 = 65536;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    version: u32,
    ordinal: u32,
    context: [u8; 32],
    tag: String,
    segment: String,
}

impl SqliteSaveRepository {
    /// Read only the next expected choice, bound to the reconstructed route prefix.
    pub fn conference_choice(
        &self,
        ordinal: u32,
        context: Digest,
        tag: &str,
        slot: &SaveId,
    ) -> PersistenceResult<Option<String>> {
        let exists: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='conference_choices')",
            [], |r| r.get(0))?;
        if !exists {
            return Ok(None);
        }
        let mut stmt = self.conn.prepare(
            "SELECT ordinal, raw_size, digest, length(payload), payload, save_id FROM conference_choices
             WHERE ordinal >= ?1 ORDER BY ordinal LIMIT 1")?;
        let mut rows = stmt.query([ordinal])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        if row.get::<_, u32>(0)? != ordinal || row.get::<_, String>(5)? != slot.as_str() {
            return Err(PersistenceError::IntegrityMismatch);
        }
        bounded(unsigned(row.get(3)?)?, LIMIT)?;
        let frame: Vec<u8> = row.get(4)?;
        let len = unsigned(row.get(1)?)?;
        bounded(len, LIMIT)?;
        let bytes =
            CborZstdSnapshotCodec::default().decompress(&frame, len, Digest(row.get(2)?))?;
        let mut input = bytes.as_slice();
        let choice: Choice =
            ciborium::from_reader(&mut input).map_err(|_| PersistenceError::InvalidFormat)?;
        version("conference choice", choice.version, 1)?;
        if !input.is_empty()
            || choice.ordinal != ordinal
            || choice.tag != tag
            || choice.context != context.0
            || choice.segment.is_empty()
        {
            return Err(PersistenceError::IntegrityMismatch);
        }
        Ok(Some(choice.segment))
    }

    /// Append after the host validates and approves the plan. A stale writer
    /// cannot replace a choice or attach one after a later battle has started.
    pub fn append_conference_choice(
        &mut self,
        ordinal: u32,
        context: Digest,
        tag: &str,
        segment: &str,
        slot: &SaveId,
        head: Digest,
    ) -> PersistenceResult<()> {
        if tag.is_empty() || segment.is_empty() {
            return Err(PersistenceError::InvalidFormat);
        }
        let mut raw = Vec::new();
        ciborium::into_writer(
            &Choice {
                version: 1,
                ordinal,
                context: context.0,
                tag: tag.into(),
                segment: segment.into(),
            },
            &mut raw,
        )
        .map_err(|_| PersistenceError::InvalidFormat)?;
        bounded(raw.len() as u64, LIMIT)?;
        let payload = CborZstdSnapshotCodec::default().compress(&raw)?;
        bounded(payload.len() as u64, LIMIT)?;
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS conference_choices (
            ordinal INTEGER PRIMARY KEY CHECK(ordinal >= 0),
            save_id TEXT NOT NULL REFERENCES save_slots(save_id),
            raw_size INTEGER NOT NULL CHECK(raw_size > 0),
            digest BLOB NOT NULL CHECK(length(digest) = 32),
            payload BLOB NOT NULL
        )",
        )?;
        let inserted = tx.execute(
            "INSERT INTO conference_choices(ordinal,save_id,raw_size,digest,payload)
             SELECT ?1,?2,?3,?4,?5 FROM save_slots
             WHERE save_id=?2 AND head_digest=?6 AND save_id=(SELECT max(save_id) FROM save_slots)
             AND ?1=(SELECT count(*) FROM conference_choices)",
            rusqlite::params![
                ordinal,
                slot.as_str(),
                sql_integer(raw.len() as u64)?,
                &hash_bytes(&payload).0[..],
                payload,
                &head.0[..]
            ],
        )?;
        if inserted != 1 {
            return Err(PersistenceError::IntegrityMismatch);
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::ReplayIdentity;
    use uoc_simulation::SimulationSession;

    #[test]
    fn choices_reject_stale_writes_gaps_and_corruption() -> PersistenceResult<()> {
        let mut db = SqliteSaveRepository::open(Path::new(":memory:"))?;
        let scenario = uoc_scenario::fixtures::synthetic_duel();
        let session = SimulationSession::from_scenario(&scenario)?;
        let id = SaveId::parse("campaign-0000000000")?;
        let identity = ReplayIdentity {
            scenario: scenario.id,
            assets: hash_bytes(b"assets"),
            rules: hash_bytes(b"rules"),
        };
        let (manifest, anchor) = identity.create(id.clone(), &session)?;
        db.create_slot(&manifest, &anchor)?;
        let prefix = hash_bytes(b"route");
        let head = Digest::ZERO;
        assert_eq!(db.conference_choice(0, prefix, "a", &id)?, None);
        assert!(
            db.append_conference_choice(0, prefix, "a", "paid", &id, prefix)
                .is_err()
        );
        assert!(
            db.append_conference_choice(1, prefix, "a", "paid", &id, head)
                .is_err()
        );
        db.append_conference_choice(0, prefix, "a", "paid", &id, head)?;
        assert!(
            db.append_conference_choice(0, prefix, "a", "free", &id, head)
                .is_err()
        );
        assert_eq!(
            db.conference_choice(0, prefix, "a", &id)?.as_deref(),
            Some("paid")
        );
        assert!(db.conference_choice(0, head, "a", &id).is_err());
        assert!(db.conference_choice(0, prefix, "b", &id).is_err());
        assert!(
            db.conference_choice(0, prefix, "a", &SaveId::parse("other")?)
                .is_err()
        );
        db.append_conference_choice(1, prefix, "b", "next", &id, head)?;
        db.conn.execute(
            "UPDATE conference_choices SET payload=zeroblob(8) WHERE ordinal=1",
            [],
        )?;
        assert!(matches!(
            db.conference_choice(1, prefix, "b", &id),
            Err(PersistenceError::IntegrityMismatch)
        ));
        db.conn
            .execute("DELETE FROM conference_choices WHERE ordinal=0", [])?;
        assert!(db.conference_choice(0, prefix, "a", &id).is_err());
        Ok(())
    }
}
