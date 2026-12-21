# Agent contract: ECS ↔ Pure Rust bridge

1. Read `docs/ECS_SIMULATION_BRIDGE.md`, `docs/TYPE_BOUNDARIES.md`, and `docs/ACTION_CONTRACTS.md`.
2. **Only** `runtime` may import `SimulationSession`; `presentation`, `rendering`, `interface`, `planning` must not add simulation dependencies.
3. Do not put `GameState`, `Transition`, `StateDelta`, `UnitState`, or raw authority references in Bevy messages, Resources, or Components.
4. Do not infer action success from animations. Submit ActionIntent and wait for ActionOutcome.
5. Use BridgeStage sets, not Update registration order. Bevy 0.20 uses `MessageReader/MessageWriter` for buffered messages.
6. Derive animation from sanitized observations; if fog calculation fails, clear the visible snapshot and ECS projection.
7. `ProjectedObject` can be recreated; it is not a canonical game entity. For identity mapping use `VisibleKey`.
8. Start with `cargo check --workspace`, `cargo test --workspace`, `python3 scripts/check_architecture.py` and `python3 scripts/check_bridge_contracts.py`.
9. Do not implement battle, logistics, movement or AI algorithms as part of the bridge task.
10. Never broaden a crate's dependency allowlist simply to fix a compilation error. Report the architectural reason first.

## Next milestone — measure simulation observation cost

The [bridge contract](../docs/ECS_SIMULATION_BRIDGE.md#approved-migration-plan-for-incremental-projection)
records the implemented filtered diff and the projection benchmark. Measure
large-map observation construction before optimizing the simulation path.
Use committed patches only inside simulation as hints. Compare results against
fresh observations for each faction, especially when stationary units enter or
leave fog. Keep full publication and fallback until equivalence is demonstrated.
