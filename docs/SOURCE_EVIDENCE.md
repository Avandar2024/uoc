# Recovered-source evidence and reliability ledger

`SetTrucks.check_action` rejects repeated UV positions, including entries with
zero deltas (`decompiled/uoc2/state/game/actions/decompiled_supply_hubs.py:113-116`).
The Rust boundary checks repeated `HexId`s, conditional on the gateway mapping
UV positions consistently. The mapping itself is **UNVERIFIED**. The action's
`apply` contains a decompilation failure marker (lines 155–157), so unique inputs
still return `NotImplemented` and no truck effects are committed.
The same source checks ownership for nonzero adjustments at lines 121–123.
The scaffold rejects an explicitly recorded enemy or neutral owner in input order,
continuing past confirmed owned withdrawal positions with a hub (lines 125–128);
missing ownership and earlier unresolved checks fail
closed. Whether legacy UV-to-HexId identity is preserved remains UNVERIFIED.
**Current hub connectivity (bytecode cross-check).** Do not port the indentation at
`decompiled/uoc2/state/game/decompiled_router_supply.py:182–203`: the enclosing
`_find_connected_supplies` has a control-flow failure marker. In the local
`lib/uoc2/state/game/router_supply.pyc` (SHA-256
`04b8925b566b75ad3bf4372afe3f9bcec8d207ca7fd0efef80624027fd85270d`),
CPython 3.11 `dis.get_instructions` on `RouterSupply._find_connected_supplies`
shows the membership test at offset 1714. A direct road connection stores the
hub at 1830 and jumps to the next hub at 1834. The **false** branch at 1716
jumps to `shortest_paths` at 1836; an empty result skips the store (2040 →
2888), while a nonempty result leads to the hub store at 2884. These are
alternative paths, not nested tests. This verifies branch structure, not route
costs or connected cells in any scenario. Bootstrap currently creates an empty
`supply_sources` map without evidence of completeness; absence there must not
be used to reject a friendly non-full hub. One direct-branch input is verified in original base assets under
`data/campaigns/france.usc/scenarios/advance_on_antwerp/` (no variant):
`supply_hubs.yml` hub 5 (Axis, 2 trucks) and `supply_sources.yml` source 19
(Axis, truck) both specify UV `[133,174]`. `main.yml:40` orders `[allies, axis]`;
indexing the original `own.npz:own` and `playable.npz:playable` at `[133,174]`
gives phase 1 and true. Thus at the unmodified initial snapshot this pair passes
the Axis source/hub filters, and the truck source itself supplies the road
connection key (no railway or shortest-path assumption). This is an input-based
prediction for an Axis router query, not a recorded result from a running game,
a first-turn player action, or proof of successful deployment. Still needed:
reference results, and road-linked/disconnected cases where mere distance from
a listed source cannot establish connectivity.

`SuppyHubReorg.check_action` requires a hub before checking ownership
(`decompiled/uoc2/state/game/actions/decompiled_supply_hubs.py:62-71`). The
Rust handler rejects a known non-owned location only when exactly one hub
is present. Missing hub data remains unimplemented unless the scenario supplied
a complete list; ambiguous hubs are invariant failures. Scenario input
can explicitly supply hubs, but the legacy file importer remains unimplemented.
Reorganization is implemented transactionally: one truck returns to delay zero
in deployment, or delay one/two in play for the stored supplied/unsupplied hub
state, and the hub is decremented or removed. See lines 72–86 and
`decompiled_gamelike.py:606-617`. The stored status is not the same as a fresh
router query: `decompiled_game.py:1571` sets it at start of turn. Bootstrap marks
it unknown because that computation is unimplemented, so ordinary playing
sessions still fail closed until authoritative data exists. A private preparation
helper can turn a complete trusted connected-hub set into reversible updates for
the active faction; it does not calculate that set or execute StartTurn. The existing
simulation has no materialized supply-router cache;
the transition emits `SupplyInvalidated` for future derived consumers.
The per-phase truck queue operations are readable in
`decompiled/uoc2/state/gamelike/decompiled_gamelike.py:588-605,612-633`:
out-of-range reads are zero, writes extend with zeroes, removal is capped, and
turn advancement merges the first two slots. `uoc-logistics::trucks` implements
these operations for nonnegative `u32` counts with checked overflow; the bounded
representation is an engineering choice, not a verified legacy limit. It is not
now used by deployment truck reorganization. Simulation stores
optional per-faction queues in `BattleResources`, which the existing reversible
resource patch covers; supplied scenario queues are copied and a missing queue
means unknown. Checkpoint export/restore
remain explicit `NotImplemented` until the queue is included in a versioned
authoritative codec. Delay 1/2 depends on a hub's `in_supply` at
lines 606–611, and router invalidation at 968–975; both integrations remain open.

