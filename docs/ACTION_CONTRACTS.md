# Source action contracts (63/63)

This document is normative for **structure**, not rule correctness.

## Invariants

1. Every method in `docs/action_inventory.csv` has exactly one `GameAction` variant, `ActionKind`, `ActionSpec`, and typed rule preparation stub.
2. `GameAction::kind()` and `ActionKind::spec()` are exhaustive Rust matches. No catch-all, no `LegacyUnmapped` escape hatch.
3. `ActionIntent` has private fields and **no actor**. `IssuedCommand` is minted inside `SimulationSession`.
4. A normal `PlayerSeat` cannot request `DebugEndGame`, and `StartTurn { complete: true }` is reserved because source's `complete` affects replay/schema handling.
5. Every **unported** action returns `SimulationError::NotImplemented("source_method")`; no default `Ok(())` or empty StateDelta. Ported actions are listed in `scripts/check_action_inventory.py` and must ship accepted/rejected + apply/undo fixtures.
6. Parameters `uv`, `route`, `uvt`, `trucks` are **not interchangeable**. `uv` is presently a `HexId` after parsing, routes hold all steps, `uvt` remains a separate raw 3-tuple, and `trucks` use **signed** deltas.
7. `action_start_turn` bypasses `@action` decorators in source; model as `StartTurnOnly`. Debug action uses `TrustedDebug` metadata. Other broad phase families follow recovered decorators. This does NOT substitute for exact action-specific permission checks.
8. `ActionSpec::source_parameters` preserves legacy parameter order, names and defaults; the typed Rust command representation is a new interface, not an exact Python/YAML wire codec.
9. Never expose full `GameState`, `StateDelta` or internal diagnostics to AI/UI.
10. Do not implement guessed formulas from damaged PyLingual output. Mark missing semantics in `docs/RULE_QUESTIONS.md`.

## Workflow for Agent

- Find method/line in `docs/action_inventory.csv` or `ActionKind::spec()`.
- Locate corresponding stub under `crates/simulation/src/action_rules/`.
- Cross-check validation, action record and undo behavior in `decompiled/uoc2/state/game/actions/` and reference fixtures.
- Implement only the specific action. If it needs shared machinery, keep it inside Simulation and maintain `prepare` (pure) -> `commit` (atomic) separation.
- Add accepted/rejected + Apply/Undo fixtures before marking implemented.
- Run `python3 scripts/check_action_inventory.py`, `python3 scripts/check_architecture.py`, `cargo check --workspace`, `cargo test --workspace`.

## Explicit unresolved schema

- `LegacyUvt.t`: do not interpret as HexEdge direction without evidence.
- `DebugObjectivesUnresolved`: no public constructor; development tools must first recover its schema and create a privileged entry point.
- `UpgradeDescription`, `ForcePoolIdentifier` and `CardTypeTag`: wrapped strings pending validation against original catalogs.
- `uv` conversion and route shape: Rust uses validated logical hex IDs, original serializations need explicit adapters.
