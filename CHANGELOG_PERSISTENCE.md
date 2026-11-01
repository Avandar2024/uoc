# Persistence framework v0.9

- Selected SQLite WAL + FULL via rusqlite, Serde/CBOR wire DTOs, zstd snapshots, BLAKE3 digest chaining.
- Separated database-schema v1 from **not-yet-defined** snapshot/journal wire v0.
- Added strict private checkpoint type in simulation, save metadata/codec/repository/replay/worker contracts.
- Added three-table SQLite DDL and schema bootstrap, basic metadata and integrity tests.
- Added fast persistence test mode and static architecture checks.
- Actual game-state encoding, replay and save operations intentionally fail explicitly.
- Not yet compiled in Rust: current execution environment has no cargo.
