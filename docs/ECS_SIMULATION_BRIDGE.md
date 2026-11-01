# Typed ECS ↔ Rust Simulation Contract (v0.7)

## Binding rule

`GameState` is a **unique authority** owned by `SimulationSession` in the private
`uoc-runtime::Authority` Resource. Bevy's display World is a *projection*, never
the domain model. The UI submits `GameAction` through `UiActionQueue`, which is
wrapped as a revisioned `ActionIntent` in an `ActionRequest` message. The trusted
runtime binds the faction, validates and commits through Simulation, emits a
sanitized `ActionOutcome`, then requests a faction-filtered `PlayerObservation`.
Only that observation crosses into `uoc-presentation`. `TrustedSimulationPort` is
a **private trait** in `uoc-runtime`, implemented by `SimulationSession`; test-only
adapters can exercise the bridge without faking gameplay rules.

```mermaid
flowchart LR
  UI[UiActionQueue] -->|GameAction| C[CollectInput]
  C -->|ActionRequest| T[Commit - private Authority]
  T -->|CommandStatus| UI2[UiFeedback]
  T -->|SimulationSession.observe| O[PublishObservation]
  O -->|PlayerObservation only| F[VisibleFrame]
  F --> P[Project ECS entities]
  P --> V[Render & animation]
  P -->|PresentationCue| V
```

## API contracts (all are present in code)

| Boundary | Payload | Ownership | Failure behavior |
|---|---|---|---|
| UI → runtime | `ActionRequest { RequestId, ActionIntent }` | Bevy buffered `Message`; request ID is not authentication | `ActionOutcome::Rejected` |
| runtime → UI | `ActionOutcome { id, CommandStatus }` | Buffered Message | Code-only; never display internal errors |
| runtime → view | `VisibleFrame::accept(PlayerObservation)` | owned, versioned Resource | reject stale/change viewer; clear on errors |
| view → ECS | `ProjectedObject + VisibleHex + ViewDetails` | ECS entities managed by private `ProjectionIndex` | update/create/despawn; no hidden fields |
| view → animation | `PresentationCue` | Buffered Message | derived from two *visible* snapshots only |
| AI → runtime (future) | `ActionIntent` | runtime issues `ai_seat` | same authority gate; no direct mutation |

## Schedule

`BridgeStage::{ CollectInput → Commit → PublishObservation → Project → Animate }`

Every System is in one set; the sets are chained centrally by PresentationPlugin.
Never assume independently registered Update systems execute in registration order.
Bevy 0.20 uses `MessageReader`/`MessageWriter` for buffered communication; `Event`
plus `On<T>` observers have different immediate semantics.

## Why not expose the delta?

`Transition` and `StateDelta` can contain hidden unit or intelligence data.
They remain in the trusted simulation/runtime chain and never enter Bevy
messages or view-only components. The only animation cue is inferred from
`PlayerObservation` before/after, and cannot represent unseen battlefield data.

## Invariants

1. `VisibleKey` is tagged: own unit vs enemy contact vs HQ vs objective. It never uses `Entity` as domain identity.
2. `VisibleFrame` rejects revisions going backwards, viewer switches and same-revision mutation; runtime clears when observation errors occur.
3. `ProjectionIndex` is private, so external plugins cannot directly change mappings (although any in-process plugin can mutate public display components).
4. A disappearing object produces `Disappeared`, not a reveal of hidden authoritative state. All cues derive solely from observations.
5. Uninitialized simulation remains uninitialized. No gameplay rule is fabricated to make integration tests pass.
6. Action identity/request ID is **not authorization**; faction is assigned by private Authority.
7. After a visibility failure the old projection is removed. Never reuse a previous frame to infer that it is still valid.

## Limits of compile-time enforcement

Bevy is an in-process ECS. Another plugin with access to the public `World`
can spawn fake display entities, inject messages, or replace public Resources.
Rust visibility and crate dependencies keep **authority** private, but they
cannot provide security isolation for arbitrary malicious plugins. Permission
and visibility logic still need runtime and property-based tests.

## Post-rule-implementation tests

- Multi-action processing: interleaved request IDs, stale revisions and expected per-action outcomes.
- Faction visibility changes: enemy discovery, concealment, and view clearing within the same frame.
- Observable movement: multiple frames, no hidden positions or domain events leaked to presentation.
- Reconnect/faction switch: clear old resources and entities before accepting new observation.
- Benchmark projection for large numbers of units, hexes and objectives; optimize only with measurements.

UI dispatches **one queued action per frame** so the next submitted intent uses the updated revision after commit. When no visible frame exists it rejects rather than retaining actions for accidental replay after reconnect.
