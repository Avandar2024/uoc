# Legacy modules -> new work packages

Consult `SOURCE_EVIDENCE.md` first. The source archive is **not** a list of compile-ready implementations.

- `state/game/decompiled_game.py`, `state/game/actions/*` -> `domain/actions.rs`, `simulation/rules.rs`, future `simulation/actions/*`.
- `state/gamelike/*`, `state/scenario/*`, `tools/map/*` -> `scenario`, `spatial`, `simulation::state`.
- `state/entities/*`, `entity_types/*` -> `simulation::state` + scenario catalogs (game rules still to be reconstructed).
- `state/game/decompiled_combat.py` -> future `simulation/combat.rs` (unverified).
- `state/game/decompiled_router_units.py`, `decompiled_route_positions.py` -> `spatial` pathfinding + simulation movement legality.
- `state/game/decompiled_router_supply.py`, `state/entities/decompiled_supply.py` -> `logistics` read-only computation + simulation supply entities.
- `state/proxy/*` -> `simulation::observation` and `presentation` view projection; preserve faction vs debug visibility.
- `state/ai/*` -> `planning::missions`, `planning::future`, future evaluators and routers; no Bevy dependency.
- `state/campaign/*` -> `campaign` + `persistence`.
- `common/*`, `game_world/*`, `main_screen/*` -> Bevy renderer, interface, animation.
- `map_editor/*`, `scenario_editor/*` -> `editor` over `ScenarioDefinition` and variant import/export.
