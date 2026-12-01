# Source action contracts (63/63)

This document is normative for **structure**, not rule correctness.

## Invariants

1. Every method in `docs/action_inventory.csv` has exactly one `GameAction` variant, `ActionKind`, `ActionSpec`, and typed rule preparation stub.
2. `GameAction::kind()` and `ActionKind::spec()` are exhaustive Rust matches. No catch-all, no `LegacyUnmapped` escape hatch.
3. `ActionIntent` has private fields and **no actor**. `IssuedCommand` is minted inside `SimulationSession`.
4. A normal `PlayerSeat` cannot request `DebugEndGame`, and `StartTurn { complete: true }` is reserved because source's `complete` affects replay/schema handling.
5. Every **unported** action returns `SimulationError::NotImplemented("source_method")`; no default `Ok(())` or empty StateDelta. A pure stub has no other execution path. `action_deploy_truck`, `action_reorg_truck` and `action_set_trucks` are partial ports: they retain their named error for unsupported inputs. Ported actions are listed in `scripts/check_action_inventory.py` and must ship accepted/rejected + apply/undo fixtures.
6. Parameters `uv`, `route`, `uvt`, `trucks` are **not interchangeable**. `uv` is presently a `HexId` after parsing, routes hold all steps, `uvt` remains a separate raw 3-tuple, and `trucks` use **signed** deltas.
7. `action_start_turn` bypasses `@action` decorators in source; model as `StartTurnOnly`. Debug action uses `TrustedDebug` metadata. Other broad phase families follow recovered decorators. This does NOT substitute for exact action-specific permission checks.
8. `ActionSpec::source_parameters` preserves legacy parameter order, names and defaults; the typed Rust command representation is a new interface, not an exact Python/YAML wire codec.
9. Never expose full `GameState`, `StateDelta` or internal diagnostics to AI/UI.
10. Do not implement guessed formulas from damaged PyLingual output. Mark missing semantics in `docs/RULE_QUESTIONS.md`.

## Workflow for Agent

- Find method/line in `docs/action_inventory.csv` or `ActionKind::spec()`. With local reference files present, run `python3 scripts/check_action_inventory.py --source decompiled/uoc2/state/game/decompiled_game.py` to verify all inventory definition lines and signatures directly, and compare each decorated entry's phase family with its source decorator. `action_start_turn` and `action_debug_end_game` must remain undecorated; this check does not infer their phase policy. The reverse check flags unlisted or redefined `action_*` and `deployment_*` methods directly on `Game`, not methods on unrelated classes. This reads the reference as text, never imports it, and does not verify rule behavior.
- Locate corresponding stub under `crates/simulation/src/action_rules/`.
- Cross-check validation, action record and undo behavior in `decompiled/uoc2/state/game/actions/` and reference fixtures.
- Implement only the specific action. If it needs shared machinery, keep it inside Simulation and maintain `prepare` (pure) -> `commit` (atomic) separation.
- Add accepted/rejected + Apply/Undo fixtures before marking implemented.
- Run `python3 scripts/check_action_inventory.py`, `python3 scripts/check_architecture.py`, `cargo check --workspace`, `cargo test --workspace`.

`DeployTruck` rejects insufficient resources if the active faction has a known queue with no truck available now. Future slots do not count, and a missing queue is not a known empty queue (`decompiled_supply_hubs.py:11–15`, `decompiled_gamelike.py:592–599`). Only after confirming a truck is available does `DeployTruck` check the position. A mapped hex outside the initialized playable mask or explicitly classified as sea then rejects as non-positionable; inventory alone never authorizes deployment. After position, stragglers and ownership are confirmed, an existing hub with at least 5 trucks rejects as `SupplyHubFull` before the supply eligibility check (`decompiled_constants.py:22`, `decompiled_supply_hubs.py:24–30`). `SetTrucks` instead rejects that full site as `TruckPositionNotSupplied`: its earlier eligibility check requires membership in `traffic` or `hubs`. The router removes all existing hub positions from `traffic`, and `hubs` requires a below-capacity same-phase hub supplied **now** (`decompiled_router_supply.py:231–247`; `decompiled_supply_hubs.py:137–143`). This proves exclusion without computing a route. `get_supply_hubs_phase` also filters by the hub's own faction independently of hex control (`decompiled_gamelike.py:634–637`): a foreign hub on owned land is in neither candidate set. A friendly non-full hub's start-of-turn `in_supply` flag does not prove eligibility or ineligibility. `in_supply_now()` selects the hub faction's phase and tests membership in that router's connected hub table (`decompiled_supply.py:141–143`, `decompiled_gamelike.py:978–981`). Rust's `search_controlled_supply` does not build that table; neither a reachable hex nor an imported flag substitutes for it.

`SetTrucks` validates duplicate positions first. It checks nonzero allocations in order, continuing past a withdrawal on a known owned hex with one recorded hub. As in `ReorganizeTruck`, two hub records at that hex are an internal state invariant violation, not a player error; validation stops there. A negative change on a known owned hex with no hub rejects as `NoSupplyHub` only when the hub inventory is complete (`decompiled_supply_hubs.py:121–128`). Unknown ownership or incomplete inventory cannot prove this rejection. For additions, a mapped hex outside the initialized playable mask is necessarily non-positionable (`decompiled_gamelike.py:900–901`). A known sea cell is likewise non-positionable even inside the mask. Both actions use the scenario's static `TerrainCell.land_sea` classification; an unclassified cell is not presumed land. On confirmed playable land, a straggler map entry rejects either addition, without filtering by faction or strength (`decompiled_gamelike.py:373–374`, `decompiled_supply_hubs.py:18–22,134–138`). Without an entry, only a complete list proves absence. `DeployTruck` checks ownership after this absence is established; `SetTrucks` already checked ownership before positionability. Passing these checks does not establish supply eligibility. The handler stops rather than guessing those prerequisites. The bulk allocation effect is still unported.

## Explicit unresolved schema

- `LegacyUvt.t`: do not interpret as HexEdge direction without evidence.
- `DebugObjectivesUnresolved`: no public constructor; development tools must first recover its schema and create a privileged entry point.
- `UpgradeDescription`, `ForcePoolIdentifier` and `CardTypeTag`: wrapped strings pending validation against original catalogs.
- `uv` conversion and route shape: Rust uses validated logical hex IDs, original serializations need explicit adapters.