The installed game at `/home/jyr/Games/Unity of Command 2` provides a
cross-check: `_packages/dlc9/data/campaigns/berlin.usc/scenarios/vistula_oder/`
`supply_hubs.yml:1-35` contains positive IDs, positions, faction, truck counts
and values; `main.yml:47-51` stores per-phase truck lists. These are observations
from one scenario, not proof of global limits. The global hub schema is instead
confirmed by `decompiled/uoc2/state/entities/data_validation/decompiled_supply.py:12-15`,
`decompiled/uoc2/state/decompiled_constants.py:22` and
`decompiled/tools/decompiled_data_validation.py:234`: ID >= 1, trucks 1–5,
value 0–100. Scenario validation enforces those bounds. Installed
`_packages/base/config/game.yml:63` supplies a range table, but it is configuration
data and has not been hard-coded or treated as a universal routing rule. The
typed parser in `uoc-scenario::supply_config` reads the selected YAML file and
requires each supported supply setting. The 5-entry shape is inferred from the
five-truck limit and the installed base config; the legacy constants validation
module has a compilation-failure marker, so its full schema is UNVERIFIED. The
caller must resolve package overrides; the parser does not merge them.

Supply-node step arithmetic and partial dominance are individually readable at
`decompiled/uoc2/state/game/decompiled_router_supply.py:96-116`, with `A` cost
threshold 3 in `decompiled/uoc2/state/decompiled_constants.py:21`.
`uoc-logistics::supply_label` implements these operations using bounded unsigned
values and explicit overflow errors. This does not validate edge costs, route
traversal, connectivity or source behavior outside that numeric domain.
`decompiled/tools/map/decompiled_terrain_types.py:26-29,51-70` describes
terrain identifiers and supply movement values 1–3, `A`, and `X`; its
initializer has a control-flow failure marker at line 48. The installed base
files `local-game-assets/_packages/base/config/terrain/terrain.yml` and
`t_*.yml` corroborate the data layout. `uoc-scenario::terrain_supply` reads a
caller-selected terrain directory with explicit unknown-vs-blocked handling.
The parser does not decode map rasters, merge package overrides, or implement
weather, traffic, bridge or ownership costs.
`decompiled/tools/map/decompiled_vector_map_base.py:389-400` loads `terrain`
and `undef_terrain` arrays from `game_data/terrain.npz`;
`decompiled_calculate_terrain.py:52-60` constructs a boolean undefined mask.
The numeric adapter reads these with `ndarray-npy` and rejects mismatched shapes.
It conservatively reports masked cells as undefined; no conclusion about their
gameplay impassability is implied. `decompiled_hexmap.py:30-62` gives the UV
neighbor table and bounds; `decompiled_vector_map_base.py:359,389-396` uses UV
to index terrain. `LegacyGrid` uses that explicit convention and creates a
scaffold-owned grid-local linear ID (not an original game identifier). The
installed `europe_10/map.yml` dimensions match `terrain.npz`, and an opt-in
test reads map metadata, raster and the base terrain table together. A separate
opt-in test also constructs CSR for that map and runs a bounded one-step search
with the selected base terrain costs; its zero disruption and unrestricted
ownership are synthetic test inputs, not game behavior. It currently
accepts trusted local files only:
the library's NPZ decode is not prebounded against oversized compressed input.
`decompiled_route_positions_backtrack.py:37-53` describes retaining incomparable
labels, but removes items from a list while iterating it. The standalone
`uoc-logistics::supply_frontier` intentionally removes *all* dominated labels;
its behavior differs from literal Python iteration when adjacent entries would
be skipped. This engineering choice and equal-label tie behavior are not claims
of equivalence to the original executable. `uoc-logistics::supply_search` now
uses this frontier over typed CSR topology with caller-provided sources, budgets
and edge costs. It is a bounded generic search, not the authoritative game supply
router: game-specific policy, data and connected-hub semantics remain unported.
`uoc-logistics::supply_cost` now implements the individually readable edge-cost
branches in `decompiled_router_supply.py:43-94`, driven by explicit terrain,
weather, straggler, barrier, bridge and traffic facts plus supplied config values.
The configured policy connects those steps to CSR search; a synthetic integration
test exercises that connection. It does not yet extract facts from `GameState`,
resolve road/river raster orientation, calculate connected hubs or start a turn.
The frontier additionally requires at least equal travelled distance to dominate:
otherwise pruning a lower-budget but farther label could change the field's
distance tie-break, especially after disruption saturates. This is an explicit
correctness choice and differs from the source's two-criterion dominance.
`DestinationSupplyPolicy` provides explicit pre-resolved per-destination costs,
and a synthetic test connects `LegacyGrid` geometry to the existing bounded
search. This is not a weather/traffic/ownership-aware game supply policy.
`supply_search::search_supply_field` projects the completed generic frontier
using the selection described in `decompiled_router_supply.py:117-123` (least
disruption, then greatest distance, remaining points plus one). Dominance can
discard candidates before projection, and equal-label ordering differs from the
legacy heap; this output is not a proof of legacy or gameplay equivalence.

