//! SQLite envelope storage. Gameplay payloads still require trusted replay.
//! Keep rusqlite::Connection on the save worker thread; never share it as a Bevy Resource.
use crate::model::{DB_SCHEMA_VERSION, EncodedJournalEntry, EncodedSnapshot, SaveId, SaveManifest};
use crate::{PersistenceError, PersistenceResult};
use rusqlite::Connection;
mod conference;
mod settlement;
mod sql;
use std::path::Path;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitReceipt {
    pub save_id: SaveId,
    pub durable_head_revision: u64,
}

#[derive(Clone, Debug)]
pub struct LoadedSave {
    pub manifest: SaveManifest,
    pub checkpoint: Option<EncodedSnapshot>,
    pub trailing_records: Vec<EncodedJournalEntry>,
}

pub trait SaveRepository {
    /// The initial checkpoint at revision 0 is required; a slot without a
    /// recoverable state is not a valid save.
    fn create_slot(
        &mut self,
        manifest: &SaveManifest,
        initial: &EncodedSnapshot,
    ) -> PersistenceResult<()>;
    /// ALL of: expected head check + entry append + optional snapshot + head update
    /// MUST happen within ONE database transaction or none of them may become visible.
    fn append_committed(
        &mut self,
        save_id: &SaveId,
        expected_head: u64,
        entry: &EncodedJournalEntry,
        checkpoint: Option<&EncodedSnapshot>,
    ) -> PersistenceResult<CommitReceipt>;
    /// Returned content remains UNTRUSTED until schema, hashes and replay are verified.
    fn load_untrusted(&mut self, save_id: &SaveId) -> PersistenceResult<LoadedSave>;
    fn list_slots(&mut self) -> PersistenceResult<Vec<SaveManifest>>;
}

/// Single-process, local-filesystem storage. WAL mode is not for network-mounted saves.
pub struct SqliteSaveRepository {
    conn: Connection,
    supported: crate::SaveFormat,
}
impl SqliteSaveRepository {
    /// Catalog and verification paths must not create or migrate a database.
    pub fn open_read_only(path: &Path) -> PersistenceResult<Self> {
        let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        let found: u32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        version("database", found, DB_SCHEMA_VERSION)?;
        Ok(Self {
            conn,
            supported: crate::SaveFormat::default(),
        })
    }
    pub fn open(path: &Path) -> PersistenceResult<Self> {
        let mut conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        Self::init_schema(&mut conn)?;
        Ok(Self {
            conn,
            supported: crate::SaveFormat::default(),
        })
    }
    fn init_schema(conn: &mut Connection) -> PersistenceResult<()> {
        let version: u32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version > DB_SCHEMA_VERSION {
            return Err(PersistenceError::UnsupportedVersion {
                kind: "database",
                found: version,
                current: DB_SCHEMA_VERSION,
            });
        }
        if version == 0 {
            let tx = conn.transaction()?;
            tx.execute_batch(include_str!("schema.sql"))?;
            tx.pragma_update(None, "user_version", DB_SCHEMA_VERSION)?;
            tx.commit()?;
        } else if version < DB_SCHEMA_VERSION {
            return Err(PersistenceError::NotImplemented("SQLite schema migration"));
        }
        Ok(())
    }
    /// Publicly accessible for testing DB pragmas; no mutable SQLite handle escapes.
    pub fn database_schema_version(&self) -> PersistenceResult<u32> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))?)
    }
}
const MAX_SNAPSHOT: u64 = 256 * 1024 * 1024;
const MAX_ENTRY: u64 = 4 * 1024 * 1024;
const MAX_TAIL: u64 = 64 * 1024 * 1024;

