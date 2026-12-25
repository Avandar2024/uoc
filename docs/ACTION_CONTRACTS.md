# Source action contracts (63/63)

This document is normative for **structure**, not rule correctness.

## Invariants

1. Every method in `docs/action_inventory.csv` has exactly one `GameAction` variant, `ActionKind`, `ActionSpec`, and typed rule preparation stub.
2. `GameAction::kind()` and `ActionKind::spec()` are exhaustive Rust matches. No catch-all, no `LegacyUnmapped` escape hatch.
3. `ActionIntent` has private fields and **no actor**. `IssuedCommand` is minted inside `SimulationSession`.
4. A normal `PlayerSeat` cannot request `DebugEndGame`, and `StartTurn { complete: true }` is reserved because source's `complete` affects replay/schema handling.
5. Every **unported** action returns `SimulationError::NotImplemented("source_method")`; no default `Ok(())` or empty StateDelta. A pure stub has no other execution path. The six store, truck and air supply actions use `MissingActionInputs(ActionKind)` for incomplete authoritative inputs. The runtime maps this to a code-only internal failure. No action can supply missing catalog or routing facts through its payload. Ported actions are listed in `scripts/check_action_inventory.py` and must ship accepted/rejected + apply/undo fixtures.
6. Parameters `uv`, `route`, `uvt`, `trucks` are **not interchangeable**. `uv` is presently a `HexId` after parsing, routes hold all steps, `uvt` remains a separate raw 3-tuple, and `trucks` use **signed** deltas.
7. `action_start_turn` bypasses `@action` decorators in source; model as `StartTurnOnly`. Debug action uses `TrustedDebug` and `PlayingOnly` metadata. These two phase assignments are project policy, checked even without the reference file. Other broad phase families follow recovered decorators. This does NOT substitute for exact action-specific permission checks.
8. `ActionSpec::source_parameters` preserves legacy parameter order, names and defaults; the typed Rust command representation is a new interface, not an exact Python/YAML wire codec. Dispatcher patterns bind fields by their original names. Calls forward them after state and command in inventory order, including same-typed pairs such as att_id and dfe_id (decompiled_game.py:893).
9. Never expose full `GameState`, `StateDelta` or internal diagnostics to AI/UI.
10. Do not implement guessed formulas from damaged PyLingual output. Mark missing semantics in `docs/RULE_QUESTIONS.md`.

## Workflow for Agent

- Find method/line in `docs/action_inventory.csv` or `ActionKind::spec()`. With local reference files present, run `python3 scripts/check_action_inventory.py --source decompiled/uoc2/state/game/decompiled_game.py` to verify all inventory definition lines and signatures directly, and compare each decorated entry's phase family with its source decorator. `action_start_turn` and `action_debug_end_game` must remain undecorated; this check does not infer their phase policy. The reverse check flags unlisted or redefined `action_*` and `deployment_*` methods directly on `Game`, not methods on unrelated classes. This reads the reference as text, never imports it, and does not verify rule behavior.
- Locate corresponding stub under `crates/simulation/src/action_rules/`.
- Cross-check validation, action record and undo behavior in `decompiled/uoc2/state/game/actions/` and reference fixtures.
- Implement only the specific action. If it needs shared machinery, keep it inside Simulation and maintain `prepare` (pure) -> `commit` (atomic) separation.
- Add accepted/rejected + Apply/Undo fixtures before marking implemented.
- Run `python3 scripts/check_action_inventory.py`, `python3 scripts/check_architecture.py`, `cargo check --workspace`, `cargo test --workspace`.

## Trucks and supply hubs

All three commands prepare one ordered set of hub and queue changes. The following checks use the pre-command state. Sources are relative to `decompiled/uoc2/state/`.

| Command | Validation order |
|---|---|
| `DeployTruck` | Current stock, playable land, no stragglers, ownership, capacity, eligible position |
| `ReorganizeTruck` | Existing hub, ownership |
| `SetTrucks` | Unique hexes including zeros, then nonzero entries in request order. Check ownership before withdrawal presence or addition terrain, stragglers and eligibility. Check available trucks after the whole list. |

These priorities follow `game/actions/decompiled_supply_hubs.py:10–42,62–99,113–155`. An existing full hub rejects as `SupplyHubFull` for single deployment and `TruckPositionNotSupplied` for batch addition because the latter tests membership first. Known absence requires complete inputs. A missing queue differs from an empty queue.

