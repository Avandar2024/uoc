# Architecture overview — typed authority boundaries

The authoritative dependency and capability contract is [`TYPE_BOUNDARIES.md`](TYPE_BOUNDARIES.md). This diagram is a **reading aid**; restrictions are implemented with crate dependencies, privacy, private capabilities and private transaction types.

```mermaid
flowchart TB
    subgraph USER[Untrusted producers]
        UI[Bevy input / map and UI]
        AI[Planner: observation-only missions and speculative overlay]
    end
    subgraph VIEW[View-only Rust types]
        INTENT[ActionIntent: no actor field]
        OBS[PlayerObservation: sanitized, owned]
        PRESENT[Bevy VisibleFrame, sprites, animation]
    end
    subgraph HOST[Trusted composition root — uoc-runtime]
        AUTH[PRIVATE Authority Resource]
    end
    subgraph SIM[uoc-simulation: private mutable state]
        SEAT[Borrowed PlayerSeat]
        ISSUED[IssuedCommand]
        VALID[Validated]
        PREP[Prepared]
        COMMIT[commit: atomic StateDelta]
        STATE[(GameState / RNG / fog / turn)]
    end
    SCENARIO[Validated ScenarioDefinition] -->|bootstrap| STATE
    UI --> INTENT
    AI -->|proposed GameAction only| INTENT
    INTENT --> AUTH
    AUTH --> SEAT --> ISSUED --> VALID --> PREP --> COMMIT
    COMMIT --> STATE
    STATE -->|filtered observe only| OBS
    OBS --> AI
    OBS --> PRESENT
    COMMIT -.->|privileged Transition, not public UI| AUTH
```

### Rust crate boundaries

- `uoc-domain`: typed IDs, **untrusted** `GameAction` and `ActionIntent`; no execution authority.
- `uoc-observation`: owned faction-visible DTO; **does not depend on simulation**.
- `uoc-simulation`: private `GameState`, internal patches, private rule typestate; sole authority.
- `uoc-planning`: uses sanitized observations and pure domain/numerical types; cannot import simulation.
- `uoc-presentation`: depends only on `domain`, `observation`, Bevy; no simulation Resource.
- `uoc-runtime`: joins trusted simulation with untrusted input and filtered output; keeps `Authority` private.
- `uoc-persistence`: trusted privileged snapshot layer, explicitly allowed to depend on simulation; codec still TODO.

### Current deliberate limitations

`SimulationSession::from_scenario` now validates a `ScenarioDefinition` and builds the scheduler state (`turn=1`, `phase=0`, ordinal 1 after the initial `start_turn`/`deployment_start` record) plus units, ownership and the explicit fog mask. It does **not** run the side effects of `StartTurn`/`StartDeployment` (weather, supply, HQ, objectives, fog refresh), because those subsystems are unported. `EndTurn` and `DeploymentEnd` are ported as source-faithful scheduler transitions; `StartTurn` remains blocked on those side effects. `observe` projects the current mask using the source `VisibilityFaction` rules and fails closed (no hexes) when a faction has no explicit mask; fog *propagation* is still unimplemented. Input commands for unported actions fail. The Bevy app is a graphical shell, not yet a playable game.

Source grounding remains in `SOURCE_EVIDENCE.md`, `LEGACY_FEATURE_MATRIX.md` and `RULE_QUESTIONS.md`. Data fields and action names are provisional when the decompilation had failure markers.


## Numeric and data-layout boundary

See [`NUMERICAL_ARCHITECTURE.md`](NUMERICAL_ARCHITECTURE.md) for concrete crate and cost types. `uoc-numerics` owns external math crates; `uoc-spatial` owns typed immutable CSR, not an external graph abstraction. 

## Incremental presentation

The [incremental projection bridge](ECS_SIMULATION_BRIDGE.md#approved-migration-plan-for-incremental-projection)
keeps visibility in simulation and uses Bevy change detection for sanitized display
components. Runtime publishes full faction observations. Presentation compares
consecutive filtered views and updates only affected ECS objects.