fn version(kind: &'static str, found: u32, current: u32) -> PersistenceResult<()> {
    if found == 0 || found != current {
        return Err(PersistenceError::UnsupportedVersion {
            kind,
            found,
            current,
        });
    }
    Ok(())
}
fn check_format(format: crate::SaveFormat, current: crate::SaveFormat) -> PersistenceResult<()> {
    version("database", format.database, DB_SCHEMA_VERSION)?;
    version("snapshot", format.snapshot, current.snapshot)?;
    version("journal", format.journal, current.journal)
}
fn bounded(len: u64, limit: u64) -> PersistenceResult<()> {
    if len == 0 {
        return Err(PersistenceError::InvalidFormat);
    }
    if len > limit {
        return Err(PersistenceError::SizeLimit { limit_bytes: limit });
    }
    Ok(())
}
fn check_snapshot(
    s: &EncodedSnapshot,
    revision: u64,
    head: [u8; 32],
    format: u32,
) -> PersistenceResult<()> {
    let m = s.metadata();
    version("snapshot", m.format_version, format)?;
    bounded(m.uncompressed_len, MAX_SNAPSHOT)?;
    bounded(s.compressed_bytes.len() as u64, MAX_SNAPSHOT)?;
    if m.revision != revision || m.journal_head_digest != head {
        return Err(PersistenceError::IntegrityMismatch);
    }
    crate::verify_hash(&s.compressed_bytes, crate::Digest(m.payload_digest))
}
fn check_entry(
    e: &EncodedJournalEntry,
    expected: u64,
    head: [u8; 32],
    format: u32,
) -> PersistenceResult<()> {
    let m = e.metadata();
    version("journal", m.format_version, format)?;
    bounded(e.encoded_action.len() as u64, MAX_ENTRY)?;
    if m.expected_revision != expected || expected.checked_add(1) != Some(m.committed_revision) {
        return Err(PersistenceError::JournalSequence {
            revision: m.committed_revision,
        });
    }
    if m.previous_digest != head
        || crate::chain_hash(crate::Digest(head), m.committed_revision, &e.encoded_action).0
            != m.record_digest
    {
        return Err(PersistenceError::IntegrityMismatch);
    }
    Ok(())
}
// SQLite INTEGER is signed. Never wrap an oversized revision or negative length.
fn sql_integer(value: u64) -> PersistenceResult<i64> {
    i64::try_from(value).map_err(|_| PersistenceError::InvalidFormat)
}

fn unsigned(value: i64) -> rusqlite::Result<u64> {
    u64::try_from(value).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Integer, Box::new(e))
    })
}