- **Existing sites.** The current faction's non-full connected hubs qualify. Bootstrap and command preparation share the same router. Commands recompute direct and road connections once per request using current control, bridges and supply sources. A stored start-of-turn flag cannot prove current connectivity. Without rasters, a known owned hub with a complete source list can still prove a direct connection from the last eligible truck, rail or port declaration at that hex. Other lightweight cases fail closed.
- **New sites.** Start with rail positions and active truck, rail and port roots. Expand by unit distance over owned positionable traffic edges up to the effective road limit. Filter mountain, alpine, occupied and straggler sites at the destination. Do not block traversal through an otherwise valid intermediate site solely because a hub cannot be placed there. See `game/decompiled_router_supply.py:151–183,231–247` and `game/decompiled_router_traffic.py:7–47`. Attach complete inventories with `with_initial_stragglers` and `with_initial_prepositioned_assets`. An explicit empty inventory is meaningful.
- **Creation.** Allocate one above the current maximum ID (default zero) in application order. A removed maximum can be reused within the same batch. New hubs take the owner's faction, requested truck count, value 100 and initial stored supply true. See `gamelike/decompiled_gamelike.py:259–260,652–669` and `entities/decompiled_supply.py:117–125`.
- **Returns.** Deployment refunds enter slot zero and can fund the same batch. During play the stored supplied flag selects delay one or two. Remove an emptied hub. The first increased slot determines the reported return count and turn before the single debit. Read-only disassembly of `lib/uoc2/state/game/actions/supply_hubs.pyc`, `SetTrucks.apply` offsets 248–580 and 720–788, resolves damaged nesting. See also `gamelike/decompiled_gamelike.py:588–625` and `game/actions/decompiled_supply_hubs.py:155–201`. Empty and all-zero lists still record the command and invalidate supply.
- **Boundary.** Malformed allocations that would leave negative or over-capacity counts reject atomically. This enforces the entity bounds in `entities/decompiled_supply.py:129–138`. Exact legacy failure behavior for those invalid requests is UNVERIFIED in `game/actions/decompiled_supply_hubs.py:155–176`.

The installed St. Vith test uses explicit spare trucks and inventory fixtures. It checks live source loss, mixed removal and creation, ID reuse, blocked placements and reverse-order undo.

## Conference purchases

The trusted host attaches a battle-local budget and a `StoreCatalog` with the selected front, unit terms, specialist identities and effective experience costs. `with_card_budget` also works after routed scenario initialization. No campaign data is accepted from a player command. The adapter consumes decoded rows. Loading arbitrary campaign packages is separate.

1. Decode canonical step, equipment or specialist identifiers before target lookup. Both non-specialist forms request one step. The target's catalog determines nationality and equipment. Check the living unit and full supply. Elite purchases additionally require a placed assigned HQ and membership in its current area. An initial area is valid only at revision zero. No HQ action or CP is spent. See `game/decompiled_game.py:854–860`, `entities/decompiled_force_pool.py:135–170`, `entities/decompiled_unit.py:107–109`, `entities/decompiled_hq.py:466–471,1021–1024`.
2. Select the current conference's ordinary or elite inventory. Check step or specialist capacity, stock and prestige. Infantry comes from the unit nationality. Equipment and specialists can use parent stock. Price lookup prefers the unit nationality and takes its lowest price, falling back to the parent when allowed. Physical removal takes the cheapest eligible rows first, preserving order for ties. See `campaign/decompiled_campaign.py:1462–1471`, `entities/decompiled_force_pool.py:185–196,218–227,250–263,293–339,402–469,516–525`, `entities/decompiled_unit.py:510–525,592–607`.
3. Deployment adds active strength. Playing-phase elite purchases add suppressed steps or inactive specialists. For step purchases with experience at least 100, subtract the selected cost with a floor of 100. Specialist purchases leave experience unchanged. Rebuild the inactive loss order, preserve towing exclusions and emit a prestige event on nonzero spend. The unit, inventory and prestige undo together. See `game/actions/decompiled_store.py:8–121`, `entities/decompiled_unit.py:424–469` and base `config/game.yml:38–40`. The fixture uses base losses 20 and 5. The engine accepts effective overrides.

## Cards and theater assets

`action_change_card_position` and `action_recoup_card` operate on an explicitly attached battle-local campaign deck (`SimulationSession::from_scenario_with_cards`). A missing attachment is not an empty deck. Both require playing phase index zero, independently of faction identity. Moving checks source before destination, including a same-slot move, and preserves all card fields; position is represented by the map key. Recoup removes even a used card, but only an unused card causes a prestige event; the refund for a free card is zero. Both record the action and restore deck and budget on undo. Sources: `actions/decompiled_card.py:13–66`, `entities/decompiled_card.py:13–26`, `campaign/decompiled_campaign.py` (`get_card_at_position`, `recoup_card`, `undo_recoup`). The caller resolves catalog recoup values and starting prestige; this is not a campaign save importer.

