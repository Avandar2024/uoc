# v1.3 — M2 action-record lifecycle and phase transitions

Follows `agent/tasks.yaml` M2 and the source evidence in `SOURCE_EVIDENCE.md`.
No movement, combat or supply rule was added.

## Implemented

- **Ordinal and history.** `GameState` now owns the legacy `ar_list` as an ordered
  `Vec<ActionRecord>` (ordinal, actor, action) with `action_history()`. Every committed
  command appends its record inside the *same* atomic `StateDelta`, consuming the
  pre-command `ar_ord`; `EndTurn` and `EndDeployment` clear the list after applying, as in
  source, while the ordinal still advances.
- **Bootstrap correction.** Both `Game.new` branches call `apply_action_record`
  (`deployment_start` is decorated), so the initial state is ordinal 1 with one record in
  both the deployment and start-turn paths. The previous scaffold assumed ordinal 0 for
  deployment; that was wrong and is fixed.
- **Phase transitions.** `EndTurn` (`PlayingOnly`) advances the phase, wraps to the next
  turn, rejects completed games, and marks the next phase `AwaitingTurnStart`. On the last
  phase of `base_num_turns` it marks the game `Completed` (outcome scoring remains
  unported). `DeploymentEnd` (`DeploymentOnly`) marks the phasing faction `deployed`, moves
  to the next deployment phase when one remains, otherwise returns to phase 0 awaiting a
  start turn.
- **Actor/phase authorization.** Completed games reject every action before rule
  dispatch; the existing revision, active-faction, trusted-debug and phase-family gates are
  unchanged and covered by fixtures.
- **Full reversible patch coverage baseline.** Added `StatePatch::Faction` and
  `StatePatch::ActionHistory`; every mutable `GameState` field now has a patch. Immutable
  per-battle data (static map, `turn_sequence`, `deployment`, `num_turns`) is documented as
  non-patchable and validated once at bootstrap.
- **Scenario data.** `ScenarioParameters.turn_limit` was replaced by the source field
  `base_num_turns: u32`, validated positive and used as `Gamelike.num_turns`.

## Tests added (uoc-simulation)

- Commit appends the record with the pre-command ordinal; `undo_delta` restores revision,
  RNG, history and all other fields exactly.
- `EndTurn` advances phase → faction 2 / `AwaitingTurnStart`, keeps the turn, clears
  history, increments the ordinal, emits `TurnBoundary`, and undo restores the original.
- Completion on the last phase of `base_num_turns`, and rejection after completion.
- Wrong faction, stale revision and wrong phase are rejected without mutating state.
- `DeploymentEnd` marks only the phasing faction, advances through deployment phases, ends
  at phase 0 awaiting a start turn, and round-trips through undo.
- Deployment-phase `EndTurn` and non-deployment `DeploymentEnd` are rejected atomically.

## Deliberately not done

- `StartTurn` / `StartDeployment`: their `apply` methods recompute weather, supply, HQ and
  objective data, stragglers and fog. Porting only the scheduler flags would fake a started
  turn; they stay explicit `NotImplemented`.
- End-game outcome scoring, pending-HQ-upgrade gating (subsystem absent), public action undo
  (source `undo_possible` is false for these two actions), and all movement/combat/supply.

## Verification

`cargo fmt --all --check`, `cargo check --workspace`, `cargo test --workspace`, all
`scripts/check_*.py` gates, and `scripts/test_progress.py --mode full` were run with
Cargo 1.99.1. `cargo clippy --workspace --all-targets -- -D warnings` is not yet clean
workspace-wide: it reports 14 pre-existing warnings (dead code in simulation, collapsible
`if`s and a private-type warning in presentation/planning, complex types in rendering,
persistence lint). None are introduced by this change; fixing them is maintenance outside
this milestone.