fn insert_snapshot(conn: &Connection, id: &SaveId, s: &EncodedSnapshot) -> PersistenceResult<()> {
    let m = s.metadata();
    conn.execute(
        sql::INSERT_CHECKPOINT,
        rusqlite::params![
            id.as_str(),
            sql_integer(m.revision)?,
            m.format_version,
            sql_integer(m.uncompressed_len)?,
            &m.payload_digest[..],
            &m.journal_head_digest[..],
            &s.compressed_bytes
        ],
    )?;
    Ok(())
}
fn manifest(
    conn: &Connection,
    id: &SaveId,
    supported: crate::SaveFormat,
) -> PersistenceResult<SaveManifest> {
    let m = conn.query_row(sql::SLOT, [id.as_str()], |row| {
        Ok(SaveManifest {
            save_id: id.clone(),
            scenario_id: row.get("scenario_id")?,
            scenario_digest: row.get("scenario_digest")?,
            ruleset_digest: row.get("ruleset_digest")?,
            format: crate::SaveFormat {
                database: DB_SCHEMA_VERSION,
                snapshot: row.get("snapshot_format")?,
                journal: row.get("journal_format")?,
            },
            head_revision: unsigned(row.get("head_revision")?)?,
            head_digest: row.get("head_digest")?,
            latest_checkpoint_revision: row
                .get::<_, Option<i64>>("latest_checkpoint_revision")?
                .map(unsigned)
                .transpose()?,
        })
    })?;
    check_format(m.format, supported)?;
    if !m
        .latest_checkpoint_revision
        .is_some_and(|r| r <= m.head_revision)
    {
        return Err(PersistenceError::InvalidFormat);
    }
    Ok(m)
}
impl SaveRepository for SqliteSaveRepository {
    fn create_slot(
        &mut self,
        m: &SaveManifest,
        initial: &EncodedSnapshot,
    ) -> PersistenceResult<()> {
        check_format(m.format, self.supported)?;
        if m.head_revision != 0
            || m.latest_checkpoint_revision != Some(0)
            || m.head_digest != [0; 32]
        {
            return Err(PersistenceError::InvalidFormat);
        }
        check_snapshot(initial, 0, m.head_digest, m.format.snapshot)?;
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute(
            sql::INSERT_SLOT,
            rusqlite::params![
                m.save_id.as_str(),
                m.scenario_id,
                &m.scenario_digest[..],
                &m.ruleset_digest[..],
                m.format.snapshot,
                m.format.journal,
                &m.head_digest[..]
            ],
        )?;
        insert_snapshot(&tx, &m.save_id, initial)?;
        tx.commit()?;
        Ok(())
    }
    fn append_committed(
        &mut self,
        id: &SaveId,
        expected: u64,
        entry: &EncodedJournalEntry,
        checkpoint: Option<&EncodedSnapshot>,
    ) -> PersistenceResult<CommitReceipt> {
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let slot = manifest(&tx, id, self.supported)?;
        if slot.head_revision != expected {
            return Err(PersistenceError::RevisionConflict {
                expected,
                found: slot.head_revision,
            });
        }
        check_entry(entry, expected, slot.head_digest, slot.format.journal)?;
        let m = entry.metadata();
        tx.execute(
            sql::INSERT_ACTION,
            rusqlite::params![
                id.as_str(),
                sql_integer(m.committed_revision)?,
                sql_integer(expected)?,
                m.format_version,
                &entry.encoded_action,
                &m.previous_digest[..],
                &m.record_digest[..]
            ],
        )?;
        if let Some(s) = checkpoint {
            check_snapshot(
                s,
                m.committed_revision,
                m.record_digest,
                slot.format.snapshot,
            )?;
            insert_snapshot(&tx, id, s)?;
        }
        if checkpoint.is_none() {
            let size: u64 = tx.query_row(
                sql::TAIL_BYTES,
                rusqlite::params![
                    id.as_str(),
                    slot.latest_checkpoint_revision
                        .map(sql_integer)
                        .transpose()?
                ],
                |row| unsigned(row.get(0)?),
            )?;
            bounded(size, MAX_TAIL)?;
        }
        if tx.execute(
            sql::ADVANCE,
            rusqlite::params![
                sql_integer(m.committed_revision)?,
                &m.record_digest[..],
                checkpoint
                    .map(|_| sql_integer(m.committed_revision))
                    .transpose()?,
                id.as_str(),
                sql_integer(expected)?
            ],
        )? != 1
        {
            return Err(PersistenceError::IntegrityMismatch);
        }
        tx.commit()?;
        Ok(CommitReceipt {
            save_id: id.clone(),
            durable_head_revision: m.committed_revision,
        })
    }
    fn load_untrusted(&mut self, id: &SaveId) -> PersistenceResult<LoadedSave> {
        let tx = self.conn.transaction()?;
        let slot = manifest(&tx, id, self.supported)?;
        let anchor = slot
            .latest_checkpoint_revision
            .ok_or(PersistenceError::InvalidFormat)?;
        let mut revision = 0;
        let mut digest = [0; 32];
        let mut anchor_digest = digest;
        let mut tail = Vec::new();
        let mut bytes = 0u64;
        {
            let mut stmt = tx.prepare(sql::JOURNAL)?;
            let mut rows = stmt.query([id.as_str()])?;
            while let Some(r) = rows.next()? {
                bounded(unsigned(r.get("payload_len")?)?, MAX_ENTRY)?;
                let entry = EncodedJournalEntry {
                    meta: crate::JournalMeta {
                        committed_revision: unsigned(r.get("revision")?)?,
                        expected_revision: unsigned(r.get("expected_revision")?)?,
                        format_version: r.get("format_version")?,
                        previous_digest: r.get("previous_digest")?,
                        record_digest: r.get("record_digest")?,
                    },
                    encoded_action: r.get("payload")?,
                };
                check_entry(&entry, revision, digest, slot.format.journal)?;
                revision = entry.meta.committed_revision;
                digest = entry.meta.record_digest;
                if revision == anchor {
                    anchor_digest = digest;
                }
                if revision > anchor {
                    bytes += entry.encoded_action.len() as u64 + 128;
                    bounded(bytes, MAX_TAIL)?;
                    tail.push(entry);
                }
            }
        }
        if revision != slot.head_revision || digest != slot.head_digest {
            return Err(PersistenceError::IntegrityMismatch);
        }
        let snapshot = tx.query_row(
            sql::CHECKPOINT,
            rusqlite::params![
                id.as_str(),
                sql_integer(anchor)?,
                sql_integer(MAX_SNAPSHOT)?
            ],
            |r| {
                Ok(EncodedSnapshot {
                    meta: crate::SnapshotMeta {
                        revision: anchor,
                        format_version: r.get("format_version")?,
                        uncompressed_len: unsigned(r.get("uncompressed_len")?)?,
                        payload_digest: r.get("payload_digest")?,
                        journal_head_digest: r.get("journal_head_digest")?,
                    },
                    compressed_bytes: r.get("compressed_payload")?,
                })
            },
        )?;
        check_snapshot(&snapshot, anchor, anchor_digest, slot.format.snapshot)?;
        tx.commit()?;
        Ok(LoadedSave {
            manifest: slot,
            checkpoint: Some(snapshot),
            trailing_records: tail,
        })
    }
    fn list_slots(&mut self) -> PersistenceResult<Vec<SaveManifest>> {
        let tx = self.conn.transaction()?;
        let mut result = Vec::new();
        {
            let mut stmt = tx.prepare(sql::SLOTS)?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let id = SaveId::parse(row.get::<_, String>(0)?)?;
                result.push(manifest(&tx, &id, self.supported)?);
            }
        }
        tx.commit()?;
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sqlite_integer_bounds_are_checked() {
        assert_eq!(sql_integer(i64::MAX as u64).unwrap(), i64::MAX);
        assert!(sql_integer(i64::MAX as u64 + 1).is_err());
        assert!(unsigned(-1).is_err());
        assert_eq!(unsigned(0).unwrap(), 0);
    }

