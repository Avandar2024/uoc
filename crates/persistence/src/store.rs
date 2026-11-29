//! Repository contract and initialized SQLite backend (no action storage implementation yet).
//! Keep rusqlite::Connection on the save worker thread; never share it as a Bevy Resource.
use crate::model::{DB_SCHEMA_VERSION, EncodedJournalEntry, EncodedSnapshot, SaveId, SaveManifest};
use crate::{PersistenceError, PersistenceResult};
use rusqlite::Connection;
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
}
impl SqliteSaveRepository {
    pub fn open(path: &Path) -> PersistenceResult<Self> {
        let mut conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        Self::init_schema(&mut conn)?;
        Ok(Self { conn })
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
impl SaveRepository for SqliteSaveRepository {
    fn create_slot(
        &mut self,
        _manifest: &SaveManifest,
        _initial: &EncodedSnapshot,
    ) -> PersistenceResult<()> {
        Err(PersistenceError::NotImplemented("create SQLite save slot"))
    }
    fn append_committed(
        &mut self,
        _save_id: &SaveId,
        _expected_head: u64,
        _entry: &EncodedJournalEntry,
        _checkpoint: Option<&EncodedSnapshot>,
    ) -> PersistenceResult<CommitReceipt> {
        Err(PersistenceError::NotImplemented(
            "atomic journal append / checkpoint transaction",
        ))
    }
    fn load_untrusted(&mut self, _save_id: &SaveId) -> PersistenceResult<LoadedSave> {
        Err(PersistenceError::NotImplemented(
            "read + verify journal / checkpoint",
        ))
    }
    fn list_slots(&mut self) -> PersistenceResult<Vec<SaveManifest>> {
        Err(PersistenceError::NotImplemented("list save slots"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
