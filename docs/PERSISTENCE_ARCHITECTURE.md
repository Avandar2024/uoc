# Persistence Architecture — v0.9

## Decision record

**Single-user local saves:** `rusqlite 0.41.1` with bundled SQLite, `WAL` and `synchronous=FULL`, `foreign_keys=ON`, 5-second busy timeout. SQLite owns the save catalog, journal and compressed checkpoint blobs. Each commit is intended as **one atomic SQL transaction** (`expected_head` compare, insert journal, optional insert checkpoint, update head + digest); the transaction methods are **stubs** until the action and snapshot formats have stable definitions.

**Portable format:** `serde` + `ciborium` (CBOR) with explicitly versioned, dedicated wire DTOs; never apply `Serialize` directly to `GameState`, live ECS entities or transient search state. Map/enum encoding MUST use stable, named tags rather than Rust enum discriminants. `zstd` compresses checkpoints (not necessarily every tiny action). `blake3` checks exact payload bytes and chained journal records; it is **not an authentication mechanism**. Do not claim these checksums prevent deliberate tampering by a malicious user.

**Why not:** No `rkyv` for a long-lived interoperable save format; no `bincode`-serialized runtime structs; no `petgraph`; no standalone RocksDB database for a local turn-based game. No general ORM needed for three SQLite tables.

## Ownership boundary

```mermaid
flowchart TD
    A[SimulationSession private GameState] -->|export_checkpoint| C[CommittedCheckpoint: sealed]
    A -->|submit| B[Transition: private StateDelta]
    C --> D[SnapshotCodec]
    B --> E[JournalCodec]
    D --> F[SaveWorker bounded queue]
    E --> F
    F --> G[(SQLite WAL
save_slots / action_journal / checkpoints)]
    G --> H[LoadUntrusted]
    H --> I[Verify version / digest / provenance]
    I --> J[SimulationSession restore + replay verification]
    J --> A
```

`uoc-persistence` may depend on `uoc-simulation`; the inverse is forbidden. `uoc-runtime` has a `save-support` opt-in feature with a private, fail-closed `TrustedSaveCoordinator`; it is **not wired into the live command systems yet**. No Bevy crate may access SQL connections, raw authority snapshots, action logs or DB handles. Save results are asynchronously returned to trusted Runtime and sanitized before UI display. Do not append raw `ActionIntent` or user-provided actor identity; only committed `Transition` can become a durable journal record.

`SimulationSession::export_checkpoint` is currently an explicit failure; the serializable representation is pending authoritative source verification. `SimulationSession::restore_checkpoint` is validation-only in intent, also an explicit failure until implemented. A DB row or payload is never implicitly trusted.

## Storage layout and invariants

- Slot creation is atomic with a **revision-zero initial checkpoint**. No save can exist without a restore anchor.
- `save_slots`: per-save scenario ID, scenario/ruleset digests, format versions, monotonically increasing `head_revision` and `head_digest`.
- `action_journal`: append-only indexed `(save_id, revision)`. `expected_revision + 1 = revision`, chain `previous_digest -> record_digest`. Distinct committed records are not overwritten.
- `checkpoints`: periodic full snapshots keyed by `(save_id, revision)`, zstd payload, uncompressed size, digest and matching journal head digest.
- `schema.sql` is the **database v1 schema**; `snapshot_format_version = 0` and `journal_format_version = 0` are deliberately unshippable reservations. Before first real save, define stable tagged wire schemas and bump each to v1, with golden-file tests.
- DB migrations and payload migrations are separate operations; compatibility checks include scenario/asset hash and ruleset semantics. Unrecognized future versions are rejected, not decoded optimistically.
- Replay restores a checkpoint and executes committed actions using the same trusted rules, replaying stored RNG states and checking revision and canonical state digest. `DomainEvent` is only a presentation cue, not replay authority.
- Exactly-once disk durability across simulation + SQLite is **not yet achieved**: a successful in-memory commit may precede a failed disk write. The Runtime must report unsaved revisions and retry or block when required; never acknowledge `durable` before SQLite returns a successful commit receipt.
- Snapshot encoding must cover **every authority field**, including turn, RNG state, fog-of-war, caches that affect rules, combat/supply and campaign association. Derived caches may be reconstructed only with explicit documented rules.

## Asynchronous progress and failure policy

Use `SaveWorkerHandle` with a bounded work channel; keep `rusqlite::Connection` entirely on the worker thread. `SaveRequestId` correlates each request with `SaveReply`. UI cannot block on WAL checkpoints or compression. If worker queue is full, return a typed backpressure result; do not silently discard a committed action. On load, fail closed before exposing a partial game state.

**Blocking constraints**: SQLite WAL is for a local filesystem, not a network-shared save directory. `synchronous=FULL` selects durability over maximum write throughput. SQLite ACID does not by itself make an in-memory Simulation commit and database write one atomic operation.

## Tests to implement as soon as wire mapping exists

1. Golden CBOR compatibility fixture for a snapshot and representative action among all 63 typed actions.
2. Save -> load with identical RNG, hidden information, ownership, turn, campaign and scenario fingerprint.
3. Corrupt snapshot, truncate zstd stream, modify hash or remove journal revision: all fail closed.
4. Inject SQLite failure after journal insert and verify transaction rolls back head, checkpoint and action.
5. Reject stale expected revision, duplicate action, replay divergence and incompatible rulesets.
6. Parallel read while write, crash recovery after WAL commit and checkpoint pruning.
7. Bounded oversized snapshot and maliciously large decompressed CBOR must be rejected before exhaustion.
8. Run without a GPU (`cargo test -p uoc-persistence`); keep fast metadata tests separate from long replay property tests.

## Implementation status

Implemented: model and format type skeletons, ID validation, digest utilities, SQLite schema/bootstrap (including WAL and FULL in file-backed mode), metadata-only CBOR round-trip tests, checker, progress mode. **Not implemented:** game-state CBOR DTO, all 63 action wire schemas, zstd encode/decode, durable append/load, migrations, background worker, replay and actual runtime save flow. These return `PersistenceError::NotImplemented` rather than pretending to work.
