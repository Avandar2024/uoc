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

## Approved migration plan for incremental projection

**Implemented through filtered snapshot differencing.** Runtime still publishes
a complete `PlayerObservation`. On acceptance, `VisibleFrame` validates and
orders its own copy by typed identity. `OrderedObservation::update_to` merges
consecutive views of one faction. The resulting `ObservationUpdate` contains
visible upserts, retired IDs, mask and intel differences. The frame owns the
session epoch alongside the update. No externally supplied delta is accepted.
AI continues to receive the original observation order.

Project checks epoch, generation, viewer and revision continuity. If the base
was skipped it rebuilds from the validated snapshot. Clearing the frame or
crossing a revision gap invalidates old identities. A deferred `ProjectionReset`
triggers the renderer observer before Animate consumes new buffered cues.
Overlays also check epoch. Terrain rechecks the mask when its generation
changes. Ordinary position and detail writes use independent `set_if_neq` calls.
Only presentation owns the projected components. An unexpected drop in entity
count triggers a rebuild. This check cannot detect arbitrary external edits
that preserve the count.

### Reproducible diagnostic

Run `CARGO_BUILD_JOBS=4 CARGO_PROFILE_TEST_DEBUG=0 ./scripts/dev python3 -u scripts/test_progress.py --mode projection --heartbeat 5 --timeout 600`.
The headless test uses 4,096 contacts and 40 frames after initial publication.
Times below are per-frame means from one local test-profile run. Update includes
the Bevy schedule and write counters. Input construction and GPU rendering
are excluded. These are diagnostic results, not CI timing thresholds.

| Case | Previous accept + update (ms) | Incremental accept + update (ms) |
| --- | ---: | ---: |
| Idle | 0 + 0.191 | 0 + 0.200 |
| One contact moves | 2.475 + 4.676 | 0.595 + 0.266 |
| Alternate full exposure and concealment | 1.251 + 5.804 | 0.391 + 4.860 |

Over 40 moves, position writes remained at 40 and detail writes fell from
40 to zero. The separate simulation fixture with 4,096 friendly units and
four cells measured about 0.10 ms per observation in both runs. Large-map
observation cost remains unmeasured. The simulation still scans the map
and units. This bridge cannot yet publish directly from committed patch hints.

### Migration checklist

#### 1. Establish a reference and measure the cost

Trace the path from `crates/simulation/src/observation.rs` through
`runtime/src/lib.rs::publish_observation` to `presentation/src/projection.rs`.
Runtime already skips unchanged viewer, revision and frame generation.
Measure observation construction, projection and ECS writes separately on
idle frames, single-unit changes and broad fog changes. Keep full
`PlayerObservation` as the correctness reference and the only AI input.

#### 2. Use Bevy change detection within the existing view boundary

Keep the existing BridgeStage order. During Project, reconcile accepted
snapshots by VisibleKey. Retain the private key-to-Entity index for identity
and removals. Write components only when values differ using `set_if_neq`.
Use `Added<T>` and `Changed<T>` for downstream visual work. Changed also
matches additions, so avoid emitting duplicate cues. Capture a disappearing
key before despawn. Apply deferred commands before systems that require the
new entities or cleared view. Keep buffered Messages for requests, outcomes
and ordered cues. Use Observer only for immediate, sanitized local effects.
Resource change detection cannot identify individual mutations inside the
session. Remove generation checks only after equivalent invalidation tests pass.

#### 3. Publish only changes visible to the current faction

Define an owned observation update in uoc-observation. Include viewer,
session epoch, base revision, resulting revision, visible upserts, retired
visible keys, and changes to visible hexes, intel and turn metadata.
First derive it by comparing two filtered observations. This reduces
projection work while still paying the full observation cost. Then optimize
inside simulation using committed patches as candidate hints. Re-evaluate
visibility for all affected objects and cells, including stationary units
revealed or concealed by fog. Fall back to a fresh full observation when
dependencies cannot be bounded. Never expose raw patches, hidden IDs,
hidden movement paths, removal reasons or privileged counts.

Runtime publishes after successful commit. Rejection leaves the view unchanged.
A hidden-only commit advances the revision with no visible effects. Validate
the entire update against the accepted session, viewer and base revision
before applying it. Maintain the same sanitized view read by UI and terrain.
On gaps, wrong scope, conflicting duplicates or failed visibility, discard
pending cues and clear projected entities and terrain before drawing.
Recover only from a validated full observation. Bootstrap, reconnect, restore,
undo and faction changes also require a fresh snapshot. Invalidate the old
session even when viewer and revision happen to match.

### Acceptance criteria

- Replay identical commands through full and incremental paths. Compare the
  complete faction view after every commit, including fog, intel and objectives.
- Test hidden-only moves, concealment without movement, rejection, duplicate
  delivery, missing updates, viewer switches and same-revision session replacement.
  An enemy entering fog emits only disappearance from its last visible position.
- Verify no stale entities or animation survive a failed publication, unchanged
  components avoid writes, and one visible move preserves entity identity.
- Run the repository full suite and bridge checks. Compare the step 1 measurements
  before claiming a speedup. Keep the snapshot fallback and existing crate boundaries.
