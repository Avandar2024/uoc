# Bevy 0.20.1: simulation bridge

See [ECS_SIMULATION_BRIDGE.md](ECS_SIMULATION_BRIDGE.md) for executable type contracts, lifecycle and tests.

Runtime is the only crate with access to `SimulationSession`. Its private `Authority` delegates to a private trait `TrustedSimulationPort`. The default game currently has no valid `SimulationSession` until scenario bootstrap is implemented; its command panel therefore starts at “Waiting for player view”. Once a viewer scope is published, `CommandHudPlugin` shows the revision, visible hex count and an End turn button. The button only proposes the existing typed action; the latest sanitized outcome supplies feedback. Losing the scope hides the button and clears the status. The HUD is optional for headless clients. With a published view, left-click a visible map marker to inspect it, or press N/P to browse positioned objects in stable key order. Clicks only select a projected object; they never issue gameplay requests and are discarded if the frame generation changes before display. Only own units display step, supply and point values; enemy contacts show their last seen hex. The inspector is read-only and drops details when the projection removes an object.

For a read-only UI preview without scenario bootstrap, run `nix develop -c cargo run -p uoc-game --example hud_preview`. The four colored markers are synthetic fixtures, not a loaded game. Press **1** for the full sample, **2** to conceal the contact, or **3** to remove the view. The preview installs no runtime plugin and disables End turn.

The `uoc-presentation` crate registers buffered `ActionRequest`, `ActionOutcome`, `ViewAvailability`, `PresentationCue` messages and the owned `VisibleFrame` Resource. `uoc-interface` writes `GameAction` only to its `UiActionQueue`; it obtains the revision from the visible snapshot and emits at most one revisioned request per frame. `uoc-rendering` queries `ProjectedObject`, `VisibleHex`, and `ViewDetails` only.

Schedule is explicit: `CollectInput → Commit → PublishObservation → Project → Animate`. Never bypass `SimulationSession` to mutate truth or copy `StateDelta` into a message.

A future animation implementation should consume `PresentationCue` and remain oblivious to hidden state. Changing view faction requires clearing the previous frame first. If visibility computation fails, clear the current view before UI/render systems execute.
