-- Local SQLite v1 schema. Payload v0 remains deliberately unsupported.
-- One save slot has one monotone head revision; journal revisions are unique and ordered.
CREATE TABLE IF NOT EXISTS save_slots (
    save_id TEXT PRIMARY KEY NOT NULL,
    scenario_id INTEGER NOT NULL,
    scenario_digest BLOB NOT NULL CHECK (length(scenario_digest) = 32),
    ruleset_digest BLOB NOT NULL CHECK (length(ruleset_digest) = 32),
    snapshot_format INTEGER NOT NULL,
    journal_format INTEGER NOT NULL,
    head_revision INTEGER NOT NULL DEFAULT 0 CHECK (head_revision >= 0),
    head_digest BLOB NOT NULL CHECK (length(head_digest) = 32),
    latest_checkpoint_revision INTEGER CHECK (latest_checkpoint_revision >= 0),
    CHECK (latest_checkpoint_revision IS NULL OR latest_checkpoint_revision <= head_revision)
);
CREATE TABLE IF NOT EXISTS action_journal (
    save_id TEXT NOT NULL REFERENCES save_slots(save_id) ON DELETE CASCADE,
    revision INTEGER NOT NULL CHECK (revision >= 1),
    expected_revision INTEGER NOT NULL CHECK (expected_revision >= 0),
    format_version INTEGER NOT NULL,
    payload BLOB NOT NULL,
    previous_digest BLOB NOT NULL CHECK (length(previous_digest) = 32),
    record_digest BLOB NOT NULL CHECK (length(record_digest) = 32),
    PRIMARY KEY (save_id, revision),
    CHECK (revision = expected_revision + 1)
);
CREATE TABLE IF NOT EXISTS checkpoints (
    save_id TEXT NOT NULL REFERENCES save_slots(save_id) ON DELETE CASCADE,
    revision INTEGER NOT NULL CHECK (revision >= 0),
    format_version INTEGER NOT NULL,
    uncompressed_len INTEGER NOT NULL CHECK (uncompressed_len >= 0),
    payload_digest BLOB NOT NULL CHECK (length(payload_digest) = 32),
    journal_head_digest BLOB NOT NULL CHECK (length(journal_head_digest) = 32),
    compressed_payload BLOB NOT NULL,
    PRIMARY KEY (save_id, revision)
);
CREATE INDEX IF NOT EXISTS idx_checkpoints_latest ON checkpoints(save_id, revision DESC);
