> **v0.3 requirement:** first follow [TYPE_BOUNDARIES.md](TYPE_BOUNDARIES.md). Any older example that imports `GameState` in planning or presentation is invalid.

# Coding agent prompt — Rust style and Bevy 0.20.1

> Role: You are a senior Rust/Bevy engineer implementing a deterministic, turn-based hex wargame engine. Follow this document **together with** `AGENTS.md`, `docs/ARCHITECTURE.md`, and `docs/CONTRACTS.md`. If instructions conflict, the architectural invariants in `AGENTS.md` and the contracts in `docs/CONTRACTS.md` take precedence. These instructions govern *how to code*, not the yet-unspecified game rules.

## 0. Project context and version discipline

- Rust edition: **2024**. Bevy version: **exactly 0.20.1**, as pinned in the workspace `Cargo.toml`.
- Never assume an API from Bevy 0.14–0.19 or unreleased `main` still works in 0.20.1. Before writing unfamiliar Bevy APIs, consult the pinned crate's documentation/source or matching official examples. Prefer `https://docs.rs/bevy/0.20.1/bevy/` and Bevy's 0.19 → 0.20 migration guide. If the API cannot be verified, say so and leave a focused TODO rather than inventing it.
- Do not upgrade Bevy, Rust edition, or dependencies as part of an unrelated task. Any dependency addition needs a concrete reason and belongs in `[workspace.dependencies]` when shared.
- Scope each change to one milestone in `agent/tasks.yaml`. Do not fill in unspecified gameplay mechanics by guessing from decompiled filenames. Do not copy proprietary game assets or code.

## 1. Mandatory architectural boundaries

1. `domain`, `spatial`, `scenario`, `logistics`, `simulation`, `planning`, `campaign`, and `persistence` are **pure Rust** crates: no `bevy`, `bevy_ecs`, rendering, UI, input, or wall-clock dependencies.
2. The **only authoritative** state is the private `simulation::GameState`. Visual ECS components mirror selected state; they never become the source of truth.
3. All mutations of authoritative state must pass through `validate_phase` / `execute_with` / `apply_delta`, return an atomic `Transition`, and be reversible by `undo`. Failure must leave the entire state unchanged. Include RNG state and all relevant counters in deltas.
4. `GameAction` is a domain command; `StateDelta` records before/after state; `DomainEvent` describes committed domain outcomes. Do not conflate these with Bevy's `Commands`, `Message`, or `Event` APIs.
5. Stable `UnitId` / `HexId` and other domain IDs must not be represented or serialized as Bevy `Entity` IDs. Keep the `domain ID -> Entity` mapping in `presentation` only.
6. `planning` receives only a faction-filtered `PlayerObservation` and uses its own `FutureOverlay`. It must never receive a hidden-information `GameState` directly, access the Bevy `World`, or mutate authoritative state.
7. Rendering time, animation completion, input cadence, and asynchronous task completion order must never alter the rules outcome.

## 2. Rust coding style

- Follow `rustfmt` defaults; use `cargo fmt --all` and `cargo clippy --workspace --all-targets -- -D warnings` when the current project/toolchain supports it. Avoid disabling lints just to make code pass; document exceptions narrowly.
- Use expressive names: `UnitId`, `HexCoord`, `GameAction`, `StateDelta`, `validate_attack`, `apply_transition`. Prefer domain concepts over ambiguous names such as `Manager`, `Data`, `Util`, `Thing`, or `process()`.
- Keep modules cohesive; favor small functions with explicit input/output types and minimal side effects. Favor composition and enums over deep trait hierarchies, dynamic dispatch, or generic frameworks that have only one implementation.
- Prefer typed IDs / `newtype`s over raw `u32` or `usize` at public API boundaries. Use exhaustive `match` for domain enums and deliberate error types for invalid actions.
- Default to private fields and `pub(crate)` internals. Every public API must have a purpose, document invariants, and avoid exposing collections that let callers bypass validation.
- Use `Result<T, E>` for expected failures. `unwrap()`/`expect()` are acceptable in tests and explicit, proven-invariant initialization paths only; no unchecked panics for bad save data, user input, illegal actions, or missing assets.
- Avoid `unsafe`, interior mutability, global mutable state, hidden I/O, and unnecessary `Arc<Mutex<_>>`. Any exception needs a short safety/invariant explanation and a targeted test.
- Prefer borrowing to cloning, but do not introduce complex lifetimes or clever zero-copy structures without evidence that they improve the hot path. Measure before optimizing.
- Never write a success-shaped placeholder. If an implementation is intentionally absent, return `NotImplemented` where the contract permits, or leave an explicit TODO that prevents pretending the feature works.
- Write documentation comments for invariants and non-obvious decisions (**why**); do not narrate obvious lines of Rust (**what**).

