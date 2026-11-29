# v1.2 — first validated structural slice (M1)

No gameplay formula was added. Everything below is either structural validation or a
directly readable source projection.

## Added

- `uoc-spatial`: `HexMap::from_parts` validates cell identity, unique `(u, v)` coordinates
  and edge endpoints; `coord_of`/`id_at` give a reversible lookup for data that already
  carries both identifiers (no axial-neighbor convention is inferred); `HexMap::to_topology`
  builds the typed CSR graph from **declared** edges only.
- `uoc-scenario`: `ScenarioDefinition::validate` with typed fail-closed errors (empty or
  non-two-phase turn sequence, duplicate factions/units, unknown hex/faction references,
  blank unit type, zero turn limit). `initial_units` now carries an explicit faction.
- `uoc-scenario::fixtures::synthetic_duel`: a clearly labelled synthetic 2×2 map (no legacy
  terrain codes, no proprietary assets) used by structural tests.
- `uoc-simulation`: `SimulationSession::from_scenario` validates untrusted scenario data and
  builds authoritative state. `FactionState { deployed }`, `GameState::factions()` and the
  source unit defaults (`act_st=1`, `supply=3`, `ap=3`, `losses`, `ap_start_turn`,
  `supplied_by`, `hidden_defense`) are modelled.
- `uoc-simulation::observe`: faction projection following the verified
  `VisibilityFaction` rules. Own entities are always visible; enemies only on non-fogged
  cells; objectives only for the viewer's own `player_faction`; intel markers only for the
  phasing faction; a missing fog mask yields no visible hexes (fail closed).
- Tests: topology round-trips/rejections, scenario validation fixtures, bootstrap scheduler
  (`turn=1`, `phase=0`, ordinal 0 or 1, deployment branch), unit defaults, and hidden-data
  non-disclosure (own units visible, fogged enemies absent, contact shape minimal).
- `uoc-sim-cli --fixture synthetic-duel`: prints the bootstrapped revision, map size and
  per-faction sanitized observation counts. Any other argument still refuses, because
  legacy scenario import is not implemented.

## Source evidence

- `state/proxy/decompiled_visibility.py:20-40` — fog polarity and entity visibility.
- `state/gamelike/decompiled_ownership_methods.py:38-52` — `fow` array construction.
- `state/gamelike/decompiled_gamelike.py:76-82,217-219` — `own/fow` data and two-phase order.
- `state/game/decompiled_game.py:116-256,811-881` — `Game.new`, action record, turn actions.
- `state/entities/decompiled_unit.py:52-69`; `state/decompiled_constants.py:16-17,26` —
  unit defaults and `ap_full`.
- `state/game/actions/decompiled_turn.py`, `decompiled_deployment.py` — turn/deployment
  transitions (read but not ported).

## Deliberately not done

- Legacy `main.yml` / `own.npz` / `fow.npz` / `playable.npz` / vector-map import.
- `StartTurn` / `StartDeployment` side effects (weather, supply recompute, HQ/objective
  initialization, fog refresh, stragglers). The bootstrap reproduces scheduler fields only.
- Fog propagation, `own` boundary recomputation, movement/combat/supply rules, unit-type
  catalog (`mp` remains 0 and is documented as unresolved).
- `EndTurn`/`DeploymentEnd` were left unported in v1.2; they are now covered by
  `CHANGELOG_LIFECYCLE.md` (v1.3). `StartTurn` remains blocked on its recomputation.

## Verification

`cargo fmt --all --check`, `cargo check --workspace`, `cargo test --workspace` and every
`scripts/check_*.py` gate were run with Cargo 1.99.1.
