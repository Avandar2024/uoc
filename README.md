# UOC Engine v0.7 — Typed Bevy / Pure Rust Bridge

This extends the source-informed 63-action v0.6.1 skeleton with an executable ECS ↔ Simulation interface, without implementing any gameplay formula.

**Primary documents:** [ECS_SIMULATION_BRIDGE](docs/ECS_SIMULATION_BRIDGE.md), [TYPE_BOUNDARIES](docs/TYPE_BOUNDARIES.md), [ACTION_CONTRACTS](docs/ACTION_CONTRACTS.md), [Agent Task](agent/ECS_BRIDGE_TASK.md).

**New components**

- `uoc-runtime`: private `Authority` and private `TrustedSimulationPort`. Only the runtime can call validated `SimulationSession` methods.
- `uoc-presentation`: revisioned `ActionRequest`, `ActionOutcome`, `VisibleFrame`, `VisibleKey`, view-only ECS components, incremental projection and `PresentationCue`.
- `uoc-interface`: `UiActionQueue` for user actions, correlating feedback and one-action-per-frame revision scheduling.
- `uoc-rendering`: read-only ECS adapter consuming view components.
- `BridgeStage`: `CollectInput → Commit → PublishObservation → Project → Animate`.

### Stable development environment on x86-64 Linux

Use the repository's locked Nix shell from the project root. Nix needs the
`nix-command` and `flakes` features. The first run needs a writable Nix cache,
daemon access on multi-user installations, and access to any missing packages.

```bash
./scripts/dev cargo --version
./scripts/dev pkg-config --modversion wayland-client alsa libudev
./scripts/dev cargo fmt --all --check
./scripts/dev cargo check --workspace --locked
./scripts/dev python3 -u scripts/test_progress.py --mode full --heartbeat 5
```

Run `./scripts/dev` without arguments for an interactive shell. For focused
tests use `--mode simulation`. With both local asset trees available, use
`--mode control`. The wrapper respects `UOC_SOURCE_ROOT`, otherwise it looks for
`_packages` under `$HOME/Games/Unity of Command 2` and falls back to
`local-game-assets/`. Set `UOC_PARQUET_ROOT` to override `generated-parquet-assets/`.
See [local asset setup](docs/LOCAL_GAME_ASSETS.md).

For a memory-constrained Bevy build, limit Cargo parallelism and omit test
debug symbols for this invocation. This is the full workspace test suite.

```bash
CARGO_BUILD_JOBS=4 CARGO_PROFILE_TEST_DEBUG=0 ./scripts/dev python3 -u scripts/test_progress.py --mode full --heartbeat 10
```

The wrapper uses `nix print-dev-env --profile` with `.#default`. Nix keeps the
toolchain and native libraries alive through a local profile. Command runs
reuse the generated Bash environment in ignored `target/nix-dev/` without
contacting the daemon. Changes to `flake.nix`, `flake.lock` or `scripts/dev`
trigger a refresh. A default `cargo clean` also removes this cache. To force
a refresh without clearing Rust artifacts, remove only `target/nix-dev/inputs`.
Treat the generated shell file as local executable code and never copy it
between machines or restore it from untrusted build caches.

If initialization reports a read-only Nix cache or a denied daemon socket,
run `./scripts/dev cargo --version` once in a normal host terminal. Avoid
`--offline` until the shell has been realized. To diagnose the flake directly,
run `nix develop --no-write-lock-file .#default -c cargo --version`. The shell
already provides native dependencies. Avoid manually selecting store paths,
writing pkg-config files, or exporting machine-specific linker settings.

Unit tests cover projection creation / update / removal, stale and wrong-faction observations, failed-visibility clearing, action rejection without initialized authority and a trusted *test-only* mock of the whole bridge pipeline. The scenario adapter imports supported legacy fields, and simulation can prepare certified supply data from a battle snapshot. The public `StartTurn` command still returns `NotImplemented` while its remaining effects are open.