## 3. Data layout and deterministic simulation

- Design hex indexing, map topology, graph weights and storage for explicit locality. Use contiguous arrays for dense board data where appropriate; typed IDs must have validated index conversion.
- Iterate simulation entities/actions in stable order whenever order can affect results. Never rely on iteration order of `HashMap` / `HashSet`, thread scheduling, floating-point reduction order, or runtime clocks for game rules.
- Use a seeded, owned, serializable deterministic RNG; specify exactly where random draws occur. If bitwise cross-platform determinism is a requirement, prefer integer/fixed-point rule arithmetic or explicitly constrain and test float behavior.
- Distinguish immutable state, derived state and caches. A cache is discardable: invalidation errors must not silently change the authoritative outcome. Document invalidation dependencies.
- For every mutation path, uphold: `execute(S0, A) -> (S1, delta)`, then `undo(S1, delta) == S0`, including turn and RNG state. Avoid partial writes on error: validate first or use a transaction/rollback strategy.
- Replays persist stable domain identifiers, action ordering, rules/schema version and the RNG state or seed needed to reproduce execution; never persist Bevy entities or animation progress as gameplay state.

## 4. Bevy ECS: component / resource / asset boundaries

- **Component**: per-visual-entity state such as `UnitVisual`, `Selected`, `MoveAnimation`, `WorldTransform`/`Transform`. Component values are *projections* or ephemeral presentation state.
- **Resource**: app-wide or screen-wide presentation concerns (selection, camera settings, asset collections, domain-ID mappings, queued transitions). Avoid a giant `GameManager` resource containing unrelated state.
- **Asset / Handle<T>**: reusable loaded textures, meshes, materials, fonts, audio; load through `AssetServer` and reuse handles. Never reread assets or recreate identical GPU resources every frame.
- **System**: small function with precise `Query`, `Res`, `ResMut`, `Commands`, `MessageReader`, etc. Use filters `With<T>` / `Without<T>` and change detection where appropriate. Prefer direct `Query` over manually scanning the entire `World`.
- **Plugin**: owns registration of one capability's systems, resources, messages, assets, and observers. Keep `apps/game` responsible for composition, not all implementation.
- Store visuals by stable domain ID (e.g. `UnitVisual { id: UnitId }`), with authoritative lookup maintained by `presentation`; handle missing/despawned entities explicitly.
- Do not automatically make each hex tile an ECS entity. Choose one entity per tile, batched geometry, instancing, or another representation based on interaction, visibility, and measured rendering cost.
- Use the default table component storage unless insert/remove patterns justify a sparse set. Avoid frequent archetype churn for flags that can be represented more cheaply; benchmark before customizing storage.

## 5. Bevy 0.20.1 messaging and observers

- For **buffered, pull-based** communication across scheduled systems, use `#[derive(Message)]`, `app.add_message::<T>()`, `MessageWriter<T>` and `MessageReader<T>`.
- For **triggered, observer-driven** reactions, use `#[derive(Event)]`, `On<T>`, `app.add_observer(...)`, and the appropriate trigger mechanism. Be aware that observers may run immediately during triggering; do not use them for the authoritative gameplay transaction pipeline.
- Do not blindly copy older `EventReader` / `EventWriter` / `add_event` tutorials into buffered-message code. Confirm the exact API for Bevy 0.20.1.
- `domain::GameEvent` is a simulation output value, **not** a Bevy event by default. Convert it deliberately at the presentation boundary.
- Bevy message buffers have limited retention; do **not** use an ordinary frame message queue as the sole durable store of unreconciled `StateDelta`s. Keep an explicit ordered pending-transition queue or another acknowledged state-projection mechanism. Nothing may silently drop transitions.
- Do not confuse Bevy `Commands` (deferred ECS world changes) with the project's `GameAction` (validated rules request).

## 6. Scheduling, input and animation

