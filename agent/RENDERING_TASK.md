# Rendering task guidance for coding agents

Read: `AGENTS.md`, `docs/RENDERING_ARCHITECTURE.md`, `docs/ECS_SIMULATION_BRIDGE.md`, `docs/TYPE_BOUNDARIES.md`.

Required implementation order:
1. Confirm static hex coordinate orientation and source asset schema with real source fixtures. Do not assume axial Cartesian transforms.
2. Implement terrain chunk mesh creation with tests for bounds/normals. Partial fog chunks remain hidden until a per-cell mask is tested.
3. Install shared production asset handles from a licensed asset pipeline. Do not allocate a new material per unit.
4. Implement animation player consuming `VisualCueQueue`, with safe cancellation when entities disappear; state transitions remain authoritative.
5. Implement picking and UI overlays from filtered observations; never convert untrusted UI positions directly to `GameAction` without runtime validation.
6. Add profiling fixtures and benchmark workload before selecting custom GPU techniques.

Each task must show a test progress heartbeat via `scripts/test_progress.py`. Run the static checks, focused rendering tests, then full workspace suite at milestone boundaries. Never present stubs as implemented gameplay.