**Source:** user-uploaded `decompiled.tar`, containing `decompiled/uoc2/`. Inventory: **272 Python files**, **90 with at least one `Failure:` marker**, **181 failure markers**. Affected files include central Game, Campaign, GameProxy and combat actions. These are *heuristic decompilation outputs*, not audited authoritative source.

The line numbers below refer to `.py` files INSIDE the archive. Do not silently infer behavior from a filename.

| Evidence | Source file / lines | Design consequence | Confidence |
|---|---|---|---|
| Faction fog projection uses a per-phase mask where `true` = hidden | `state/proxy/decompiled_visibility.py:20-40`; `state/gamelike/decompiled_ownership_methods.py:44-52` | `PlayerObservation` derives visible hexes as `not fow(viewer)`; own entities always visible; enemies only on clear cells | HIGH |
| `fow.npz` is explicit per-phase data; `own.npz` uses 255 for neutral | `state/gamelike/decompiled_gamelike.py:76-82`; `ownership_methods._fow_first_line` | Initial mask is scenario data, not a derived rule; propagation remains separate | HIGH for data shape |
| `turn_seq` is strictly two-phase; phasing/non-phasing are `[phase]`/`[1-phase]` | `state/gamelike/decompiled_gamelike.py:217-219`; `state/game/decompiled_game.py:793` | Scenario validation rejects faction counts other than two | HIGH |
| `Game.new` initialization and first action | `state/game/decompiled_game.py:124-135`, `:253-256`, `:861-881` | `turn=1`, `phase=0`; both branches call `apply_action_record`, so the first record consumes ordinal 0 and `ar_ord` becomes 1 | MEDIUM: `Game.new` has a failure marker; only individual assignments used |
| Decorated actions always record before applying | `state/game/decompiled_game.py:43-89`, `:811-848`, `:849-859` | `deployment_start`/`deployment_end` and every `@action` append a record and advance `ar_ord` | HIGH |
| `EndTurn`/`EndDeployment` clear the stored action list | `state/game/actions/decompiled_turn.py`, `decompiled_deployment.py` | Final history is empty but the ordinal still advances; the next phase is not started | HIGH |
| Unit constructor defaults and `ap_full = 3` | `state/entities/decompiled_unit.py:52-69`; `state/decompiled_constants.py:16-17,26` | Bootstrap unit fields; `mp` still needs the unit-type catalog | HIGH |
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

Original game assets under `local-game-assets/` are tracked separately through
Git LFS and retain their original licensing status. See `docs/source_audit.csv`
and `docs/action_inventory.csv` for file-level failure counts.
# Legacy hexside raster indices

