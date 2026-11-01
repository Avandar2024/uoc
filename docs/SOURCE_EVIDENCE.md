# Recovered-source evidence and reliability ledger

**Source:** user-uploaded `decompiled.tar`, containing `decompiled/uoc2/`. Inventory: **272 Python files**, **90 with at least one `Failure:` marker**, **181 failure markers**. Affected files include central Game, Campaign, GameProxy and combat actions. These are *heuristic decompilation outputs*, not audited authoritative source.

The line numbers below refer to `.py` files INSIDE the archive. Do not silently infer behavior from a filename.

| Evidence | Source file / lines | Design consequence | Confidence |
|---|---|---|---|
| `Game.apply_action_record`: `ar_ord`, validation, dispatch by action type, stored action, apply, undo | `state/game/decompiled_game.py:811-848` | Ordered command gateway + revision + reversible journal | HIGH for existence; transactional semantics are redesign |
| Deployment, start turn, normal actions gated by decorators | `state/game/decompiled_game.py:43-89`, `:849-879` | PhaseKind and per-action phase eligibility | HIGH for broad distinction; detailed transition policy TBD |
| `action_move(unit_id, route)`, `action_combat(att_id,dfe_id)` | `state/game/decompiled_game.py:889-898` | Route payload MUST be full path, not only a target hex | HIGH |
| HQ, trucks, enroute, bridges, entrenchment actions | `state/game/decompiled_game.py:898-966` | Expanded GameAction inventory and rule modules | HIGH for API existence; parameter meaning TBD |
| Unit has `act_st`, `sup_st`, `xp`, `entr`, `supply`, `specs`, `hq_id`, `mp`, `ap`, `retreated` | `state/entities/decompiled_unit.py:38-69` | UnitState tracks combat/administrative resources | HIGH for field names; enums & invariants TBD |
| SupplySource and SupplyHub (truck/value) | `state/entities/decompiled_supply.py:10-143` | Source and hub distinct state | HIGH |
| Game static map, terrain, own/fow, units/hqs/supply/objectives maps | `state/gamelike/decompiled_gamelike.py:39-112` | Static map vs mutable ownership / fog / entity state | HIGH |
| Supply costs depend on roads/rail, bridges, weather, mountains, blocking stragglers | `state/game/decompiled_router_supply.py:14-94` | Separate edge features, dynamic bridges and logistics query inputs | MEDIUM: file contains failure markers elsewhere |
| `VisibilityFaction` hides enemy units and private fields; `VisibilityGod` exists | `state/proxy/decompiled_visibility.py:7-58` | Viewer-specific observation and anti-cheating AI boundary | HIGH |
| `GameProxy` enforces actor/player vs history/deployment/AI restrictions | `state/proxy/decompiled_game_proxy.py:24-119` | Command authorization is a separate gateway concern | MEDIUM: later file contains failures |
| `AI.tick` iterates configured missions; picks FutureState and returns action records | `state/ai/decompiled_ai.py:13-93` | Mission pipeline, incremental planner decisions | HIGH |
| `FutureState.derive_state` and parent overlay for units, HQs, trucks, bridges | `state/ai/decompiled_future_state.py:22-110` | Use copy-on-write/overlay planning states | HIGH for shape, not equivalence of our implementation |
| `FutureStateActions` records candidate actions, post-play checks | `state/ai/decompiled_future_state_actions.py:35-130` | Plan = conditional action sequence, not only one move | HIGH |
| Scenario metadata/variants/main.yml; ownership/FOW initial state | `state/scenario/decompiled_scenario.py:20-95` | ScenarioDefinition separate from GameState | HIGH |
| Campaign save/load, conferences, fronts, prestige across scenarios | `state/campaign/decompiled_campaign.py:46-150`, `:300-425` | Separate CampaignState and campaign outcome adapter | MEDIUM: many failures |
| WorldView uses view tiles, heightmaps, streamed visible tiles, animations | `common/decompiled_world_view.py:61-275`, `:758-781` | Visual map tile streaming + Bevy render plugin, independent of hex logic | MEDIUM: failure markers |
| GameChanges projects changed units/HQs/stragglers/supply/bridges | `state/game/actions/decompiled_game_changes.py:94-160` | Separate domain deltas from viewer-visible changes | MEDIUM |

## Critical source hazards

- `state/game/decompiled_game.py` has **13** failure markers including `Game.new`, indicating that constructor/control flow cannot be accepted as exact.
- `state/game/actions/decompiled___init__.py` includes a `Compilation Error` and visibly garbled action mapping; enumerate classes from imports and individual action files instead of trusting the dictionary.
- `state/game/decompiled_combat.py` and `state/game/actions/decompiled_combat.py` contain failed methods; do not reconstruct formulas from them without validation.
- `state/game/decompiled_router_supply.py` has multiple failed methods; numeric cost and tie-breaking behavior MUST be experimentally tested.
- `state/campaign/decompiled_campaign.py` has repeated failures; campaign economics/turn carryover are provisional.
- `state/ai/decompiled_future_state_entities.py` contains apparent inconsistencies (`entitymap` stores different value shapes); preserve conceptual idea, not implementation verbatim.
- Decompiled timestamps differ across files (some 2023, some 2025), so avoid assuming a single source revision for every module.

## Validation process

1. Record claim and source path/line in `docs/LEGACY_FEATURE_MATRIX.md`.
2. Mark each item `CONFIRMED_API`, `INFERRED`, `UNVERIFIED_RULE`, or `BROKEN_DECOMPILATION`.
3. Implement a fixture on a small invented, clearly labeled **test** map or legally obtained reference scenario.
4. Compare observable results between baseline reference and Rust for action eligibility, action record, state delta, visibility, turn progress, save/load.
5. Only promote a rule after a fixture; changes must include negative/edge cases and a reversible transition test.

No third-party proprietary code/assets are bundled in this scaffold. See `docs/source_audit.csv` and `docs/action_inventory.csv` for file-level failure counts.