`action_card_arty_prep` requires an unused `arty_prep` meta-type card at the given slot in playing phase index zero. It consumes a one-shot card or marks a persistent card used, sets the battle `arty_prep` flag, and emits a deck change. The check does not reject an already-set flag. Transactional undo restores its exact prior value (including repeated preparation), unlike blindly clearing it. Source: `decompiled_card.py` (`_BasePlayCard`, `ArtyPrep`) and `decompiled_game.py:1383–1388`. Combat effects and turn-start clearing belong to their respective actions, not to playing the card.

`action_play_card` uses the phase-zero deck check, rejects used cards and accepts the primary reward types `asset_1`, `uses_1` and `uses_3`. With a resolved secondary reward/asset pair it applies both in order to the first matching asset or appends a new entry. Finite total uses, capacity per turn, immediately available uses, and previously unavailable uses are separate counters. A total-use reward on unlimited stock leaves its counters unchanged but still plays the card and reports the reward. Deck and all counters undo together. Source: `actions/decompiled_card.py:92–156` and `decompiled_game.py:1297–1319`.

`action_add_pending_card` checks phase, occupied slot, then exact pending (type, optional unit) in order. It removes the first matching pair even when `Campaign.add_card` returns no card because the deck is full. Position zero requests the first free positive slot. An added card is free and unused; a nonzero reward unit is registered once per type, with a new tactical/divisional unit initialized only if absent. The pending list, unit records, and deck are explicit battle-local inputs, not campaign save persistence. Undo restores their exact prior values. Sources: `game/actions/decompiled_card.py:67–91`, `game/decompiled_game.py` (`remove_pending_card`), `campaign/decompiled_campaign.py` (`add_card`, `_add_card`, `set_tactical_campaign_unit`, `set_card_type_unit_id`), `state/decompiled_constants.py:18,39`.

`action_card_elite_store` plays a `store` meta-type card. For every participating front declaring the current conference, the ordinary store stays unchanged and the elite store is replaced by an independent copy of its rows at double price (including zero). With explicitly no active front the card is still consumed. It notifies the deck and placed HQs of the current faction; transaction undo restores the exact pre-action inventories. This does not implement elite-store purchases. Evidence: `actions/decompiled_card.py:244–267`, `campaign/decompiled_campaign.py:1477–1488`, `campaign/decompiled_conferences.py:100–106,177–183`, `gamelike/decompiled_gamelike.py:get_hqs_phase`.

`action_card_truck` checks the phase-zero unused `truck` card before its optional HQ target (zero denotes no HQ). Without a target it adds one truck to delay slot zero only. A targeted HQ must be friendly, placed, not already flagged, and meet the selected motor-pool action branch level; no CP is spent. It flags the HQ and grants a motor pool only to attached units without equipment, with AP neither none nor locked, and without any existing pool state. An empty eligible unit list is legal. The card, queue or HQ, and unit changes undo together. Sources: `actions/decompiled_card.py:157–208`, `entities/decompiled_hq.py` (`hq_units`, `can_use_motor_pool_flag`, `set_motor_pool_flag`), `entities/decompiled_unit.py:can_use_motor_pool`, `gamelike/decompiled_gamelike.py:did_unit_use_motor_pool`.

`action_card_espionage` plays an unused `espionage` card, clears the phasing faction's fog, intel markers and intel positions, and unmasks hidden defenses on opposing units with a defense flag (including units previously in fog). It does not alter ownership or capture supply sources: `Espionage` passes `ownership=None`, and `OwnershipChanges.changes` compares source capture status only when ownership changes. A faction-scoped visibility invalidation requires observers to recompute their normal filtered view. Engine delta rollback restores the previous state; the legacy action does not offer player undo. Sources: `actions/decompiled_card.py:Espionage`, `actions/data_changes/decompiled_ownership_changes.py:changes`, `gamelike/decompiled_gamelike.py:has_any_defense_flag`.

