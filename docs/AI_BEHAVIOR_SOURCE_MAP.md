# AI behavior — decompiled source map

> **Scope:** source-informed behavior *framework*; no tactical heuristic, routing algorithm, combat probability, supply calculation or hidden-information inference is implemented. Original Python source is decompiled and may be incorrect. File paths below are relative to `decompiled/uoc2/` in the supplied archive. **`file_has_failure_marker` is a file-level warning, not a proof that every method fails.**

## Confirmed high-level orchestration

| Legacy behavior | Source evidence | Framework contract |
|---|---|---|
| AI initialization binds phase, campaign play level, proxy `GameData`, evaluation `Board`, mission sequence and statistics | `state/ai/decompiled_ai.py:13–29` | `MissionConfig`, `AiCoordinator`, `MissionPipeline`; stats API left TBD |
| `ai.yml` supplies **ordered** mission instances; filters by `play_levels` and loads per-level board parameters | `state/ai/decompiled_ai.py:30–50` | `MissionRegistration`, `MissionConfig::active_entries`; no guessed YAML schema |
| While a future action sequence exists, `tick()` issues its *next action* before searching another mission | `state/ai/decompiled_ai.py:51–60` | `AiCoordinator` holds `ActivePlan` and `Pending` |
| After previous sequence ends, refresh `GameData` and invalidate `Board` caches using `game_state_changes` | `state/ai/decompiled_ai.py:61–63,85–88`; `state/ai/evaluation/decompiled_board.py:30–41` | `ChangeTag`, `ChangeSet`, `BoardQuery::invalidate` |
| Walk missions in configuration order and take first future state with any action | `state/ai/decompiled_ai.py:63–88` | `MissionPipeline::select`, typed `MissionSearchOutcome` |
| Mission has `set_clean`, optionally `set_init_run_data`, `_INIT_RUN_DATA_ON`, `_RUN_IT_ONCE` | `state/ai/missions/decompiled_mission.py:7–35` | `RunPolicy`, `Mission::invalidate`; per-mission change mapping still unverified |
| FutureState overlays own units/HQs, truck counts, bridges, ownership hypotheses; supports derived states | `state/ai/decompiled_future_state.py:22–210` | `FutureOverlay`, `Hypothesis` (not authority) |
| FutureAction `check_skip`, `check_play`, `check_result`, `post_play` | `state/ai/decompiled_future_state_actions.py:35–54,68–112` | `PlannedStep`, `GuardEvaluator`, feedback gating and postconditions |
| Unit reservations tracked before first action and after actual execution | `state/ai/decompiled_future_state_actions.py:77–93`, `state/ai/decompiled_future_state.py:46–59` | `reserve_before_first`, `reserve_on_success` |
| Mission rewind restores game action-record ordinal, resets action queue and caches | `state/ai/decompiled_ai.py:91–107`; `state/ai/decompiled_future_state_actions.py:125–131` | **No planner-owned rollback**. Host must use trusted Simulation journal/replay when implemented |

## Behavior model

```text
Configured Mission order / play-level filter
  -> No currently active plan? Find first mission returning plan
  -> FutureOverlay/Playbooks/Route candidate construction (STUB)
  -> PlannedStep #0
  -> check_skip (optional), check_play (optional)
  -> AiPulse::Proposal (one GameAction + expected revision)
  -> Trusted runtime authenticates actor and asks Simulation to validate+commit
  -> ActionCommitFeedback (accepted/rejected)
  -> request fresh PlayerObservation after accepted revision
  -> check_result (optional), apply reservations on success
  -> PlannedStep #1 ...
  -> next mission when done / abort stale or invalid plan
  -> FinishedTurn only when all configured missions return NoCandidate
```

**Important semantic caveat:** `FinishedTurn` means no candidate was found, **not** authorization to inject `GameAction::EndTurn`. The host still owns that policy. The unported `check_*` conditions return `NotImplemented`, never default to true. Even if all optional checks are absent, Simulation always validates the action.

## Mission registration inventory

The decompiled `state/ai/missions/decompiled___init__.py:17` registers **23** configuration keys. The typed catalogue reproduces those keys exactly. The following classes exist in source but were **not** in that registration mapping: `RecaptureObjective`, `BreakEncirclement`, `EnrouteUnit`, `AttackInvader` (at least); do not silently append them to configured execution order. They may be called indirectly or from different versions; investigate separately.

