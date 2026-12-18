**Action API gate:** Before implementing any command, read `docs/ACTION_CONTRACTS.md`. Preserve every entry in `docs/action_inventory.csv`; do not bypass typed command dispatch. `python3 scripts/check_action_inventory.py` is mandatory.

## Repository development shell

On this x86-64 NixOS workspace, run build and test commands through `./scripts/dev`
(e.g. `./scripts/dev cargo check --workspace --locked` and
`./scripts/dev python3 -u scripts/test_progress.py --mode full --heartbeat 5`).
Use the existing locked default flake. Never scan /nix/store for individual tools,
hand-write pkg-config files or pin absolute store paths. If the sandbox denies
the Nix cache or daemon, run `./scripts/dev cargo --version` with the required
host access once to populate the cache, then resume sandboxed commands. See the
README for refresh instructions. Keep explicit Cranelift and Verus shells for
their respective workflows.

# Type safety and numerical boundaries are non-negotiable gates

**Before implementing any mathematical, graph or raster code, read `docs/NUMERICAL_ARCHITECTURE.md`. Never introduce `petgraph`; use the project-owned typed CSR topology. The chosen computing backend is `uoc-numerics` (`ndarray`, `nalgebra`, optional `faer`). No unverified gameplay formulas.**

**Read `docs/TYPE_BOUNDARIES.md` and `agent/TYPE_SYSTEM_TASK.md` FIRST.** Public facade types are not general shortcuts. Cargo crate boundaries are part of the design. Do not widen private APIs or add forbidden direct dependencies just to make generated code compile.

# AGENTS — authoritative instruction order

1. Read `docs/SOURCE_EVIDENCE.md`, `docs/RULE_QUESTIONS.md`, and `docs/ARCHITECTURE.md` before changing architecture.
2. Read `docs/CONTRACTS.md`, `docs/BEVY_RUNTIME.md`, and `docs/CODING_GUIDELINES.md` before implementing Rust/Bevy.
3. Follow `agent/tasks.yaml`; do **not** implement unrelated gameplay when a task requests interfaces/tests only.
4. The uploaded `decompiled.tar` is evidence, NOT guaranteed correct source. 90 of the 272 `uoc2` Python files have PyLingual failure markers. Do not execute untrusted extracted Python code.
5. Preserve specific legacy concepts: Game/Scenario/Campaign separation; action record and ordinal; deployment/turn phase; faction visibility; unit/hq/stragglers/supply; mission-driven AI and future-state overlays.
6. Do not invent combat odds, move costs, supply thresholds, fog rules, turn order, save schemas, or asset licenses. Mark unresolved facts `UNVERIFIED` and link the source path/lines.
7. Only `uoc-simulation` owns mutable live battle state. `uoc-planning` has NO simulation dependency and only receives `uoc-observation::PlayerObservation`. Bevy View ECS has no authority over rule results.
8. Rules execute transactionally: reject => original state unchanged; successful delta/undo round trip restores all state, including revision, fog, stochastic state and caches-as-needed.
9. AI must not receive hidden enemy data via a raw `GameState`. A debug omniscient viewer is explicitly different from a faction observer.
10. `ScenarioDefinition` is input data, `GameState` is one battle, and `CampaignState` is persistent across battles. Do not fuse them.
11. Prefer typed IDs, deterministic iteration when needed, explicit errors, no `unwrap()`/`todo!()` on active runtime paths. Explicit NotImplemented errors are acceptable in unported modules.
12. Bevy pinned `0.20.1`; check official API docs before new API use. Buffered Messages and observer Events are different. Commands are deferred.
13. Run `python3 scripts/check_architecture.py`, `cargo fmt --all --check`, `cargo check --workspace`, and `cargo test --workspace` if Rust toolchain is available; report if not.
14. Do not copy redistributable-looking game code/assets into this scaffold. The code here is original interface scaffolding derived from structural analysis. Audit original software/data licenses separately.
15. Report: modified files; confirmed source evidence; inferred vs verified behavior; tests actually run; open risks; next milestone.

