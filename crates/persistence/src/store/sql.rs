//! SQL for the v1 repository. Bound parameters only.
pub(super) const INSERT_CHECKPOINT: &str = "INSERT INTO checkpoints(save_id, revision, format_version, uncompressed_len, payload_digest, journal_head_digest, compressed_payload)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)";

pub(super) const SLOT: &str = "SELECT scenario_id, scenario_digest, ruleset_digest, snapshot_format, journal_format, head_revision, head_digest, latest_checkpoint_revision
    FROM save_slots
    WHERE save_id=?1";

pub(super) const INSERT_SLOT: &str = "INSERT INTO save_slots(save_id, scenario_id, scenario_digest, ruleset_digest, snapshot_format, journal_format, head_revision, head_digest, latest_checkpoint_revision)
    VALUES(?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, 0)";

pub(super) const INSERT_ACTION: &str = "INSERT INTO action_journal(save_id, revision, expected_revision, format_version, payload, previous_digest, record_digest)
    VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)";

pub(super) const ADVANCE: &str = "UPDATE save_slots SET head_revision=?1, head_digest=?2, latest_checkpoint_revision=COALESCE(?3, latest_checkpoint_revision)
    WHERE save_id=?4 AND head_revision=?5";

pub(super) const JOURNAL: &str = "SELECT revision, expected_revision, format_version, previous_digest, record_digest, length(payload) AS payload_len, payload
    FROM action_journal
    WHERE save_id=?1
    ORDER BY revision";

pub(super) const CHECKPOINT: &str = "SELECT format_version, uncompressed_len, payload_digest, journal_head_digest, compressed_payload
    FROM checkpoints
    WHERE save_id=?1 AND revision=?2 AND length(compressed_payload)<=?3";

pub(super) const SLOTS: &str = "SELECT save_id
    FROM save_slots
    ORDER BY save_id";

pub(super) const TAIL_BYTES: &str = "SELECT COALESCE(SUM(length(payload)+128),0)
    FROM action_journal WHERE save_id=?1 AND revision>?2";
