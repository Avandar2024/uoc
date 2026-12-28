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
- `uoc-persistence` handles trusted journals and local replay. General sealed checkpoint export and restore remain unavailable.

### Current deliberate limitations

`SimulationSession::from_scenario` validates the definition and builds the
initial scheduler, units, ownership and explicit fog. Its bootstrap record
consumes ordinal zero. Executing a later `StartTurn` requires the opt-in battle
model and its map and order inputs. The incoming seat can request the ordinary
turn start. The privileged complete option is denied. The separate
`deployment_start` handler remains a stub.

Movement, combat and turn processing can update visibility. Observation reads
the current faction mask and fails closed if it is missing. See the
[action status](LEGACY_FEATURE_MATRIX.md#current-implementation-status) for
remaining gaps and the [simulation rules](SIMULATION_RULES.md) for the
implemented truck overlay and HQ effects inside preparation.

Source grounding remains in `SOURCE_EVIDENCE.md`, `LEGACY_FEATURE_MATRIX.md` and `RULE_QUESTIONS.md`. Data fields and action names are provisional when the decompilation had failure markers.


## Numeric and data-layout boundary

See [`NUMERICAL_ARCHITECTURE.md`](NUMERICAL_ARCHITECTURE.md) for concrete crate and cost types. `uoc-numerics` owns external math crates; `uoc-spatial` owns typed immutable CSR, not an external graph abstraction. 

## Incremental presentation

The [incremental projection bridge](ECS_SIMULATION_BRIDGE.md#approved-migration-plan-for-incremental-projection)
keeps visibility in simulation and uses Bevy change detection for sanitized display
components. Runtime publishes full faction observations. Presentation compares
consecutive filtered views and updates only affected ECS objects.