## Error policy (v0.5)

Read `docs/ERROR_ARCHITECTURE.md` and `agent/ERRORS_TASK.md`. Use crate-specific `thiserror` types; never propagate raw privileged errors to UI/AI. Keep internal invariant failures separate from rule rejections.

## ECS ↔ Pure Rust contract (v0.7)

MANDATORY: Read `docs/ECS_SIMULATION_BRIDGE.md` and `agent/ECS_BRIDGE_TASK.md` before editing any ECS, interface, or runtime code. Use `BridgeStage` for scheduling. Do not introduce a competing mutable state mirror in ECS or allow `GameState`, `StateDelta`, `Transition`, `UnitState` into UI/render crates. Only `runtime` imports `SimulationSession`. The `TrustedSimulationPort` is private to runtime and test adapters must stay test-only. Render decisions must derive solely from `PlayerObservation`. A visibility failure clears all projected view objects; never silently reuse a previous frame. Do not re-introduce Inbox resources in place of Bevy 0.20 buffered Messages. Run `scripts/check_bridge_contracts.py` in addition to the existing architecture/error/action checks.

## Rendering v0.8 and visible test progress

MANDATORY: Read `docs/RENDERING_ARCHITECTURE.md` before editing `crates/rendering`.
It may only consume sanitized presentation data and approved static render metadata. There is no `petgraph`, no direct Simulation dependency, no inferred HexId-to-geometry coordinate mapping, and no visibility of partial terrain chunks without a validated fog mask. Do not render unknown coordinates. Reuse shared Bevy mesh/material handles. `DiagnosticRenderingPlugin` is not production visuals.

Run tests through `python3 -u scripts/test_progress.py --mode static|quick|full` with heartbeat output; prefer focused tests locally, and use full tests at milestones. Do not suppress live progress output. A cold compilation may be slow without being an infinite loop; a bounded timeout and progress output are mandatory.

## Persistence rules (v0.9)

Before editing any save/replay code, read `docs/PERSISTENCE_ARCHITECTURE.md` and `agent/PERSISTENCE_TASK.md`. Only the authoritative Simulation session may mint committed checkpoint data. Encoded journal records must be derived from committed transitions. Preserve scenario and ruleset fingerprints, RNG and fog-of-war. SQLite + CBOR + zstd + BLAKE3; no direct serde for GameState. Unimplemented persistence operations must fail visibly.

## Mission-driven AI v1.0 (MANDATORY)

Before changing AI, read `docs/AI_BEHAVIOR_SOURCE_MAP.md` and `agent/AI_BEHAVIOR_TASK.md`. Preserve the `AI.tick` lifecycle: ordered configured Missions, active future action sequence, real post-action feedback, conservative cache invalidation and AI-owned reversible *hypotheses*, not authority. Precisely 23 legacy registered mission config keys are mapped; classes absent from that registration map must not be silently added. Do not translate decompiler failure markers into assumed gameplay rules. `uoc-planning` may only consume `uoc-observation` and other pure type/numerics dependencies, never `uoc-simulation`. In `uoc-runtime`, optional `ai-support` provides only a typed protocol adapter, NOT a finished AI player. Test with `python3 -u scripts/test_progress.py --mode ai --heartbeat 5` and include source evidence in changes.

## v1.1 AI strategy boundary

See `docs/AI_STRATEGY_ARCHITECTURE.md` and `agent/AI_STRATEGY_TASK.md`. Preserve both `LegacyFirstFit` and `CompetitiveDecision` behind `DecisionPolicy`. No planning dependency on simulation/Bevy. `MissingClaimResolver`, `MissingPlanEvaluator`, `MissingForwardModel` and `MissingBeliefSampler` are mandatory fail-closed placeholders, not acceptable production algorithms. Keep `--mode strategy` fast and observable, and report Cargo compile/test status explicitly.
