# v0.7 — ECS / Simulation Bridge

Derived from the provided v0.6.1 fixed source zip. All 63 GameAction cases and explicit unimplemented rule stubs are retained.

- Replaced public IntentInbox / OutcomeInbox with Bevy 0.20 buffered messages.
- Added typed request correlation and sanitized status, strictly ordered BridgeStage SystemSets.
- Added private TrustedSimulationPort in runtime, with the production SimulationSession adapter and test-only fake.
- Runtime publishes only PlayerObservation into the view; raw domain events and deltas do not cross.
- Added snapshot revision/viewer checks, validation and fail-closed clearing.
- Added typed, incremental ECS projected identities for own units, contacts, HQs and objectives.
- Generated safe animation cues from visible snapshots only.
- Interface dispatches at most one action per frame and does not defer it if the visible snapshot is missing.
- Rendering reads projection components without direct authority access.
- Added test coverage for snapshot flow, UI rejection, and test-only command-to-projection contract.
- No petgraph, no AI, movement, combat or logistics implementation.
