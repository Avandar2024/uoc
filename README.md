# UOC Engine v0.7 — Typed Bevy / Pure Rust Bridge

This extends the source-informed 63-action v0.6.1 skeleton with an executable ECS ↔ Simulation interface, without implementing any gameplay formula.

**Primary documents:** [ECS_SIMULATION_BRIDGE](docs/ECS_SIMULATION_BRIDGE.md), [TYPE_BOUNDARIES](docs/TYPE_BOUNDARIES.md), [ACTION_CONTRACTS](docs/ACTION_CONTRACTS.md), [Agent Task](agent/ECS_BRIDGE_TASK.md).

**New components**

- `uoc-runtime`: private `Authority` and private `TrustedSimulationPort`. Only the runtime can call validated `SimulationSession` methods.
- `uoc-presentation`: revisioned `ActionRequest`, `ActionOutcome`, `VisibleFrame`, `VisibleKey`, view-only ECS components, incremental projection and `PresentationCue`.
- `uoc-interface`: `UiActionQueue` for user actions, correlating feedback and one-action-per-frame revision scheduling.
- `uoc-rendering`: read-only ECS adapter consuming view components.
- `BridgeStage`: `CollectInput → Commit → PublishObservation → Project → Animate`.

**Validation:**

```bash
python3 scripts/check_architecture.py
python3 scripts/check_error_contracts.py
python3 scripts/check_action_inventory.py
python3 scripts/check_bridge_contracts.py
cargo check --workspace
cargo test --workspace
cargo fmt --all --check
```

Unit tests cover projection creation / update / removal, stale and wrong-faction observations, failed-visibility clearing, action rejection without initialized authority and a trusted *test-only* mock of the whole bridge pipeline. The production rules, scenario constructor and fog policy are still `NotImplemented`; tests do not pretend otherwise.

## Legacy project information

# v0.6 Action API Scaffold

The entire 63-row `docs/action_inventory.csv` is now represented by exhaustive typed `GameAction`/`ActionKind` definitions and per-action `NotImplemented` stubs. See `docs/ACTION_CONTRACTS.md` and `scripts/check_action_inventory.py`.

# UOC-style Hex Wargame Engine — source-informed **typed capability** scaffold v0.5

**Scope:** architecture and typed interfaces grounded in the uploaded `decompiled.tar`, **not** a game implementation or a faithful executable port.

## Why v0.2 exists

The previous skeleton modeled only three actions, a flat unit/turn state, and a direct AI `GameState` snapshot. The decompiled source reveals more structure: a Scenario/Game/Campaign distinction; phases and ordered ActionRecords; full routes for movement; units with active/suppressed steps, supply, AP/MP, HQ, specialists; scenario variants; mutable bridges, traffic, fog and supply; per-faction GameProxy visibility; mission-based AI with FutureState overlays.

## Compile-time safety change in v0.3

`uoc-runtime` privately owns simulation; `uoc-observation` is the only data type available to AI and UI. Untrusted `ActionIntent` contains no actor identity. `StatePatch` and transaction mutation methods are private to simulation. Internal `Validated` and `Prepared` typestates prevent skipping the authorization → preparation → commit path.

**Read `docs/TYPE_BOUNDARIES.md` before writing code.** This is stronger than an architecture diagram but not a substitute for source-informed fog/authentication tests.

## Start here

1. `docs/SOURCE_EVIDENCE.md` — each key design decision with source paths/line ranges and caveats.
2. `docs/LEGACY_FEATURE_MATRIX.md` — legacy concepts, mapping, rule confidence and target tests.
3. `docs/ARCHITECTURE.md` — architecture and dependency diagram.
4. `docs/CONTRACTS.md` — transaction, visibility, observer, stable ID and save/replay invariants.
5. `docs/BEVY_RUNTIME.md` — detailed plugin/system lifecycle and render boundaries.
7. `docs/action_inventory.csv` — 63 legacy action APIs/parameter signatures for staged implementation.
6. `agent/tasks.yaml` — evidence-first vertical slices and acceptance gates.
9. `AGENTS.md` — mandatory agent constraints.

## Implemented in scaffold

- Source-informed Rust types: commands, route payloads, phase groups, entity states, static spatial edges, scenario and campaign models.
- Pure Rust mutation transaction API: `StatePatch`, `StateDelta`, `apply_delta`, `undo_delta`, with internal unit tests for atomicity and exact round trips (not public mutation APIs).
- Distinct `PlayerObservation` and planner `FutureOverlay`; the current fog projection explicitly returns `VisibilityRulesNotImplemented`.
- Structured Bevy 0.20.1 runtime boundary and ordered stages; no gameplay rule is silently implemented.

