# Repository instructions for coding agents

This file is the authoritative instruction set. [`docs/README.md`](docs/README.md) indexes human-oriented and technical documentation; [`agent/README.md`](agent/README.md) indexes task contracts. Those indexes do not replace required reading below.

## Workflow and evidence

- Follow the applicable milestone in `agent/tasks.yaml`; do not implement unrelated gameplay. Check the working diff before potentially overlapping work.
- Read the contract documents relevant to files being changed, rather than pre-reading unrelated areas. The type, action, error, ECS, rendering, persistence, numerical, and AI gates below name those documents.
- Before implementing any command, read `docs/ACTION_CONTRACTS.md`; preserve every entry in `docs/action_inventory.csv` and run `python3 scripts/check_action_inventory.py`.
- For gameplay work read [Simulation rules](docs/SIMULATION_RULES.md). Project design governs gameplay. Document intentional changes and cover them with project fixtures. Preserve behavior during refactors.
- Use decompiled material as historical reference. Retain useful citations and label uncertain legacy claims `UNVERIFIED`. Require reference comparisons only for explicit parity claims or compatibility tasks. Ninety of 272 `uoc2` Python files have failure markers. Never execute extracted Python. Never guess imported formats, save schemas or asset rights.

## Invariants

- Preserve Game/Scenario/Campaign separation; action record and ordinal; deployment/turn phase; faction visibility; unit/HQ/stragglers/supply; mission-driven AI and future-state overlays.
- Only `uoc-simulation` owns mutable live battle state. `uoc-planning` has no simulation dependency and only consumes `uoc-observation::PlayerObservation`. Bevy View ECS has no authority over rule results.
- Rules are transactional: rejection leaves original state unchanged. Applying then undoing a successful delta restores all authoritative state, including revision, fog, stochastic state, and relevant caches.
- AI must not receive hidden enemy data through raw `GameState`. A debug omniscient viewer is distinct from a faction observer.
- `ScenarioDefinition` is input data, `GameState` is one battle, and `CampaignState` persists across battles. Do not fuse them.
- Prefer typed IDs, deterministic iteration where needed, and explicit errors. Avoid `unwrap()`/`todo!()` on active runtime paths. Explicit `NotImplemented` errors are acceptable in unported modules.
- Bevy is pinned to `0.20.1`; verify unfamiliar APIs against that version. Buffered Messages and observer Events differ; `Commands` are deferred.
- Do not copy game code/assets into this scaffold. Audit original software/data licenses separately.

## Area-specific mandatory gates

### Numerical, graph, and raster work

Read `docs/NUMERICAL_ARCHITECTURE.md` before implementing mathematical, graph, or raster code. Never introduce `petgraph`; use the project-owned typed CSR topology. The selected backend is `uoc-numerics` (`ndarray`, `nalgebra`, optional `faer`). Document project formulas and test their bounds and rounding. Identify any claims of legacy equivalence separately.

### Errors

Read `docs/ERROR_ARCHITECTURE.md` and `agent/ERRORS_TASK.md`. Use crate-specific `thiserror` types. Never expose privileged raw errors to UI/AI. Keep internal invariant failures separate from rule rejections.

### ECS, interface, and runtime

Read `docs/ECS_SIMULATION_BRIDGE.md` and `agent/ECS_BRIDGE_TASK.md`. Use `BridgeStage`; do not create a competing mutable ECS state mirror or put `GameState`, `StateDelta`, `Transition`, or `UnitState` into UI/render crates. Only runtime imports `SimulationSession`. `TrustedSimulationPort` is private to runtime; test adapters are test-only. Render decisions derive solely from `PlayerObservation`. Visibility failure clears all projected view objects; never reuse a stale frame. Use Bevy 0.20 buffered Messages, not an Inbox replacement. Run `scripts/check_bridge_contracts.py`.

### Rendering

Read `docs/RENDERING_ARCHITECTURE.md` before editing `crates/rendering`. Rendering consumes only sanitized presentation data and approved static metadata. No direct Simulation dependency, inferred HexId-to-geometry mapping, unknown coordinates, or partial terrain chunks without a validated fog mask. Reuse shared Bevy mesh/material handles. `DiagnosticRenderingPlugin` is not production visuals.

### Persistence

Before save/replay changes, read `docs/PERSISTENCE_ARCHITECTURE.md` and `agent/PERSISTENCE_TASK.md`. Only authoritative Simulation may mint committed checkpoint data; journal records derive from committed transitions. Preserve scenario/ruleset fingerprints, RNG, and fog-of-war. Use SQLite + CBOR + zstd + BLAKE3; never serialize `GameState` directly with serde. Unimplemented persistence operations must fail visibly.

### AI

Before AI changes, read `docs/AI_BEHAVIOR_SOURCE_MAP.md` and `agent/AI_BEHAVIOR_TASK.md`. Preserve `AI.tick`: ordered configured Missions, active future action sequence, real post-action feedback, conservative cache invalidation, and AI-owned reversible hypotheses (not authority). Exactly 23 registered legacy mission config keys are mapped; do not silently register absent classes or infer rules from decompiler failures. `uoc-planning` may depend only on observation and pure type/numerics dependencies, never simulation. Runtime `ai-support` is a typed protocol adapter, not a finished AI player. Run `./scripts/dev python3 -u scripts/test_progress.py --mode ai --heartbeat 5` and cite relevant project contracts or legacy evidence for compatibility claims.

Before strategy changes also read `docs/AI_STRATEGY_ARCHITECTURE.md` and `agent/AI_STRATEGY_TASK.md`. Preserve `LegacyFirstFit` and `CompetitiveDecision` behind `DecisionPolicy`. `MissingClaimResolver`, `MissingPlanEvaluator`, `MissingForwardModel`, and `MissingBeliefSampler` remain mandatory fail-closed placeholders, not production algorithms. Keep `--mode strategy` fast and observable; report Cargo status explicitly.

## Verification and reporting

Run commands through `./scripts/dev`. Run the check(s) applicable to changed code and report them; use the progress runner for tests. The static mode runs project contract checkers, while focused and full modes add Rust tests:

```sh
./scripts/dev python3 -u scripts/test_progress.py --mode static
./scripts/dev python3 -u scripts/test_progress.py --mode quick --heartbeat 5
./scripts/dev python3 -u scripts/test_progress.py --mode full --heartbeat 5
./scripts/dev cargo fmt --all --check
./scripts/dev cargo check --workspace --locked
```

Prefer focused tests locally and full tests at milestones. A cold Bevy compile can be slow; use bounded timeouts and retain progress output. Action inventory checking is mandatory for command work; area-specific checkers are mandatory for changes in their area.

Before implementing Verus work, read `docs/KERNEL_SCOPE.md`, `docs/VERUS.md`, and the relevant task. Keep explicit Cranelift and Verus shells for their workflows. If Nix cache/daemon access is denied, initialize with `./scripts/dev cargo --version` in a normal host terminal once, then resume through the wrapper. Never scan `/nix/store` for tools, hand-write pkg-config files, or pin absolute store paths.

Every completion report must state modified files, design basis, verified behavior versus assumptions, relevant evidence for any legacy claims, checks actually run, open risks, and the next milestone. If toolchain access is unavailable, say so; never imply Python static checks prove Rust compilation.
