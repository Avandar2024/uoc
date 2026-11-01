# Error architecture — v0.5

## Design goals

A specific Rust type must describe **which subsystem failed**. Never add a global
`EngineError` that erases domain semantics. Every public fallible operation should
return its owning crate's typed error (or a narrow function-specific error).

`thiserror = "2"` is used only to implement `Display`, `Error::source`, and `From`.
The derive adds standard error trait implementations without changing the enum shape; no stable Rust ABI is implied. No `anyhow` or
stringly typed errors in core libraries. Applications may elect to use `anyhow`
at the executable *outermost* boundary, not inside gameplay or ECS messages.

## Error classes and meaning

| Class | Examples | Expected behavior |
|---|---|---|
| User / rules | `SimulationError::Rejected(IllegalRoute)`, `InvalidPhase`, `PermissionDenied` | Reject command, no state mutation, optional localized UI feedback |
| Revision conflict | `StaleCommand` | Discard/reconcile stale input; never blindly auto-replay |
| No valid result | `Ok(None)` from `RouteSolver`, `Ok(None)` from `MissionPipeline` | Ordinary valid outcome, NOT an error |
| Incomplete port | `NotImplemented`, `UnverifiedCoordinates`, `AmbiguousCostOrder` | Fail closed, report missing capability, never fabricate output |
| Invalid external data | `ScenarioImportError::InvalidData`, `PersistenceError::InvalidFormat` | Reject load/import; carry input context only in trusted logging |
| Internal invariant | `InvalidPatch`, `InvariantViolation`, `TopologyError` on trusted input | Abort transaction, surface generic UI failure, detailed trusted diagnostics |
| Infrastructure / I/O | `Io { path, source }`, `AssetUnavailable` | Caller chooses retry, fallback, or hard failure; preserve `.source()` |

Note: `SimulationError::InvalidPhase` is retained for compatibility; new action-specific rules can use `SimulationError::Rejected(RuleRejection::InvalidPhase)` when appropriate. `PlanningError::Exhausted` is kept for compatibility with the prior scaffold.
A completed partial search should ultimately return a *typed search outcome*
(budget exhausted vs solution) rather than treating normal exhaustion as an exception.

## Crate-local error inventory

| Crate | Public error(s) |
|---|---|
| `domain` | `DomainError` |
| `observation` | `ObservationDataError` |
| `numerics` | `FieldError`, `GeometryError`, `DenseError` |
| `spatial` | `SpatialError`, `TopologyError`, `RoutingError` |
| `scenario` | `ScenarioImportError` |
| `logistics` | `LogisticsError` |
| `simulation` | `SimulationError`, `RuleRejection`, `ObservationError` |
| `campaign` | `CampaignError` |
| `planning` | `PlanningError`, `EvaluationError` |
| `persistence` | `PersistenceError` |
| `presentation` | `ProjectionError` |
| `runtime` | `RuntimeError` |
| `rendering` | `RenderingError`, `TerrainError` |
| `interface` | `InterfaceError` |
| `editor` | `EditorError` |

## Error direction is the dependency direction

```mermaid
flowchart LR
  Numerical[Numeric errors] --> Spatial[Spatial/Routing errors]
  Spatial --> Logistics[Logistics errors]
  Spatial --> Simulation[Simulation errors]
  Logistics --> Simulation
  Simulation --> Runtime[Trusted Runtime errors]
  Simulation --> Persistence[Persistence/replay errors]
  Simulation --> Sanitizer[Explicit error-code mapping]
  Sanitizer --> UI[Sanitized UiRejectCode]
  Observation[View data] --> Planning[Planning errors]
  Scenario[Scenario import errors] --> Editor[Editor errors]
```

`planning` and `presentation` **must not** depend on `simulation` just to import errors.
Error conversions with `#[from]` must follow the existing Cargo dependency graph.

## Security boundary

`SimulationError::InvalidPatch` and `InvariantViolation` are **internal failures**,
NOT user-rejected actions. The trusted `uoc-runtime::public_error_code` performs an
exhaustive match into a deliberately small public `UiRejectCode` enum.
**Never** expose raw `Display` strings or `source()` chains to unprivileged
Bevy UI, remote clients, logs visible to players, or AI observations.
`ObservationError` fails closed: a projection error cannot fall back to `GameState`.

A `#[from]` conversion preserves a source chain, but does not imply that
messages are safe for player display. Avoid storing full snapshots or secrets
as error fields. Keep stable serializable wire codes separate from diagnostics.

## Atomicity and determinism

Failed `execute()` / `apply_delta()` MUST leave `GameState` byte-for-byte
identical to its previous logical state (including RNG, revision, ownership,
supply and visibility). Error type is diagnostic and **not** part of the
deterministic transition result; do not use OS strings, clocks or noncanonical
maps in authoritative replay hashes.

For `apply_delta`, `InvalidPatch` means corruption or a programmer bug; it
must never be treated as `InvalidAction`. Do not retry it automatically.

## Agent implementation checklist

- Use `?` for propagation where a declared `#[from]` conversion exists.
- Otherwise use explicit `map_err` preserving meaningful context and sources.
- Never implement `From<SimulationError>` for an unprivileged UI response.
- Do not use `unwrap`, `expect`, panics, `Box<dyn Error>` or `String` as a
  library-level failure channel; test-only assertions are exempt.
- Avoid `NotImplemented` when an action is valid but cannot succeed; use a
  specific rule rejection or `Ok(None)` as appropriate.
- Tests must cover `source()` chains, denied actions preserving state, and
  hidden detail redaction at the runtime boundary.
- **Do not** invent mechanics or map unsupported legacy rules to success.

## Verification

```sh
python3 scripts/check_architecture.py
python3 scripts/check_error_contracts.py
cargo fmt --all --check
cargo check --workspace --all-features
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

`cargo check` may be unavailable in artifact-generation environments;
static checks are not a substitute for Rust compilation.
