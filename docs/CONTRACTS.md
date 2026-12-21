# Type and behavior contracts

See `TYPE_BOUNDARIES.md` for the normative crate DAG and forbidden APIs.

## Input → authority

`ActionIntent::new(expected_revision, GameAction)` is untrusted and carries **no actor**. The trusted runtime receives it, uses a **private** `Authority` resource and borrows a `PlayerSeat<'_>` from `SimulationSession`. The seat mints a private-fields `IssuedCommand` with actor identity bound by the host. External code cannot construct `IssuedCommand` or `StateDelta`.

The simulation's private `authorize → prepare → commit` chain checks revision and active faction before attempting game rules; phase eligibility follows. All unported action semantics return explicit errors. The finer-grained ownership, fog and multiplayer authentication rules are TODO; don't infer security merely from the types.

## Authority → observation

`SimulationSession::observe(faction)` returns `PlayerObservation`, **not** `&GameState`. The data model separates own-unit stats from minimal enemy contacts. Projection follows the source `VisibilityFaction` rules: own-faction entities are always visible, enemy entities only on non-fogged cells, and a faction with no explicit fog data sees no map hexes (fail closed). Fog *propagation* on movement/start turn is still unimplemented. `uoc-planning` and `uoc-presentation` cannot name `GameState` because they lack its crate dependency.

## StateDelta, reversibility and visibility

Internal `StatePatch`, `Change`, `apply_delta`, `undo_delta` are `pub(crate)` or private. `Transition` fields are private with read-only accessors. Every changed authoritative field must be captured by StateDelta and round-trip tests, including presence vs null values, RNG, visibility, action history and revision. Committed commands consume the pre-command `ar_ord`, append an `ActionRecord` inside the same delta, and actions whose source `apply` clears `ar_list` end with empty history while the ordinal still advances. `Transition` itself is privileged and must not be sent to UI. Only sanitized `ActionOutcome` codes may be reported to the interface.

## Source-specific open work

Movement route semantics, combat formulas, bridge/traffic, HQ supplies, deployment, player enrollment, observability and scenario/campaign codecs are not yet validated. `ScenarioDefinition`, `GameState`, `CampaignState` remain distinct. No replay guarantee until initial snapshot + patch journal + deterministic RNG are tested together.


## Action inventory

See [action contracts](ACTION_CONTRACTS.md) and the [action inventory](action_inventory.csv). All 63 source methods have typed Rust action variants and verified method names/signatures. Unported actions fail explicitly; implemented actions must include accepted/rejected and apply/undo fixtures.