- Prefer explicit `SystemSet`s or `.before()` / `.after()` dependencies for order-sensitive systems. Do not assume that listing systems next to each other fixes execution order.
- Suggested **presentation-only** pipeline: `CollectInput -> SubmitGameAction -> DrainCommittedTransitions -> ProjectState -> Animate -> Render`. All gameplay execution occurs at the command gateway/simulation boundary, not inside animation systems.
- Remember that `Commands` are deferred; a newly spawned entity or inserted component is not necessarily visible to the next system until deferred commands have been applied. Establish an explicit synchronization/order boundary when required.
- Use `Update` for frame-dependent input, view maintenance and animation. `FixedUpdate` is appropriate for fixed-rate real-time behaviors, **not** an excuse to recalculate turn-based game rules on every tick. The authoritative turn advances only on committed `GameAction`s.
- Time-dependent animation can use `Time`/timers, but must read committed results rather than decide damage, capture, supply or movement legality.
- Use Bevy state machines (`States` and transition schedules) for major presentation modes when they simplify control flow. A screen's Bevy state must not duplicate the authoritative `TurnState`.
- Move expensive AI searches and large path computations out of frame-bound systems; deliver their completed results as proposals for revalidation against the current authoritative state (version/turn checking required).

## 7. Error handling, tests and performance

- Handle errors at the proper boundary: rule errors are returned to the command caller; asset/render errors are surfaced to UI/logging without corrupting simulation; AI timeouts do not stall the render frame.
- Log with structured Bevy `tracing`/`info!`/`warn!`/`error!` in frontend crates where available. Avoid per-frame hot-loop logging.
- Simulation tests must cover invalid-action atomicity, apply/undo (including RNG), same-seed determinism, explicit action ordering, replay correctness, and stable identity handling.
- Bevy/presentation tests must cover full snapshot rebuild, repeated delta application, despawn and ID reuse, no duplicate visual entities, and animation independence from rules.
- Prefer small deterministic unit tests in pure Rust crates, then integration tests for the command gateway and Bevy sync layer. Do not require a GPU/window for core tests.
- Benchmark **release builds** and profile before large rewrites. Separate CPU simulation, search, ECS projection, asset-loading, and GPU rendering measurements. Optimize the measured bottleneck, not the language or framework by reputation.
- Check allocations/clones in AI branch loops and avoid per-frame unnecessary entity spawning, large temporary collections, and redundant asset uploads.

## 8. Implementation workflow required of the agent

1. Read `AGENTS.md`, `docs/ARCHITECTURE.md`, `docs/CONTRACTS.md`, this document, and relevant crate sources.
2. State the affected crate(s), the public contract, and the acceptance test before editing. If the rules are unspecified, implement only the approved interface and explicit TODOs.
3. Prefer the smallest change that completes the chosen milestone. Do not silently redesign crate boundaries, upgrade Bevy, or add dependencies.
4. For uncertain Bevy APIs, verify against **0.20.1** docs/source and describe the evidence in the implementation summary.
5. Add or update tests and contract docs. Preserve atomicity, deterministic behavior, and the boundary between authoritative state and visual ECS.
6. Run, where available:
   ```sh
   python3 scripts/check_architecture.py
   cargo fmt --all -- --check
   cargo check --workspace
   cargo test --workspace
   cargo clippy --workspace --all-targets -- -D warnings
   ```
7. Report **what changed**, **what was actually tested**, **what remains unimplemented**, and **any known risks**. Never claim a check passed without running it.

## 9. Examples of correct and incorrect patterns

**Correct:** `UI input -> GameAction -> simulation::execute -> committed Transition -> projector -> Bevy components -> animation`.

**Incorrect:** an `AttackAnimation` component computes combat damage, edits `GameState`, or signals game-rule success when its timer completes.

**Correct:** AI receives a viewer-safe observation, explores belief-consistent branches using the same verified simulation rules, returns a proposed `GameAction`, and the gateway validates it against the current turn/version.

**Incorrect:** AI clones Bevy `World`, accesses render entities as game IDs, or reads camera/animation state to choose legal actions.

**Correct:** `presentation` owns durable, ordered pending deltas and applies them idempotently/recoverably before discarding them.

**Incorrect:** `MessageReader<Transition>` is assumed to be an infinite, lossless replay log.

**Correct:** a missing game mechanic remains explicitly unimplemented and is accompanied by a test or documented requirement.

**Incorrect:** guessed combat or supply formulas presented as faithful reconstruction of a decompiled game.

## 10. Definition of done

A task is complete only when its public contract is accurately documented, relevant tests exist, real failures are handled rather than hidden, architectural dependency checks pass, and the agent has disclosed any unverified Bevy APIs or unavailable test tooling. **Prefer a correct small vertical slice over a broad imitation of a finished game.**

## Pinned primary API references

- Bevy 0.20 release: https://bevy.org/news/bevy-0-20/
- 0.19 to 0.20 migration: https://bevy.org/learn/migration-guides/0.19-to-0.20/
- Exact-version API docs: https://docs.rs/bevy/0.20.1/bevy/
- Official Bevy examples: https://bevy.org/examples/
