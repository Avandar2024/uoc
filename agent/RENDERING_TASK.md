# Rendering task

Read `docs/RENDERING_ARCHITECTURE.md` and `docs/ECS_SIMULATION_BRIDGE.md`; follow `AGENTS.md` and the applicable milestone. Consume sanitized presentation data and approved static metadata only. No Simulation dependency, inferred HexId-to-world mapping, rendering of unknown coordinates, or partial terrain without a validated fog mask. Reuse shared Bevy mesh/material handles. Diagnostic rendering is not production visuals.

Acceptance: rendering/bridge contract checks and focused rendering tests pass. Use the observable progress runner and report commands actually run.