`decompiled/tools/map/decompiled_hexmap.py:108-123` supplies parity-dependent
six-direction-to-`(u,v,t)` tables. `decompiled/tools/map/decompiled_vector_map_base.py:149-159,410-437,450-496`
uses these indices for the river, road, and rail rasters. Inspection of the
installed `europe_10/game_data` NPZ headers shows `(508, 373, 3)` arrays.
The spatial adapter follows the tables for adjacent cells and checks reciprocity.
At the outer boundary a table may produce a negative index; the adapter rejects
it instead of assuming NumPy negative-index wrapping is intended game behavior.
This boundary interpretation remains UNVERIFIED; no raster features or live
gameplay are inferred from the coordinate conversion alone.

`decompiled/tools/map/processing/decompiled_calculate_traffic.py:8-25` and
`decompiled/tools/map/processing/decompiled_calculate_rivers.py:49-70` show
that undefined arrays contain line identifiers. Traffic ambiguity is indexed
by hexside; river ambiguity is indexed by cell. The typed readers preserve
these values and the separate raw line and type arrays. They do not infer
live bridges, traffic changes, or the gameplay consequence of ambiguity.

Supply-specific edge interpretation follows
`decompiled/tools/map/decompiled_vector_map_base.py:461-466,486-496` and
`decompiled/uoc2/state/game/decompiled_router_supply.py:53-83`: wadi is ignored,
ridge and escarpment retain their distinct behavior, and rail takes priority
over roads. This is source-derived, not experimentally confirmed against the
original game. Unknown rasterization markers and unknown types fail closed;
live bridge, weather, ownership and other state must still be supplied.

Scenario `own.npz` and `playable.npz` are loaded at
`decompiled/uoc2/state/gamelike/decompiled_gamelike.py:72-93`. Ownership is a
turn-sequence index (`:959`), and 255 is initialized as unowned (`:90-91`).
The installed `tutorial_5` arrays contain `u8` ownership and boolean playable
cells with shape `(80,69)`. Imported arrays are initial scenario data only;
subsequent ownership must come from authoritative simulation transitions.
The simulation's internal supply adapter checks the current stored ownership
and playable mask before asking its supplied edge policy for a cost; it does
not yet construct a complete live terrain/weather/bridge policy or choose seeds.

`decompiled/tools/map/decompiled_vector_map_base.py:69-70,358-366` identifies
sea/coast and mountain/alpine terrain, and
`decompiled/uoc2/state/gamelike/decompiled_gamelike.py:900-907` excludes sea
from positionable cells. The selected terrain configuration's `sea_types`,
`MTN`, and `ALP` are read explicitly; absent or unknown classification fails.
The classification and map smoke test do not supply dynamic bridge or weather.

`decompiled/uoc2/state/gamelike/decompiled_gamelike.py:374-379` defines
blocking stragglers using the total step count, and
`decompiled/uoc2/state/decompiled_constants.py:23` gives the limit as three.
The simulation reads the typed current weather and straggler aggregate only
when their data is explicitly available; bootstrap still lacks both imports.

The internal `BattleEdgePolicy` composes selected terrain, vector arrays,
configuration and the current simulation weather and stragglers. It requires
an explicit bridge/city provider: source evidence for bridge precedence and
ruined cities is `decompiled/uoc2/state/gamelike/decompiled_map_objects.py:108-125,185-186`.
Automatic map-object import and lifecycle integration are not implemented, so
this is not yet connected to a production turn or a complete game router.

The state-backed provider now distinguishes complete map-object baselines from
unknown input and reads permanent bridge destruction, pontoon build state and
ruined cities from simulation state. The optional scenario input must already
contain a complete, validated baseline; conversion from original map object
coordinates and gameplay actions to mutate these objects remain unimplemented.

Map feature locations use YAML tiles (`decompiled/tools/map/decompiled_map_features.py:27-29,53-75,99-105`).
`decompiled/uoc2/state/gamelike/decompiled_map_objects.py:43-62` maps city
positions to cells and bridge positions to the nearest side. The explicit legacy
geometry follows `decompiled/tools/map/decompiled_hexmap.py:17-25,135-163,190-205,345-361`;
ambiguous or out-of-grid indices fail instead of applying negative-index wrapping.
The imported locations alone do not represent complete scene objects: playable
and sea filtering and scenario bridge/city overrides still need to be applied.