`action_long_range_recon` spends one available use of the phasing faction's first matching asset (and one finite total use). The center need not itself be land: at least one cell in the center plus legacy neighbors must be fogged playable land. Newly surveyed occupied cells become intel markers, empty cells intel positions; neither existing category is overwritten and fog itself is unchanged. A repeat survey can spend another use even without new intel. `with_recon_inputs` verifies explicit raster geometry against map cells rather than inferring adjacency from feature edges. No player undo; private transactional rollback restores both stock and intel. Evidence: `actions/decompiled_theater_assets.py:7–21,48–75`, `game/decompiled_game.py:is_long_range_recon_position`, `gamelike/decompiled_gamelike.py:positionable_neighbours`. For damaged `get_theater_asset_uses`, the `game.pyc` loop jumps back on a failed asset comparison; only a match returns `to_use` and exhaustion returns zero.

`action_air_supply` checks the active inventory before checking the target (existing, non-KIA, friendly, not already fully supplied). For placed units with all specialists active, only suppressed ordinary steps need recovery. The experience grades `xp // 100` have recovery budgets `[1,2,3,3]` (`decompiled_constants.py:14`); the non-mountain movement penalty on mountain terrain subtracts at most one. If the suppressed count fits even the smaller budget, all those steps recover regardless of loss ordering or terrain. Verified raster bootstrap retains per-hex relief, and a scenario can explicitly supply the unit catalog's mountain vs other movement classification. When these determine a positive budget, ordinary recovery is capped at that budget (ALP is not MTN). Unknown facts are not treated as plains or ordinary movement. Read-only disassembly of `lib/uoc2/state/entities/unit.pyc`, `_fully_supply_unit` offsets 438–452 and 596–636, confirms a post-decrement equality check with no pre-loop budget guard. Starting at zero therefore processes every eligible inactive entry, not zero entries. For ordinary steps unknown terrain is accepted only when both possible budgets give exactly the same result. `with_unit_losses` accepts the inactive subsequence of the starting loss queue and explicit tow-blocked specialist slots (roster indices). For decoded legacy inputs, `with_indexed_unit_losses` maps explicit, unit-local dictionary keys to roster slots without changing declaration or queue order, and filters the global `tow_sup` pairs by unit before resolving keys (`decompiled_unit.py:load_repair_specs`, `decompiled_game.py:get_unit_tow_sup_idxs`). `with_document_unit_losses` handles decoded `idx: null` rows: reserve all explicit indices first, then append missing rows in source order with the lowest remaining keys below the unit type's `max_spec`. Unlike the source's truncating `zip`, the adapter rejects excess rows rather than silently discarding specialists. Neither adapter reads YAML. Inactive specialists require that input. Recovery selects eligible entries in order, skipping tow-blocked entries without consuming budget. Emergency recovery rebuilds the inactive subsequence with ordinary steps first and remaining specialists in descending type order. This models only recovery, not the active loss ordering used by combat. Supply becomes 3 with `supplied_by=2`; previous supply 0 restores full AP and adds one MP, 1 restores AP only, 2 preserves both. One available use and one finite total use are spent atomically. Attach faction stocks with `with_theater_stocks` even without recon geometry. Phase-zero deck stock takes precedence. Missing terrain, movement or queue data fails closed when it could change recovery. Evidence: `decompiled_theater_assets.py:AirSupply`, `decompiled_game.py:spend_theater_asset`, `decompiled_unit.py:_fully_supply_unit,_create_loss_queue`.

`action_supply_emergency` checks HQ existence and phasing, resolved template action/branch level and CP, then a live attached target in the placed HQ's routed area, not already fully supplied. It spends the resolved CP cost and applies the shared emergency unit effect with `supplied_by=1`, without touching theater stock. `with_emergency_hq_inputs` supplies the resolved action and initial routed hex set only at revision zero; these inputs cannot establish current range or costs after another commit. The full input path, `from_scenario_with_routed_hqs`, retains immutable topology, classified terrain, traffic and crossings from validated rasters, plus the selected HQ range and template action terms. `with_supply_conditions` supplies decoded starting unit counters and cell weather. At each command revision the HQ routes from its current position against current ownership, weather and usable bridges, without supply disruption or stragglers. Loss order and towing come from the same unit recovery inputs as air supply; spending and recovery form one reversible commit. In a lightweight session missing decisive inputs remain unsupported, not player rejections. See `decompiled_router_hqs.py:hq_area_router` and `decompiled_route_positions.py:calculate_route,own_neighbors`. No geometric fallback or cross-revision reuse of an initial area. Sources: `decompiled_hq_action.py:HQAction`, `decompiled_hq_unit.py:HQUnitAction,SupplyEmergency`, `decompiled_hq.py:calc_unit_in_hq_range,_get_area,enough_cp_for_action` and `entities_view/decompiled_hq.py:HQMethodsMixin`.

## Explicit unresolved schema

