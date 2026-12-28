# Open rule questions and legacy research

This table records gaps in our understanding of the reference game. For
[project gameplay](SIMULATION_RULES.md), document the chosen behavior in the
domain contract and use the fixture scenarios below with project expectations.
Keep unresolved legacy claims visible. Compatibility work still needs evidence
for the specific mapping or behavior it promises.

| Item | Relevant decompiled source | Why unresolved | Required fixture |
|---|---|---|---|
| Hex indexing vs UV, neighbor order | `tools/map/decompiled_hexmap.py:30-62`, `state/gamelike/*` | Explicit legacy grid uses source six-direction parity tables and scaffold-local linear IDs; tested roundtrips and adjacency. Original persistent ID mapping and world projection remain unverified. | Validate imported map/scenario references and rendering projection |
| Phase transitions and ar_ord replay | `state/game/game.py:811-900`, `state/game/actions/turn.py` | Incomplete start/end turn and deployment behavior | 2-faction start/deploy/end/undo trace |
| Move route MP/AP and ZoC | `state/game/actions/move.py`, `state/game/router_units.py` | Some decompilation failure markers | terrain, occupancy, river, ZoC route outcomes |
| Combat RNG and odds tables | `state/game/combat.py` | Explicit failure in combat run | fixed seed and inputs, compare casualties/retreat/suppression |
| Fog of war and hidden data | `state/proxy/visibility.py`, `state/proxy/game_proxy.py` | `VisibilityFaction` known but full visibility propagation TBD | two factions and concealment check |
| Multi-source supply path | `state/game/router_supply.py` | Cost rules and tie-breaking require verification | rail/port/bridge/trucks/weather/stragglers map |
| HQ straggler destinations | `state/game/actions/data_changes/decompiled_stragglers_changes.py:202-242,284-290` | UNVERIFIED. The combat_from_uv failure marker and conflicting candidate filters leave route ordering unresolved. | Compare destinations and unplaced counts for multiple pools, blocked hubs and full cells |
| HQ resources / force pools | `state/entities/hq.py`, `state/game/actions/hq_*` | Some methods incomplete; rules may be config-driven | command action and loss of CP fixtures |
| Card/theater/prepositioned effects | `state/game/actions/card.py`, `theater_assets.py`, etc. | Many variants, limited reliable specs | one example per action class |
| AI visibility and FutureState cost | `state/ai/ai.py`, `future_state.py`, `game_data.py` | Overlay not necessarily equivalent to authoritative simulation | mission action trace and negative hidden-data test |
| Campaign outcome transfers | `state/campaign/campaign.py` | High decompilation uncertainty | before/after scenario outcome + conference save |
| Reference data formats | `tools/serialization`, `tools/map/*` | Proprietary content/resources may be incomplete | legal miniature imported/exported test fixture |


## Resolved by direct source inspection

| Item | Source | Verified finding |
|---|---|---|
| `fow` array polarity | `state/proxy/decompiled_visibility.py:20-40`, `state/gamelike/decompiled_ownership_methods.py:44-52` | `true` = hidden. `is_uv_visible(uv) = not fow(viewer)(uv)`; own faction entities are always visible; enemy entities only on non-fogged cells. |
| Initial fog data | `state/gamelike/decompiled_gamelike.py:80` | `fow.npz` is loaded per phase; the mask is explicit scenario data, not a derived rule. Legacy propagation remains UNVERIFIED. |
| Faction count | `state/gamelike/decompiled_gamelike.py:217-219`, `state/game/decompiled_game.py:793` | The game is strictly two-phase: `phasing_faction = turn_seq[phase]`, `nonphasing_faction = turn_seq[1-phase]`. |
| Initial scheduler state | `state/game/decompiled_game.py:124-135`, `:253-256`, `:861-881` | `turn=1`, `phase=0`; both `deployment_start` and `start_turn` go through `apply_action_record`, so the first record consumes ordinal 0 and `ar_ord` becomes 1. |
| Unit field defaults | `state/entities/decompiled_unit.py:52-69`, `state/decompiled_constants.py:16-17,26` | `act_st=1`, `sup_st=0`, `xp=0`, `entr=0`, `supply=3`, `ap=ap_full=3`, `losses=0`, `ap_start_turn=True`, `retreated=0`, `supplied_by=0`, `hidden_defense=True`; `mp` comes from the unit-type catalog. |
| End-turn / deployment-end transitions | `state/game/actions/decompiled_turn.py`, `actions/decompiled_deployment.py` | `EndTurn` advances/wraps the phase and clears `ar_list`; `EndDeployment` marks the phasing faction deployed, clears `ar_list`, then advances to the next deployment phase or phase 0. The project also implements selected start-turn effects and scoring. Their legacy equivalence remains UNVERIFIED. |

## Still unresolved

- The project updates masks on movement, combat and turn start. Exact legacy
  sight, intel, air/naval effects and ownership boundaries remain UNVERIFIED.
