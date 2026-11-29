# Type-enforced architecture (normative)

This document describes **Rust compile-time boundaries**. `docs/ARCHITECTURE.md` is explanatory only.

## Dependency DAG

```mermaid
flowchart LR
    D[domain: ActionIntent / IDs] --> S[simulation: private State + StateDelta]
    D --> O[observation: PlayerObservation]
    O --> P[planning: FutureOverlay / Plan]
    O --> V[presentation: VisibleFrame + ActionRequest]
    D --> V
    S --> H[runtime: PRIVATE Authority Resource]
    V --> H
    H --> GAME[game app]
    V --> UI[interface plugin]
    P -.-> H
```

Dotted planner→runtime is an intended *integration contract*, not a crate dependency: its `Plan` consists of untrusted `GameAction`s. AI should run behind a runtime-owned adapter, which will bind identity and commit requests one by one. The AI-to-runtime adapter is TODO; do not inject an AI Resource with access to GameState.

## Five authority levels (not interchangeable)

| Rust type | Who can construct it? | Who can receive it? | Forbidden operation |
| --- | --- | --- | --- |
| `GameAction` | UI, AI, tests | domain, runtime, simulation | Cannot change `GameState` |
| `ActionIntent` | UI and runtime from action + revision | presentation inbox, trusted runtime | Cannot set `ActionActor::System` |
| `IssuedCommand` | `SimulationSession` via borrowed `PlayerSeat` | private simulation rule engine, committed journal | Caller cannot supply `actor` field |
| `Validated` / `Prepared` | private `rules` module, in order | private `commit` only | Cannot commit unvalidated intent |
| `Transition` | private simulation `commit` | runtime / persistence | No external constructor, cannot forge patches |

There are two different outputs:

1. **Authority output:** `Transition { IssuedCommand, StateDelta, events }`. It contains privileged information. Keep inside trusted runtime / persistence. Its fields and delta mutation internals are private.
2. **Viewer output:** `PlayerObservation`. It is an **owned, sanitized DTO**, with separate `OwnUnitView` and minimal `EnemyContact`. The display layer and planner never receive full `UnitState`, `StateDelta`, `GameState` or `SimulationSession`.

`GameState` and internal patches may be cloned **inside** `uoc-simulation` for atomic commit/undo or trusted persistence. They are not runtime ECS resources. `uoc-planning` MUST NOT depend on `uoc-simulation`; `uoc-presentation` MUST NOT depend on it either. `uoc-runtime::Authority` is private; neither UI nor renderer can import its name.

## What the compiler rejects

```rust,ignore
// In uoc-planning or uoc-presentation:
use uoc_simulation::GameState;        // E0432/E0433: crate not a dependency

// In any external crate:
let forged = uoc_simulation::StateDelta {
    before_revision: 0, after_revision: 1, patches: vec![],
};                                    // E0451: private fields

let command = uoc_domain::ActionIntent {
    actor: uoc_domain::ActionActor::System,
    expected_revision: 0,
    action: uoc_domain::GameAction::EndTurn,
};                                    // E0560 / private fields

let authority = uoc_runtime::Authority; // E0603: private struct
```

**Do not weaken field visibility to satisfy agent-generated code.** Repair the caller's dependency direction instead. Examples in each crate's rustdoc use `compile_fail` to protect these public surfaces.

## Typestate inside simulation

The only executable chain is:

`ActionIntent → [PlayerSeat] → IssuedCommand → [authorize] → Validated → [prepare] → Prepared → [commit] → Transition`

`Validated` and `Prepared` have private fields and are in a private `rules` module. Only `commit` can call `apply_delta` and materialize a committed `Transition`. The module and `apply_delta` are private to the simulation crate. Gameplay eligibility and fog rules remain unimplemented, so the current implementation fails closed with `NotImplemented` instead of inventing behavior.

## Bevy systems

- **Untrusted producers:** UI/AI submit `ActionRequest` messages with `ActionIntent`.
- **Trusted consumer:** `uoc_runtime::commit_intents` calls `SimulationSession::player_seat(local_faction).submit(intent)`.
- **Filtered projection:** `uoc_runtime::publish_view` calls `session.observe(viewer)`, which projects the current authoritative fog mask using the verified `VisibilityFaction` rules and fails closed when the mask is absent. Fog propagation is not yet implemented.
- **View:** `uoc_presentation::VisibleFrame` is an owned sanitized snapshot; rendering queries it, never simulation.
- **Feedback:** `ActionOutcome` exposes only stable rejection codes. It does not expose privileged internal errors or transitions.

`uoc-runtime::Authority` is a **private Resource**. Do not move it to `uoc-presentation` or make its name/fields public.

## What types do NOT prove

These checks defend against accidental violations by coding agents. They are **not a security sandbox**: someone may edit `Cargo.toml`, add cross-crate dependencies, abuse `unsafe`, or alter trusted code. Run `scripts/check_architecture.py` in mandatory CI, forbid `unsafe_code`, and require review of runtime/simulation changes. Visibility correctness, session authentication, action legality, deterministic replay and GameState integrity are **semantic** properties requiring tests. In particular, `VisibleParts` is only a schema, not a proof that a caller correctly applied fog-of-war rules.

The runtime currently binds a local faction at trusted startup; **network authentication and faction enrollment are not implemented**. Never use this scaffold as a secure multiplayer authority.

## Change protocol

1. Before editing a crate, identify its allowed dependency surface in `scripts/check_architecture.py`.
2. Define inputs/outputs as owned DTOs or read-only references. No catch-all `Any`, `serde_json::Value`, cross-layer `World`, or raw `GameState` payloads.
3. If a new gameplay effect changes authority state, add its patch type and reversible tests **inside simulation**.
4. If a UI needs new information, add a *specific visible field* with a source reference and a fog-safe projection test. Never export `UnitState` directly.
5. Add negative `compile_fail` examples where the contract could regress.
6. Run checker, fmt, check, tests; record actual results.

## v0.7 executable bridge

The previous `IntentInbox` / `OutcomeInbox` resources are replaced by buffered
`ActionRequest` / `ActionOutcome` messages. The `VisibleFrame` resource has a
revision-and-viewer checked `accept` method, and `uoc-presentation::projection`
maintains a **private** `ProjectionIndex`. See `docs/ECS_SIMULATION_BRIDGE.md`.

Only runtime owns a `Box<dyn TrustedSimulationPort>`, and the trait itself is
private to runtime. The production implementation delegates to `SimulationSession`.