See `crates/planning/src/catalog.rs` for the authoritative key ⇔ type ⇔ Python class ⇔ source file/line table and `crates/planning/src/missions/` for one explicit unimplemented handler per registered class.

## Division of AI responsibilities

| Layer | Provenance | Rust interface | Constraints |
|---|---|---|---|
| Environment facade | `ai/game_data.py`, `proxy/game_proxy.py` | `PlayerObservation` only; `ObservedBoard` | Some legacy access to `_game` is omniscient; never port as-is |
| Board evaluation | `ai/evaluation/board.py`, `objectives.py`, `targets.py`, `supply_network.py`, `fronts.py`, etc. | `BoardQuery`, `AnalysisKind`, typed domain assessments | Derived cache must invalidate on revision/visibility changes |
| Mission policy | `ai/missions/*` | `Mission::find_future_state` | One normal no-candidate result distinct from error |
| Tactical playbooks | `ai/playbook/attack_unit.py`, `clear_route.py`, `position_on.py`, `matching.py` | `Playbook` stubs | Position assignment, route-clearing, target selection are unimplemented |
| Route analysis | `ai/routers/*` | `AiRouteService`, `RouteRequest` | Uncertain paths explicit; no `petgraph` |
| Branch hypothesis | `ai/future_state.py`, `future_state_entities.py` | `FutureOverlay` | No real authority; owned/visible units only |
| Action staging | `ai/future_state_actions.py` | `PlannedStep`, `AiCoordinator` | One pending commit, no optimistic success |
| Action execution | `game/actions/*` | `uoc-runtime` → `uoc-simulation` | Always validate with actual authoritative state |

## Open, blocking source questions

- `ai.yml` **was not present in the supplied decompiled AI directory**. Exact mission order/parameters and play-level policies cannot be reconstructed from the registration dictionary alone.
- `missions/decompiled___init__.py` has `Failure: Different bytecode`; the mapping is strong structural evidence but verify against runtime config before claiming full accuracy.
- `playbook/decompiled_attack_unit.py` contains multiple failure markers and is syntactically invalid. Attack-search strategy must not be derived by copying its control flow.
- `game_data.py` and some mission source files have failed decompilation. Cross-check against original game behavior before writing strategic evaluation formulas.
- Unfiltered `AIProxy` / `Board` methods access real `_game` internals in places. Add a trusted, *sanitized* observation projection for any required visible map/ownership/supply data instead of importing `uoc-simulation` into planning.
- Original `get_next_action` can produce `SimpleNamespace` bare actions without explicit guard callbacks. The Rust `PlannedStep` represents those as an empty guard list but still relies on the simulation to authorize and validate them.
- The current coordinator conservatively interrupts on a `check_skip` match rather than silently playing the next action in the same frame. This is a deliberate, documented behavioral difference to be resolved after confirming source-side skip bookkeeping.
- Postcondition checks after a committed action must use a newly observed revision; the current implementation ensures at least that revision but does not prove the view contains enough detail.

## Boundaries

- Never add `uoc-simulation` or Bevy to `uoc-planning` dependencies.
- A `FutureOverlay` is untrusted and its route/combat predictions do not determine outcomes.
- `PlayerObservation` alone may be insufficient for some legacy analysis. Extend its **sanitized schema** with new visibility tests; never shortcut into live state.
- Avoid using floating-point heuristics for authoritative replay state. Planner-only scores need deterministic tiebreaking if reproducible AI behavior is required.

## Source-derived registered Mission behaviors (descriptions are not executable algorithms)