    #[test]
    fn creates_schema_without_save_data() {
        let mut conn = Connection::open_in_memory().unwrap();
        SqliteSaveRepository::init_schema(&mut conn).unwrap();
        let version: u32 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, DB_SCHEMA_VERSION);
        let tables: i64 = conn.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name IN ('save_slots', 'checkpoints', 'action_journal')",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(tables, 3);
    }
    #[test]
    fn rejects_future_schema_without_migration() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", DB_SCHEMA_VERSION + 1)
            .unwrap();
        assert!(matches!(
            SqliteSaveRepository::init_schema(&mut conn),
            Err(PersistenceError::UnsupportedVersion { .. })
        ));
    }

    #[test]
    fn atomic_append_and_corruption_detection() -> PersistenceResult<()> {
        let mut repo = SqliteSaveRepository::open(Path::new(":memory:"))?;
        let id = SaveId::parse("local")?;
        let manifest = SaveManifest {
            save_id: id.clone(),
            scenario_id: 1,
            scenario_digest: [1; 32],
            ruleset_digest: [2; 32],
            format: crate::SaveFormat {
                database: 1,
                snapshot: 1,
                journal: 1,
            },
            head_revision: 0,
            head_digest: [0; 32],
            latest_checkpoint_revision: Some(0),
        };
        let mut snapshot = EncodedSnapshot {
            meta: crate::SnapshotMeta {
                revision: 0,
                format_version: 1,
                uncompressed_len: 4,
                payload_digest: crate::hash_bytes(b"test").0,
                journal_head_digest: [0; 32],
            },
            compressed_bytes: b"test".to_vec(),
        };
        let mut invalid = manifest.clone();
        invalid.format.snapshot = 0;
        assert!(matches!(
            repo.create_slot(&invalid, &snapshot),
            Err(PersistenceError::UnsupportedVersion { .. })
        ));
        repo.create_slot(&manifest, &snapshot)?;
        assert_eq!(repo.list_slots()?, vec![manifest]);
        let digest = crate::chain_hash(crate::Digest::ZERO, 1, b"entry").0;
        let entry = EncodedJournalEntry {
            meta: crate::JournalMeta {
                expected_revision: 0,
                committed_revision: 1,
                format_version: 1,
                previous_digest: [0; 32],
                record_digest: digest,
            },
            encoded_action: b"entry".to_vec(),
        };
        snapshot.meta.revision = 1;
        snapshot.meta.journal_head_digest = digest;
        repo.conn.execute_batch("CREATE TRIGGER fail_head BEFORE UPDATE ON save_slots BEGIN SELECT RAISE(ABORT,'injected'); END;")?;
        assert!(
            repo.append_committed(&id, 0, &entry, Some(&snapshot))
                .is_err()
        );
        assert_eq!(repo.load_untrusted(&id)?.manifest.head_revision, 0);
        repo.conn.execute_batch("DROP TRIGGER fail_head;")?;
        let receipt = repo.append_committed(&id, 0, &entry, Some(&snapshot))?;
        assert_eq!(receipt.durable_head_revision, 1);
        assert!(matches!(
            repo.append_committed(&id, 0, &entry, None),
            Err(PersistenceError::RevisionConflict { .. })
        ));
        let loaded = repo.load_untrusted(&id)?;
        assert_eq!(loaded.checkpoint, Some(snapshot));
        assert!(loaded.trailing_records.is_empty());
        repo.conn
            .execute("UPDATE action_journal SET payload=x'01'", [])?;
        assert!(matches!(
            repo.load_untrusted(&id),
            Err(PersistenceError::IntegrityMismatch)
        ));
        Ok(())
    }
}