## Unimplemented

Scenario import, gameplay rules, action authorization, precise FOW, AI scoring, combat/supply algorithms, asset decoding, renderer, game/editor UI, snapshot codec. `sim-cli` and `ai-benchmark` intentionally exit nonzero until real behavior exists. The game window is only a shell. Scenario bootstrap and fog observation both fail closed.

## Check

```sh
python3 scripts/check_architecture.py
cargo fmt --all --check
cargo check --workspace
cargo test --workspace
```

A Rust toolchain was not present when this scaffold was produced: **Cargo compilation is unverified**. Source evidence is from the user's uploaded archive; the archive itself is NOT included in this scaffold.

## Target principle

**A correct, independently testable, rule-faithful hex wargame** is the target. High FPS and aggressive AI parallelism are optimizations to be measured after a playable vertical slice, not premature acceptance criteria.


## Numerical & graph contracts (v0.4)

This revision adds `uoc-numerics`, `uoc-spatial::topology::CsrTopology`, `RouteSolver` / `EdgeCostPolicy`, typed costs and observation-only `Evaluator`. Mathematical kernels and graph searches remain unimplemented. **`petgraph` is prohibited.** See `docs/NUMERICAL_ARCHITECTURE.md`.

## Typed error architecture (v0.5)

Each crate now owns `error.rs`; `thiserror` preserves error chains, runtime maps private failures to sanitized UI codes, and test scaffolding protects error boundaries. See `docs/ERROR_ARCHITECTURE.md`. No rule engines are implemented by this change.

## Rendering v0.8 and test progress

The view-only `uoc-rendering` crate adds a Bevy 0.20.1 PBR/display skeleton: explicit map layout, shared assets, CPU-only display pose, conservative terrain chunk visibility, typed overlays, animation cue queue and an opt-in diagnostic 3D scene. **It does not reconstruct legacy graphics or game rules.** See [rendering design](docs/RENDERING_ARCHITECTURE.md).

```bash
python3 -u scripts/test_progress.py --mode static
python3 -u scripts/test_progress.py --mode quick --heartbeat 5
python3 -u scripts/test_progress.py --mode full --heartbeat 10 --timeout 1800
```

The test runner always prints stage counts, current command, heartbeat and elapsed time. It uses cargo-nextest if available, otherwise `cargo test`. See [testing guide](docs/TESTING_AND_PROGRESS.md).

### Persistence architecture (v0.9)

The `uoc-persistence` crate now has a versioned SQLite/CBOR/zstd/BLAKE3 skeleton and a sealed checkpoint export contract in `uoc-simulation`. The actual game snapshot/action codecs and durable save implementation remain deliberately unimplemented. See `docs/PERSISTENCE_ARCHITECTURE.md`.

For short, observable persistence tests: `python3 -u scripts/test_progress.py --mode persistence --heartbeat 5`.

## AI behavior v1.0

See [`docs/AI_BEHAVIOR_SOURCE_MAP.md`](docs/AI_BEHAVIOR_SOURCE_MAP.md), [`agent/AI_BEHAVIOR_TASK.md`](agent/AI_BEHAVIOR_TASK.md), and `crates/planning/src/coordinator.rs`. The behavior scheduler is source-informed, but all decision algorithms remain unimplemented. The optional private `uoc-runtime` AI protocol adapter is enabled with `ai-support`; it is not yet a registered Bevy system. Run `python3 -u scripts/test_progress.py --mode ai --heartbeat 5` on a machine with Cargo.

## v1.1 advanced AI strategy (scaffold)

Original Mission implementations remain a source-informed baseline. New `crates/planning/src/strategy/` provides replaceable candidate/resource attribution, multi-mission scoring, bounded combination search and receding-horizon selection. See `docs/AI_STRATEGY_ARCHITECTURE.md`, `agent/AI_STRATEGY_TASK.md` and `CHANGELOG_STRATEGY.md`. No tactical scoring or gameplay forward model is provided yet.

```sh
python3 -u scripts/test_progress.py --mode static
python3 -u scripts/test_progress.py --mode strategy --heartbeat 5
cargo check --workspace
cargo run -p uoc-ai-benchmark -- --profiles
```