| Config key | Source intent | Once? | Reinitialize on | Source reliability |
|---|---|---|---|---|
| `objectives_static` | Leave units on not static positions | Yes | `(none declared)` | no file failure marker |
| `objectives_defend_place_unit` | Place units on not occupied objectives | Yes | `"ownership","fow","kill_enemy"` | no file failure marker |
| `objectives_defend_front_line` | Position units on the front line to prevent enemy movement toward objectives in the next turn. | Yes | `(none declared)` | no file failure marker |
| `objectives_defend_strategic` | Position units on strategic positions on enemy route to objectives | Yes | `"ownership","fow","kill_enemy"` | no file failure marker |
| `move_units_to_better_position` | Move units in the back to better position | Yes | `(none declared)` | no file failure marker |
| `clear_rail_cut` | Clear rail cut with a move | No | `(none declared)` | no file failure marker |
| `opportunistic_attack` | Opportunistic attack | No | `(none declared)` | no file failure marker |
| `opportunistic_move_and_attack` | Opportunistic move and attack | No | `(none declared)` | no file failure marker |
| `attack_targets` | Attack enemy units on targets | No | `"ownership","fow","kill_enemy"` | no file failure marker |
| `kill_targets` | Kill enemy units on targets | No | `"ownership","fow","kill_enemy"` | no file failure marker |
| `theater_asset_attacks` | Attack with theater assets | No | `(none declared)` | no file failure marker |
| `entrench_unit` | Entrench unit | No | `"ownership"` | file has failed fragments |
| `set_defense_markers` | Set defense markers to units | No | `(none declared)` | file has failed fragments |
| `add_security_unit` | Adds security unit on front line cover | No | `(none declared)` | file has failed fragments |
| `emergency_supply_unit` | Emergency supply unit | No | `(none declared)` | file has failed fragments |
| `deploy_hq` | Deploy disbanded HQs | No | `"ownership"` | file has failed fragments |
| `move_hq` | Move HQ into better position | No | `(none declared)` | file has failed fragments |
| `reorg_truck` | Reorg not needed trucks | No | `(none declared)` | no file failure marker |
| `deploy_truck` | Deploy not needed trucks | No | `(none declared)` | no file failure marker |
| `cut_enemy_supply` | Cut enemy supply | No | `(none declared)` | no file failure marker |
| `repair_bridge` | Repairs bridge on AI supply network | No | `(none declared)` | no file failure marker |
| `destroy_bridge` | Destroy bridge on enemy route to the objective(s), to obstruct movement | No | `(none declared)` | no file failure marker |
| `fix_entrenched_units` | Set entrenched units to be not movable | Yes | `(none declared)` | no file failure marker |

The `legacy_reinit_on` table reproduces class declarations only. The implementation wiring for `Mission.update_run_data_by_changes` is not established by `AI.tick()` alone; verify before treating it as the exact scheduling behavior.

## Fail-closed guard contract

`PlannedStep::new(action)` defaults to `GuardProvenance::Unverified`. `Plan::validate_shape()` rejects an unreviewed action plan. Once the source is inspected, a port may explicitly call `with_reviewed_guards("source path:line")` and populate the three callback categories; this is an auditable claim and **does not** exempt the action from Simulation validation. This blocks weak agents from accidentally using empty guard vectors as proof that `check_play`, `check_skip` and `check_result` were absent.

## Local battle opponent

The terminal's original basic opponent is independent of legacy tactical
implementations. The order and feedback contracts follow the orchestration
evidence in state/ai/decompiled_ai.py lines 51–88 and
state/ai/decompiled_future_state_actions.py lines 35–54 and 68–112.
The preferences below are original and UNVERIFIED against the source.

The host requests a fresh tactical PlayerObservation after each decision.
The active player's visible cells, own objective locations, friendly units,
visible contacts and one-step choices are the complete planning inputs.
The projection carries no enemy strength, odds, future RNG or fogged occupants.
The 23-key registry and the competitive policy's missing providers stay intact.

The terminal uses two existing mission identities in order. OpportunisticAttack
selects the first available adjacent pair by stable IDs. MoveUnitsToBetterPosition
moves at most once per unit, leaves units on their own objectives and prefers
a step reducing the UV Manhattan distance to an objective, then to a visible
contact. UV distance is a preference only. The simulation supplies the allowed
edges. With no known targets the mission tries one visible neighbor.

The coordinator proposes one step at a time. Guards require the friendly unit
to be active and the exact choice to remain visible. After a committed move
check the destination and remaining AP. After a committed attack check the
attacker's spent AP. Rejection retires only that choice for the current
revision. The next decision rebuilds the observation board. An exhausted
budget, missing evidence or infrastructure failure stops the host. Only a
FinishedTurn pulse lets the terminal choose EndTurn. This policy performs
no multi-step forward prediction or hidden-state sampling.