- `LegacyUvt.t`: do not interpret as HexEdge direction without evidence.
- `DebugObjectivesUnresolved`: no public constructor; development tools must first recover its schema and create a privileged entry point.
- `ForcePoolIdentifier` and `CardTypeTag`: wrapped strings pending validation against original catalogs.
- `uv` conversion and route shape: Rust uses validated logical hex IDs, original serializations need explicit adapters.

## HQ orders, bridges, upgrades and enroute units

The trusted host attaches effective catalog data once via `SimulationSession::with_order_inputs`.
Sets are complete classifications. An omitted faction ZOC, movement allowance required
by a decision, or HQ area is unknown. Live command areas use the routed network.
The lightweight area provided by `with_emergency_hq_inputs` expires after revision zero.
The dispatcher's phase policy remains authoritative. All prices, flags, units and queue
effects commit and undo together. Source paths below are relative to `decompiled/uoc2/state`.

- `game/actions/decompiled_hq_action.py:10–64` and `decompiled_hq_unit.py:14–130`
  establish the phasing HQ, branch level, CP, attachment and range checks.
  Motor pool either grants availability or immediately consumes it at conversion AP.
  Supply dump preserves AP and MP only with oversupply. Entrenchment increments
  once below level two. The deployment exception skips only movement and full AP.
  Checked the short-circuit jumps in `lib/uoc2/state/entities/unit.pyc` as data
  because `entities/decompiled_unit.py:638–640` has a control-flow warning.
- No retreat, rearguard and elastic defense share the supplied, experienced,
  non-weak and unflagged predicates. Elastic defense additionally requires mobile
  armor on CLR, DES or HIL. The three orders remain distinct after commit.
  See `entities/decompiled_unit.py:81–103,607–640` and
  `entities_view/decompiled_unit.py:35–52`.
- Bridge repair and creation check both banks, including ownership-based enemy
  occupancy, ZOC and playable land. The UVT decoder uses validated raster geometry.
  Repair leaves the permanent crossing destroyed with a pending repair. Creation
  adds a pontoon under construction on river type 1 or 2. See
  `entities/decompiled_hq.py:1021–1034`, `game/decompiled_game.py:578–579`,
  `game/actions/decompiled_hq_bridge.py:10–51,93–112`,
  `gamelike/decompiled_map_objects.py:202–214,229–235` and
  `../tools/map/decompiled_vector_map_base.py:453–454`.
- HQ upgrade consumes the first group. CP upgrades increase current and maximum
  CP together. Specialization reduces the selected action cost and increments
  its counter. Free specialization requires zero prior uses. Prestige is offered
  only with fewer than three other choices. The host resolves eligible branch
  candidates and effective cost tables. The simulation indexes them using live
  counters. See `entities/decompiled_hq.py:546–580`,
  `game/actions/decompiled_hq_action.py:160–230` and
  `game/decompiled_game.py:1178–1198`. The jumps after pop(0) in
  `lib/uoc2/state/game/game.pyc` skip dictionary removal for a nonempty queue.
  Rejecting unaffordable choices follows the source enabled flag. The legacy
  command handler itself does not repeat that UI check.
- Enroute unit consumes a resolved record at an allowed, owned, playable vacant
  land cell. It resets supply, supplier, AP and MP and rebuilds inactive losses.
  New campaign membership is tracked within the battle. The host resolves
  campaign HQ allocation, renames and unit type changes before bootstrap.
  See `game/actions/decompiled_enroute.py:9–45` and
  `gamelike/decompiled_gamelike.py:334–368`.

UNVERIFIED for installed scenarios: automatic catalog and campaign import, ZOC
refresh in sessions without the combat model, objective notifications for repairs
(`game/actions/decompiled_hq_bridge.py:35–46`), and start-turn completion of
construction (`gamelike/decompiled_map_objects.py:236ff`). The tested scope is
one battle with explicit inputs, not campaign persistence or turn-start processing.

## Opt-in combat for M5

**UNVERIFIED against legacy gameplay.** These ten actions use an original model
approved for the portfolio project. The inventory confirms method signatures
at lines 890, 932, 947–953, 983–989, 995 and 1007 of the reference Game.
The failed reconstruction of _Combat.run at decompiled_combat.py line 468
supplies no evidence for these numbers. Tests exercise synthetic scenarios.

