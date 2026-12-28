# Persistence architecture

## Decision record

**Single-user local saves:** `rusqlite 0.41.1` with bundled SQLite, `WAL` and `synchronous=FULL`, `foreign_keys=ON`, 5-second busy timeout. SQLite owns the save catalog, journal and compressed checkpoint blobs. The repository executes each append as **one atomic SQL transaction** (`expected_head` compare, insert journal, optional insert checkpoint, update head + digest). Production saves remain disabled until the sealed snapshot format is registered.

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
- `schema.sql` is the **database v1 schema**. Journal version 1 maps seat actions. Snapshot version zero remains reserved pending sealed authority mapping and golden fixtures.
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

The typed rusqlite repository uses parameterized queries in
`crates/persistence/src/store/sql.rs`. Creation and append use immediate
transactions. Loads use a consistent read transaction and check every journal
record from revision zero, including the prefix before the selected checkpoint.
Snapshot digests cover exact compressed bytes. The repository caps compressed
and declared raw sizes at 256 MiB each, actions at 4 MiB and the replay tail at
64 MiB including a per-record allowance. A write exceeding the tail budget
requires a checkpoint. The codec must independently limit decompression.

The worker opens SQLite on its own thread. Both channels are bounded.
Submission failures return the job for retry. Shutdown drains replies before
joining. Worker creation and shutdown may block and belong outside the UI loop.

Storage tests use synthetic envelopes with a private test repository configuration.
Production rejects format zero and unregistered versions. The snapshot
transport verifies the stored frame hash, exact single-frame length and bounded
decoded length. Use encode_at for checkpoints after revision zero.

Journal v1 uses project CBOR records with named action tags from
action_catalog.rs, human or AI seat, expected and committed revisions, and
the ordered before/after algorithm and byte state for each RNG patch.
DebugEndGame has no verified payload and is rejected. System dispatch is
unsupported. The format is independent of legacy save files.

Replay consumes an isolated session, validates the chain, submits each
decoded action to the corresponding seat and compares the re-encoded
transition with the stored bytes. This detects changed RNG patches but
cannot establish full state equivalence without a canonical state digest.
The storage restore entry point checks local fingerprints before decoding.
Sealed authority export/import, state digest verification, migrations and
runtime save coordination remain pending. Successful SQL reads produce
untrusted data only.

## Local rules digest

Single battles and campaign slots share the terminal's BLAKE3 rules digest.
Hash the ASCII domain tag `uoc-local-rules-v2`, one mode byte (0 for local
human play, 1 for versus AI), the 32-byte executable digest and the six bytes
from Simulation's `balance_identity()`, in that order. Balance layout 1
contains the layout byte, truck capacity (u8), initial hub value (little-endian
u16), supplied delay (u8) and isolated delay (u8). Defaults encode as
`01 05 64 00 01 02`. Scenario and asset identity remain separate.

This changes the rules fingerprint only. The database, journal, origin and
settlement encodings keep their existing versions. V1 fingerprints lack the
balance input. Opening such a slot under v2 returns `IncompatibleRuleset`
before replay or settlement reuse. Use the original executable and assets
for old saves. No migration or fallback is provided. Any future per-session
configuration must bind the actual session's effective parameters at both
creation and restore, including the settlement path.

## Local campaign replay

The terminal uses one database per route and one existing v1 replay slot
per battle in play order. The revision-zero origin includes the bootstrap
system action at ordinal zero, with the next ordinal set to one. SQLite
integers must be nonnegative and fit in signed 64 bits.

The host binds the selected route, difficulty, front data, scenario IDs,
assets, earlier journal heads and chosen segments into each new battle
fingerprint. Resume rebuilds the roster and ledger from completed battle
settlements and conference decisions before replaying the active battle. A missing intermediate slot,
unfinished predecessor or mismatched fingerprint stops recovery.

The local terminal stores approved plans in an optional conference_choices
table created in the first approval transaction. This extension leaves
the v1 battle schema and replay format unchanged. Each row references the
preceding battle slot. Its v1 CBOR payload holds the ordinal, route prefix
digest, conference tag and selected segment. Both raw and zstd sizes are
limited to 64 KiB. BLAKE3 covers the compressed frame. The transaction
checks the latest slot, journal head and next ordinal before insertion.
Only a committed insert is reported as a new approval.

Resume recomputes the route prefix including previous journal heads and
selections, validates the stored plan against unlocked and affordable plans,
and applies the approval once to the rebuilt campaign. This also works for
consecutive conferences after the final battle. A gap before a later choice
or battle stops recovery. A missing final row with no successor cannot be
distinguished from an approval that never happened. Deletion of the last
battle slot may also go undetected. Use the same executable and assets. Run the installed-data
test with `./scripts/dev python3 -u scripts/test_progress.py --mode campaign-replay --heartbeat 5`.

### Completed battle settlements

The terminal stores an incremental strategic snapshot per completed battle
in the optional campaign_settlements table. This is a project format.
SimulationSession exports a sealed CampaignExit only after a scored
two-seat battle completes. The process-local source identity must match the
journal opened for that session. The insert checks the durable revision
and head digest in an immediate transaction. An existing row cannot be
overwritten. The battle journal commits first, so interruption before the
settlement insert leaves an ordinary replayable battle.

The version 1 CBOR record binds the slot, scenario and asset fingerprints,
rules, seats, revision and journal head to the winner, objective prestige,
earned tokens, campaign units, specialists and HQ branch levels. Both the
raw record and compressed zstd frame are limited to 8 MiB. BLAKE3 covers
the frame. These checks detect accidental corruption and do not authenticate
the producer.

Resume verifies the journal chain and recomputes the revision-zero origin
including RNG and fog. It checks the settlement against that slot, filters
unit identity against the new document and runs normal campaign progression
and roster validation. A malformed settlement stops recovery. Only absence
allows replay. Completed actions are not executed again on a cache hit,
so this path does not independently verify each rule result. The live battle
continues to use full replay. There is no single standalone route file.
All earlier journals, route arguments and local assets are still required.
