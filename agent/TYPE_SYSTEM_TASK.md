# Coding agent task: protect the capability boundaries

Implement ONLY the next typed port and make the following checks true before writing any gameplay mechanics.

## Rules that cannot be waived

- `uoc-planning` and `uoc-presentation` MUST NOT depend on `uoc-simulation`.
- `uoc-interface` MUST NOT depend on `uoc-simulation`, `uoc-runtime` or `uoc-persistence`.
- Never expose `GameState`, `SimulationSession`, `IssuedCommand`, `StateDelta`, `Transition` to a viewer/UI/AI API.
- Never widen `StatePatch`, `apply_delta`, `undo_delta`, `Validated`, `Prepared`, `Authority` visibility.
- Never introduce `ActionActor` or `System` role into `ActionIntent`.
- All incoming client operations are *proposals*. Only a session-borrowed seat can mint a committed action.
- Keep `PlayerObservation` owned and sanitized. `EnemyContact` must not embed authoritative `UnitState`.
- Fog *propagation* rules must be validated before changing the stored mask; the projection itself follows the verified `VisibilityFaction` rules and fails closed without a mask.
- Any violation: redesign the caller, not relax the boundary.

## Acceptance

1. `python3 scripts/check_architecture.py` passes.
2. `cargo fmt --all --check` passes.
3. `cargo check --workspace` passes.
4. `cargo test --workspace` passes, including `compile_fail` rustdoc examples.
5. `GameState` is never a Bevy Resource; an external user cannot construct `StateDelta` or a system command.
6. Action rejection leaves authoritative revision and state intact.
7. UI receives only enum rejection codes, never debug strings from hidden truth.

If toolchain unavailable, record that fact; never mark a Rust compile check as completed based on Python-only static validation.