- `own.npz` uses `255` for neutral. Our `initial_ownership` map stores only explicit entries; an absent hex is "unknown", not "neutral".
- The project uses explicit movement inputs, an opt-in combat model, live
  supply queries and objective settlement. Legacy costs, odds, HQ upgrade
  gating and scoring remain UNVERIFIED. The standalone deployment-start
  handler is still unavailable. See the [handler list](LEGACY_FEATURE_MATRIX.md#current-implementation-status).
- Only `base_num_turns` is modelled; the source also has `turn_len`, one-more-turn economics and campaign/variant overrides that are not represented yet.
- Public action undo is not exposed: source `undo_possible` is false for `EndTurn`/`EndDeployment`, so only the internal delta round trip is guaranteed and tested.

## Action-inventory follow-up

- Verify `action_start_turn(complete=False)` is replay/internal-only when `complete=true`; currently public seats reject `complete=true`.
- Determine actual `uvt` shape/orientation and implement a lossless parser; do not conflate it with `HexEdge`.
- Recover debug `objectives` schema before allowing the debug command through an internal capability.
- Signed truck deltas and canonical force-pool identifiers are mapped in `docs/ACTION_CONTRACTS.md`. Invalid out-of-range bulk input behavior remains UNVERIFIED (`decompiled_supply_hubs.py:155–176`).
- `SetTrucks` duplicate-position rejection follows
  `decompiled/uoc2/state/game/actions/decompiled_supply_hubs.py:113-116`;
  UV-to-HexId identity remains UNVERIFIED. The damaged `apply` nesting was resolved by read-only bytecode inspection (see `docs/ACTION_CONTRACTS.md`). Existing hubs use live connectivity and new sites use the bounded forward traffic search on validated scenario rasters.
- Truck reorganization requires a hub and owned location
  (`decompiled/uoc2/state/game/actions/decompiled_supply_hubs.py:62-71`).
  Deployment return at delay zero and playing return at delay one/two for
  stored supplied/unsupplied status are implemented from
  `decompiled_gamelike.py:606-617`. Populating that status and supply-router
  recomputation remain UNVERIFIED in later live turns. For initial bootstrap `SimulationSession::from_scenario_with_supply_network` accepts explicitly selected map rasters, terrain table and effective constants, resolves active hubs against the traffic network and stores their flags before the session is returned. This is not a live connectivity query during withdrawal. The lightweight constructor does not have those route inputs. The scenario reader supports
  legacy hub declarations. A missing in-memory hub is only definitive when
  scenario input is explicitly complete.
- Queue operations are implemented independently from
  `decompiled/uoc2/state/gamelike/decompiled_gamelike.py:588-633`. Bootstrap
  initializes a queue when scenario data provides it, and reorganization uses
  that queue. `SuppyHubReorg._changes` (supply_hubs.py:90–98) reports one truck for `phasing_faction` at current turn plus the increased slot index, independently of whether the last truck removed the hub. This is a trusted transition event, not a UI message. Authoritative queue persistence and live-turn hub `in_supply` updates remain open. `StartDeployment` and `StartTurn` both call `Game.set_supply_hubs_data` (game.py:1567–1571); the entity constructor default is not evidence of a supplied hub after either action.
- Supply-node step and partial-dominance semantics are implemented from
  `decompiled/uoc2/state/game/decompiled_router_supply.py:96-116`; the full
  router, input costs, connectivity and multi-label search remain UNVERIFIED.
- Supply YAML can now be read explicitly; verify package override merging and
  constants schema (`decompiled_game_constants_data_validation.py:6` has a
  compilation-failure marker) before using it for authoritative gameplay.
- A typed edge-cost function implements source-visible terrain, weather,
  traffic and bridge branches from `decompiled_router_supply.py:43-94`. Supplying
  complete authoritative map/edge facts and validating the whole router remain open.
- Terrain supply values can be read from an explicitly selected terrain
  directory. Map-specific terrain tables, raster IDs and overlay/override rules
  remain unverified; unknown codes must not be treated as impassable by default.
- Terrain NPZ arrays and undefined-mask polarity can be read through an explicit
  UV grid. Verify per-map terrain table resolution, package overrides, playable
  masks and dynamic edge costs before connecting the result to game rules.
- `decompiled_route_positions_backtrack.py:46-50` removes from the list being
  iterated; determine whether skipped dominated nodes are legacy behavior or a
  decompiler artifact before using the standalone frontier in gameplay.
- Confirm `uv` and `route` conversions from legacy coordinates to stable HexId.
- Verify each `@action`, `@deployment_phase`, and `@action_and_deployment` decorator's *full* authorization conditions.
# Legacy hexside boundary handling

Resolved for static vector sampling. The installed Python 3.11 bytecode
matches the local copies of tools/map/hexmap.pyc, tools/map/vector_map_base.pyc
and uoc2/state/gamelike/gamelike.pyc. Static inspection confirms that
HexMap.neighbours_to_uvt uses the side offsets directly and river, road and
rail lookups call NumPy item. See decompiled_hexmap.py lines 58–62 and
108–123, decompiled_vector_map_base.py lines 459–460 and 497–502, and
decompiled_gamelike.py lines 692–696 and 898–917 for beach and mask lookups.

For adjacent in-grid cells the only negative key is (-1, v, 0) for the
vertical edge from (0, v) to (0, v+1). Read the last column of the vector
array at (width-1, v, 0). This slot cannot represent an in-bounds pair
under the ordinary inverse because its two endpoints would lie at u=width.
Keep both real endpoints at u=0 and preserve all grid edges. Never use the
normalized sample address as an action coordinate or bridge override.

All 292 installed scenario playable.npz masks examined had zero playable
cells at u=0. This observation does not constrain imported maps. Gameplay
on a custom playable left column remains UNVERIFIED. The adapter retains
the scenario mask and rejects out-of-grid neighbors and nonadjacent pairs.
