# Bevy 0.20.1: simulation bridge

See [ECS_SIMULATION_BRIDGE.md](ECS_SIMULATION_BRIDGE.md) for executable type contracts, lifecycle and tests.

Runtime is the only crate with access to `SimulationSession`. Its private `Authority` delegates to a private trait `TrustedSimulationPort`. The default game currently has no valid `SimulationSession` until scenario bootstrap is implemented; it intentionally displays an empty shell.

The `uoc-presentation` crate registers buffered `ActionRequest`, `ActionOutcome`, `ViewAvailability`, `PresentationCue` messages and the owned `VisibleFrame` Resource. `uoc-interface` writes `GameAction` only to its `UiActionQueue`; it obtains the revision from the visible snapshot and emits at most one revisioned request per frame. `uoc-rendering` queries `ProjectedObject`, `VisibleHex`, and `ViewDetails` only.

Schedule is explicit: `CollectInput → Commit → PublishObservation → Project → Animate`. Never bypass `SimulationSession` to mutate truth or copy `StateDelta` into a message.

A future animation implementation should consume `PresentationCue` and remain oblivious to hidden state. Changing view faction requires clearing the previous frame first. If visibility computation fails, clear the current view before UI/render systems execute.
