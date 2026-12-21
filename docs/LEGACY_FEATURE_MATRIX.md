# Porting matrix and priority (grounded, not guessed)

Status legend: `API` = source shows interface/data; `VERIFY` = rules/formulas not yet reliable; `BROKEN` = decompiler failure(s) in the implementation. The table maps legacy source areas and acceptance concerns; it is not a current implementation-status ledger. Current status follows.

| Priority | Source areas | New modules | Invariant / acceptance | Evidence status |
|---|---|---|---|---|
| P0 | scenario/main + gamelike, tools.map.vector_map | `scenario`, `spatial` | Valid grid topology, source assets parsed; stable UV↔HexId mapping | API, VERIFY |
| P0 | Game + actions/action + deployment + turn | `domain::actions`, `simulation::rules`, `session` | phase, ordinal, actor rules; invalid action never changes state | API, BROKEN |
| P1 | units, hqs, objective, stragglers | `simulation::state` | typed entity identity, occupancy, invariants, create/remove/undo | API, VERIFY |
| P1 | move + router_units + route_positions | `simulation::movement`, `spatial` | full route, MP/AP, ZOC, terrain/edges, actor guard | API, BROKEN |
| P1 | game_changes, proxy, visibility, fog | `simulation::observation`, `presentation` | hidden enemy data never exposed to opponent or AI | API, VERIFY |
| P2 | game/combat + actions/combat | `simulation::combat` | odds, rolls, suppression, losses, retreat, deterministic RNG | BROKEN |
| P2 | router_supply + supply hubs + HQ logistics | `logistics`, `simulation::supply` | weather, road/rail/bridge/stragglers costs, hub trucks; full recompute oracle | API, BROKEN |
| P2 | cards, theater assets, prepositioned assets | `simulation::actions/*` (TBD) | source cases accounted, costs/undo covered | VERIFY |
| P3 | AI missions, playbook, evaluation, future_state | `planning` | mission priority, constraints, overlay, conditional plan rollback, no hidden-state cheat | API, VERIFY |
| P3 | campaign, conferences, front, segments | `campaign`, `persistence` | persistent forces/prestige, conference choices, scenario result | BROKEN |
| P3 | common/world_view, common/animations | `rendering`, `presentation` | tile streaming, overlays, animations consume committed view updates | API, VERIFY |
| P4 | map_editor, scenario_editor | `editor`, `scenario` | versioned variant export/validation | API, VERIFY |

## Superseded scaffold assumptions

- A one-hex `Move` omitted route semantics; use `Vec<HexId>` and source-aware edge validation.
- A `Unit { strength, location }` omitted active vs suppressed strengths, action/movement, supply, experience, specialists and HQ assignment.
- `Turn {number}` omitted deployment, phase index, active faction and `ar_ord`.
- A full `GameState` handed to AI ignored the original `AIProxy`/visibility boundary.
- A single flat `GameState` ignored Scenario variants and campaign persistence.
- "fast ECS" was not a suitable first milestone. Gameplay fidelity + deterministic replay + per-faction secrecy are more fundamental.

## Acceptance test families

- Map: UV coordinate, hex-edge traffic/river/bridge types, bounds, blockers.
- Phase: start/end deployment, start/end turn, action rejection at wrong phase, undo limitations.
- Movement: full-route validation, terrain cost, river and ZOC, occupied hex, route tie-break.
- Combat: odds then sampled outcome from seeded stream; loss/suppression/retreat effects.
- Supply: bridges/weather/traffic hubs/stragglers; incremental result equal full recompute.
- Visibility: own/enemy unit attributes and fog; `VisibleGod` only in explicit debug mode.
- AI: mission ordering, overlapping reservations, conditional actions, partial failure recovery.
- Campaign: saved persistent forces, scenario transitions and conference decisions.

All expected values require reference fixtures and must not be guessed from decompiled methods marked Failure.

## Current implementation status

- P0 scenario/spatial: validated structural map construction, reversible coordinate lookup,
  declared-edge CSR, scenario validation and bootstrap are implemented. Legacy asset file
  import and start-of-game side effects remain TODO.
- P1 visibility: faction projection is implemented against the explicit fog mask using
  `VisibilityFaction`; fog propagation and `own` boundary recomputation remain TODO.
- Action APIs are all represented, but most gameplay handlers are still stubs. `EndTurn` and
  `DeploymentEnd` implement verified scheduler transitions. `StartTurn`/`StartDeployment`
  remain blocked on unported weather/supply/HQ/objective/fog recomputation.
- Movement, combat, and complete supply behavior remain unimplemented.
