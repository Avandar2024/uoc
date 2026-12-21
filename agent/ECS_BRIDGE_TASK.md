# ECS ↔ pure Rust bridge task

Read `docs/ECS_SIMULATION_BRIDGE.md` and `docs/TYPE_BOUNDARIES.md`; follow `AGENTS.md` and the applicable milestone. Only runtime imports `SimulationSession`. Do not put `GameState`, `Transition`, `StateDelta`, `UnitState`, or raw authority references in UI/render ECS messages, resources, or components. Use `BridgeStage` and Bevy 0.20 buffered Messages; do not create an ECS state mirror or replace messages with an inbox resource. Projection and rendering consume sanitized observations; a visibility failure clears projected objects rather than reusing a prior frame. Trusted port remains private to runtime; test adapters stay test-only.

Acceptance: bridge and architecture checkers, projection/visibility tests, and relevant Rust tests pass. Report actual results.