The trusted host sets OrderInputs.combat with a complete CSR topology, cover
ratings from 0 through 3, coastal cells, roads and impassable edges. It also
sets OrderInputs.rivers and per-HQ terms. Attach complete hub, bridge,
straggler, ownership and fog inputs, supply counters, recovery queues, and the
applicable HQ area and theater inventories. Call with_combat_seed(seed, objectives)
at revision zero. A missing queue, geometry or RNG configuration fails closed.
The session forecast preview_combat takes an ActionIntent, executes on a copy
and returns the active side's filtered observation. It spends no live resources.

| Action | Power and effects |
| --- | --- |
| Combat | Full strength with simultaneous counterfire |
| AssaultCrossing | 70% across a river without a usable bridge, with HQ authorization |
| SetPieceAttack | 150% with HQ authorization |
| Pindown | 80%, suppression only, defender loses movement, requires HQ |
| SuppressiveFire | 100%, all hits suppress plus one extra, requires HQ |
| NavalAssault | 120%, adjacent coastal land cells, spends naval_assault |
| AirAttack | 30, spends air_attack |
| SaturationStrike | 50 plus one suppression, spends saturation_strike |
| FlyingArtillery | 25, all hits suppress plus one extra, spends flying_artillery |
| NavalBombardment | 40, coast only, spends naval_bombardment |

Every unit attack spends full AP. HQ orders use the live branch, attachment,
range and CP checks. The defender must be a visible enemy. Each active step
contributes 6 plus experience grade and supply level. Each available specialist
adds 3. Each cover and entrenchment level adds 10% to defense. Integer odds
below 1/2, below 1, below 2 and at least 2 select the four rows in combat.rs.
The top two bits select a column. Each commit advances SplitMix64 four times
in fixed order for strike, counterfire, defender stragglers and attacker
stragglers. Unused slots are discarded. Each ordinary killed step uses the
corresponding hit bit of its side's straggler draw. Aggregates cap at three.

Active uncaptured specialists absorb hits in roster order before ordinary steps.
Death removes the slot and reindexes recovery and towing. Suppression appends
to the inactive queue. Only Combat, AssaultCrossing, SetPieceAttack and
NavalAssault allow counterfire, withdrawal and advance. A surviving defender
with at least as many suppressed as active steps tries one friendly vacant
land hex. NoRetreat forbids withdrawal. Rearguard allows threatened destinations
and blocks pursuit after withdrawal. Prefer safety, then road, then lowest
HexId. Destroyed bridges and unfinished pontoons cannot carry a retreat.
An advancing attacker takes ownership, objectives and hubs at the destination.
Captured hubs keep their trucks and start disconnected pending route resolution.
Overrun enemy stragglers are removed.

### Routed combat and post-combat state

Use with_routed_combat(orders, seed, objectives) after creating a session with
from_scenario_with_supply_network or from_scenario_with_routed_hqs. Supply
the initial stragglers, unit conditions, losses, applicable stocks and HQ terms
through the ordinary session builders. Leave orders.combat and orders.rivers
empty. The adapter reuses the validated supply topology and the terrain and
vector classification in uoc-logistics. Unit rosters, initial fog and catalogs
remain host inputs.

The following are original choices, UNVERIFIED against legacy rules.

- Cover is 0 on ordinary terrain, 2 in mountains and 3 in alpine terrain.
  Sea adjacency marks coast. Traffic includes rail, roads and dirt roads.
  Blocked terrain, OtherRiver and escarpments without traffic block movement.
  Minor and major rivers require a crossing or an assault.
- Before commit, stage the combat patches on an isolated snapshot. For each
  faction with hubs, resolve its rail and road connections against that
  snapshot. The resulting hub supply status also governs later truck return
  delays in this mode. Lightweight battles lack the routing data to reconnect
  a captured hub. Unit resupply remains a separate action.
- A placed unit with active steps or a placed HQ observes its cell and adjacent
  playable cells across unblocked edges. Compare the union of each faction's
  sight before and after combat. Update newly gained or lost cells only.
  Drop obsolete reconnaissance markers and positions on newly revealed cells.
  Preserve absent masks and the current action history's espionage reveal.
- In combat-enabled sessions, bridge orders and retreat selection derive enemy
  control from active units' outgoing CSR arcs and the current crossings.
  Destroyed bridges and unfinished pontoons cannot project control across rivers.
  Reversing a delta restores the inputs to the next query. Without combat
  enabled, bridge orders continue to require the host's enemy_zoc entry.

The installed St. Vith regression in supply_search.rs uses actual rasters,
ownership and supply records with two synthetic units, explicit fog and dry
weather. Run it through the control progress mode. It exercises capture, sight,
both factions' hub networks and complete rollback. Longer retreats, automatic
roster import, campaign effects and legacy parity remain outside this model.

