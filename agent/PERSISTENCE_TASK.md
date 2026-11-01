# Agent task: P0 persistence contract

Before editing: read `AGENTS.md`, `docs/TYPE_BOUNDARIES.md`, `docs/ERROR_ARCHITECTURE.md`, `docs/PERSISTENCE_ARCHITECTURE.md`, and `docs/action_inventory.csv`.

## Non-negotiable
- No `serde::Serialize` derive directly on `GameState`, `Transition`, Bevy `World`, or private state patch types.
- Only a committed Simulation transition may mint a journal record; UI never supplies an actor or hidden state.
- `CommittedCheckpoint` has no public constructor, and `SimulationSession::restore_checkpoint` must validate all incoming data.
- No dependency from Simulation, Presentation, AI, Rendering or UI into Persistence.
- Do not turn a failed save into a successful UI notification or silently drop events from a full queue.
- No `petgraph`, `rkyv` or unsafe code.

## Ordered implementation steps
1. Define exact versioned **wire schema** for each authority field and every `GameAction` variant. Verify source correspondence and tests. Raise payload versions from 0 to 1 only when complete.
2. Implement Simulation's private snapshot projection and validation, then CborZstdSnapshotCodec with size bounds and checksums.
3. Implement action codec with stable string/number tags for all 63 actions; separate actor identity from raw user intent.
4. Add SqliteSaveRepository create/append/load/list with one transaction per durable commit, revision preconditions and hash-chain checks.
5. Add bounded save worker, progress callbacks and trusted Runtime orchestration; never block the Bevy render schedule.
6. Implement replay and rule/version compatibility, rollback-safe corrupt-save handling and migration registry.
7. Add golden-file, injection, replay and durability tests; classify as quick or slow with Nextest.

## Minimum acceptance
- `python3 -u scripts/test_progress.py --mode static` passes.
- `python3 -u scripts/test_progress.py --mode persistence` shows live progress and passes all relevant cargo tests.
- No dependent crate can import `GameState` through the persistence layer.
- Rust compiler and tests actually pass; do not claim success based solely on Python static checks.
- Unverified game rules/serialization never silently fall back to defaults.
