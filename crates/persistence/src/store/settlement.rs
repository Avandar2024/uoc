use super::*;
use crate::{CborZstdSnapshotCodec, Digest, hash_bytes};

const LIMIT: u64 = 8 * 1024 * 1024;

impl SqliteSaveRepository {
    pub(crate) fn insert_settlement(
        &mut self,
        id: &SaveId,
        revision: u64,
        head: Digest,
        raw: &[u8],
    ) -> PersistenceResult<()> {
        bounded(raw.len() as u64, LIMIT)?;
        let frame = CborZstdSnapshotCodec::default().compress(raw)?;
        bounded(frame.len() as u64, LIMIT)?;
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS campaign_settlements (
            save_id TEXT PRIMARY KEY NOT NULL REFERENCES save_slots(save_id),
            raw_size INTEGER NOT NULL CHECK(raw_size > 0),
            digest BLOB NOT NULL CHECK(length(digest) = 32),
            payload BLOB NOT NULL
        )",
        )?;
        let written = tx.execute(
            "INSERT INTO campaign_settlements(save_id,raw_size,digest,payload)
             SELECT save_id,?1,?2,?3 FROM save_slots
             WHERE save_id=?4 AND head_revision=?5 AND head_digest=?6",
            rusqlite::params![
                sql_integer(raw.len() as u64)?,
                &hash_bytes(&frame).0[..],
                frame,
                id.as_str(),
                sql_integer(revision)?,
                &head.0[..]
            ],
        )?;
        if written != 1 {
            return Err(PersistenceError::IntegrityMismatch);
        }
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn settlement_bytes(&self, id: &SaveId) -> PersistenceResult<Option<Vec<u8>>> {
        let exists: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type=?1 AND name=?2)",
            ["table", "campaign_settlements"],
            |row| row.get(0),
        )?;
        if !exists {
            return Ok(None);
        }
        let mut stmt = self.conn.prepare(
            "SELECT raw_size,digest,length(payload),payload FROM campaign_settlements WHERE save_id=?1")?;
        let mut rows = stmt.query([id.as_str()])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let len = unsigned(row.get(0)?)?;
        bounded(len, LIMIT)?;
        bounded(unsigned(row.get(2)?)?, LIMIT)?;
        let frame: Vec<u8> = row.get(3)?;
        CborZstdSnapshotCodec::default()
            .decompress(&frame, len, Digest(row.get(1)?))
            .map(Some)
    }
}