## Campaign roster and the original movement and turn rules

The following local terminal uses the existing asset roots configured by
scripts/dev. The scenario must have its matching generated Parquet rasters.

```sh
./scripts/dev cargo run -p uoc-sim-cli --locked -- --battle _packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith
```

Use `show` for the active faction's units, visible contacts and numeric hex IDs.
Use `route UNIT HEX` to plan, `move UNIT HEX` to commit, or `attack UNIT ENEMY`
to fight. Use `deploy-end` during deployment. After `end`, the incoming seat
uses `start`. The last phase of the final turn ends the session. Use `quit`
to exit early. This local terminal switches seats and retains scrollback.

### Document inputs

ScenarioRasters::load_battle joins the scenario's units.yml placements with
the parent campaign's units.yml identities and the selected entity_types
catalog. A placement can provide its own type. Scenario UVs use the validated
LegacyGrid. The St. Vith scenario supplies act_st, sup_st, xp, entr, hq_id,
supply and specs. The campaign row for unit 5 selects ger_pzgr_dlc10. Its
catalog row specifies axis, mobile, move 5 and max_spec 2. HQ templates
provide faction. The scenario provides branch costs, levels, suppression
and maximum CP. Positional objectives use model.uv and player_faction.
The adapter reads source records as data only.

SimulationSession::from_battle_document consumes the resulting definition
and battle-local inputs. Unit type allowance, initial counters, specialist
rosters, HQ terms, objective ownership, faction assets and selected weather
are installed together. Callers supply initial stragglers and an HQ range
when the record leaves fixed_range empty. The terminal chooses seed zero,
range four, empty initial stragglers and the weather hint (dry when absent).
When no initial mask is attached the adapter explicitly constructs the original
one-ring sight mask for each side. Fresh inactive queues put ordinary steps
before specialists in roster order. They have no saved towing exclusions.

### Original gameplay policy

UNVERIFIED against legacy behavior. The API shapes for Move and StartTurn
come from the inventory at lines 890 and 861. The following choices apply
to the opt-in battle model.

- Move takes the origin followed by every destination. Deterministic Dijkstra
  and command preparation use the same directed CSR arcs. A road costs one MP.
  Other land costs one plus cover. Occupied unit cells, enemy HQs, fog,
  impassable edges, unusable river crossings, repeated cells and overspending
  reject the whole route. Visible enemies project control across open edges.
  Entering control ends movement. Direct travel between controlled cells is
  forbidden. Moving leaves one AP, which permits a subsequent attack, and
  removes entrenchment. Captures apply along the route. A single delta also
  refreshes visibility and hub connections.
- StartTurn accepts only the incoming faction in AwaitingTurnStart with
  complete=false. Construction finishes at the next phase boundary. Remove
  overrun stragglers before computing supply from the staged map. Routed
  sessions use a one-million candidate search budget. Field membership or
  a unit supply dump gives full supply. Otherwise lose one supply level.
  Lightweight sessions keep their initial supply counters. Weather stays
  fixed. Full supply recovers one eligible loss. At zero supply halve movement
  and HQ command points. Advance the active truck queue and replenish theater
  uses within total stock. Refresh defense orders, positional objective control,
  intel and sight. The regular command pipeline records one action and ordinal.
- The initial playing phase uses the imported starting counters. Later phases
  use StartTurn. Scenario variants, delayed reinforcements, save reconstruction
  and automatic weather changes remain outside this entry point. Timed goals
  settle at phase end as described below. The two commands remain in the
  inventory's partial category while legacy rule parity is unverified.

## Timed objectives and local opposition

Run the terminal against a computer opponent with the same installed data
roots as the two-player terminal.

```sh
./scripts/dev cargo run -p uoc-sim-cli --locked -- --vs-ai _packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith
```

The first faction belongs to the local player. The second uses the basic
opponent. Type `goals` to see the active seat's timed objectives, locations,
deadlines and status. Use `end` to pass control and `start` on your next
phase. Use `surrender` to concede or `quit` to leave without scoring.
The computer-opponent terminal displays the local player's objectives at
completion. The hot-seat terminal displays both factions' objectives.

The installed St. Vith scenario has eight rounds. This terminal smoke run
passes every local phase and lets the opponent act through final scoring.

```sh
{ printf 'show\ngoals\nend\n'; for i in {2..8}; do printf 'start\nend\n'; done; } |
  ./scripts/dev cargo run -p uoc-sim-cli --locked -- --vs-ai _packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith
```