The [numerical kernel scope](docs/KERNEL_SCOPE.md) defines the Verus proof boundary. [Verification commands](docs/VERUS.md)

### Cranelift development builds

On x86_64 Linux, use the nightly Cranelift shell when LLVM code generation
slows down local iteration.

```sh
nix develop .#cranelift -c cargo build --locked -p uoc-game
nix develop .#cranelift -c python3 -u scripts/test_progress.py --mode full --heartbeat 5
```

This shell selects Cranelift for Cargo's development profile and stores its
artifacts under `target/cranelift`. Use `nix develop .#default` for stable
LLVM builds and runtime benchmarks. Use `nix develop .#verus` for kernel proofs.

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
- Distinct `PlayerObservation` and planner `FutureOverlay`; observation is projected from the explicit fog mask (source `VisibilityFaction`), and a missing mask yields no visible hexes rather than an omniscient view.
- Structured Bevy 0.20.1 runtime boundary and ordered stages; no gameplay rule is silently implemented.
- **v1.2 structural slice:** validated hex-map construction (cells, declared edges, reversible coordinate lookup, CSR topology), scenario validation, authoritative session bootstrap from a scenario, and faction-safe `observe` based on the verified `VisibilityFaction` rules.
- **v1.3 action-record lifecycle:** committed `ar_ord`/`ar_list` history inside the atomic delta, source-faithful `EndTurn` and `DeploymentEnd` phase transitions, full mutable-field patch coverage, and atomic rejection fixtures.

## Unimplemented

Legacy scenario file import (`main.yml`, `own/fow/playable.npz`, vector maps), `StartTurn`/`StartDeployment` side effects (weather, supply, HQ, objectives, fog refresh), movement/combat/supply rules, fog propagation, AI scoring, asset decoding, renderer, game/editor UI, snapshot codec. `ai-benchmark` intentionally exits nonzero until real behavior exists; `uoc-sim-cli --fixture synthetic-duel` inspects the structural slice only. Scenario bootstrap succeeds for a validated definition, but the resulting state is not yet playable.

## Check

```sh
python3 scripts/check_architecture.py
cargo fmt --all --check
cargo check --workspace
cargo test --workspace
```

Cargo `1.99.1` was used to verify the workspace in this environment. Source evidence is from the user-uploaded archive; the archive is NOT redistributed as part of this scaffold's license.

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

Original Mission implementations remain a source-informed baseline. New `crates/planning/src/strategy/` provides replaceable candidate/resource attribution, multi-mission scoring, bounded combination search and receding-horizon selection. See `docs/AI_STRATEGY_ARCHITECTURE.md` and `agent/AI_STRATEGY_TASK.md`. No tactical scoring or gameplay forward model is provided yet.

```sh
python3 -u scripts/test_progress.py --mode static
python3 -u scripts/test_progress.py --mode strategy --heartbeat 5
cargo check --workspace
cargo run -p uoc-ai-benchmark -- --profiles
```

## v1.2 validated scenario bootstrap

`ScenarioDefinition` is now structurally validated and can be materialized by
`SimulationSession::from_scenario` (turn 1, phase 0, source unit defaults, explicit fog
mask). `SimulationSession::observe` projects the mask with the verified `VisibilityFaction`
rules and hides enemy data on fogged cells. Hex maps can be built from explicit cells and
edges, converted to the typed CSR topology, and round-tripped between `HexId` and its
declared `(u, v)` coordinate.

Still missing: legacy asset import, start-of-game side effects (weather/supply/HQ/objective
initialization, fog refresh), fog propagation, and every gameplay rule.

```sh
cargo run -p uoc-sim-cli -- --fixture synthetic-duel
```

## v1.3 action-record lifecycle (M2)

Committed commands now carry the source `ar_ord`/`ar_list` bookkeeping inside one atomic
`StateDelta`, with undo restoring revision, RNG, history and all other fields. `EndTurn` and
`DeploymentEnd` implement the verified phase transitions; `StartTurn`/`StartDeployment`
remain explicit because their recomputation is still unported.