Some referenced unit types omit `max_spec`. For the original battle entry
point, their placed roster determines the capacity, with no spare slots.
The legacy default is UNVERIFIED. St. Vith's supply dump list also includes
campaign units 74 and 75, which have no starting placement. The importer
loads flags for placed units and validates unplaced IDs against the campaign
roster.

St. Vith objectives.yml records take and take_hold, model.turns, model.hold,
primary and player_faction. Its rewards include hq_upgrade, supply,
specialist and a truck_axis card. The following interpretations are original
and UNVERIFIED against legacy behavior.

- Sample ownership at phase end. Take credits the designated side at its own
  phase end through the inclusive deadline. A credited take stays achieved.
  Take_hold starts on the same criterion. Positive holds count consecutive
  own phase ends, including the capture. A value of -1 requires control
  through the last phase. Losing control at a phase end resets the hold.
  A new qualifying capture must still meet the deadline.
- Settle rewards once on entering Achieved. Add ten to the faction supply
  value with a ceiling of 100. Convert a truck card into one
  immediately available truck. Each HQ upgrade raises the next phase's
  placed HQ capacities by one permanently. A specialist enters a FIFO reserve.
  On later starts each fully supplied active unit with a spare slot may receive
  one in unit ID order. Unused entries remain in reserve. These conversions
  do not change any campaign files. Unsupported cards fail during import.
- On the final phase, the first side wins by achieving all its primary goals.
  If there are none, use all its goals. When only the second side has goals,
  the first wins if the second fails to achieve all of them. A battle with
  no scored objectives can end without an outcome. A surrender records the
  conceding faction. Timed games reject premature EndGame commands.
- Status and reward entries share the EndTurn delta. Deferred allocations
  share the subsequent StartTurn delta. Undo follows reverse commit order.

### Sonnenwende objective inputs

DLC10 ardennes.usc/scenarios/sonnenwende/objectives.yml declares five
explicit prestige rewards of 30 and a unit_kill goal with turns -1 for
unit 289. Its specialist reward is ger_red_arty_dlc10. See also
state/entities/decompiled_objective_models.py:270–301 and
decompiled_objective_rewards.py:93–97 for the target and reward formats.

The local battle model settles these goals at EndTurn. Zero active and
suppressed steps plus removal from the map represent a kill. A deadline
of -1 lasts through the scenario's last round. Positive deadlines include
both phases of that round. The terminal reports cumulative explicit rewards
for the viewing seat. A phase-zero deck, if attached, receives that side's
prestige in the same delta. The specialist follows the existing reserve
policy. No campaign files change. Legacy timing and additional campaign
score bonuses (decompiled_objective.py:118–138) remain UNVERIFIED.

### Cherbourg objective cards

DLC10 ardennes.usc/scenarios/cherbourg/objectives.yml grants the first seat
tactical_para_german, truck_axis and air_supply_axis. The first card uses
unit 753 from ardennes.usc/main.yml card_type_units. Resolve an omitted unit
through that campaign table and validate its faction against the unit catalog.
See state/entities/decompiled_objective_rewards.py:45–61 and
state/campaign/decompiled_campaign_doc.py get_card_type_unit_id.

For standalone battles, the two non-truck cards enter a fresh local deck
as free, unused cards in the EndTurn delta. The first seat's initial theater
inventory moves into that budget once. Air supply uses the existing PlayCard
uses_3 behavior. Tactical para retains its unit binding but TacticalParaDrop
is still unimplemented. Truck conversion is unchanged. No campaign deck,
difficulty-dependent capacity or saved prestige balance is imported.
The fixed weather adapter groups pure_snow with snow, very_muddy with mud,
and very_dry with dry (hint names from state/decompiled_constants.py:8).
These standalone conversions are UNVERIFIED against full campaign play.


### Installed objective card catalog

DLC10 ardennes.usc/scenarios/wal/objectives.yml references air_fleet_axis.
Its base/data/entity_types/cards entry pairs air_attack with asset_1 and
flying_artillery with uses_1. The importer reads reward and theater_asset,
then reward_2 and theater_asset_2 as an optional complete pair. The same
mapping handles air_hq_axis and single-effect cards. Incomplete pairs fail
during import. EndTurn awards a free card and PlayCard applies both effects
in order in one reversible transaction. See decompiled_card.py:119–136.

Immediate and store cards use their meta-type actions. Import alone does
not implement missing tactical commands or provide conference inventories.
Truck rewards retain the standalone direct transport conversion for all
three catalog factions. This policy is UNVERIFIED against campaign play.
