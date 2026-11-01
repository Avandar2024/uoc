# Unresolved rule questions (must be answered by evidence, not guesses)

| Item | Relevant decompiled source | Why unresolved | Required fixture |
|---|---|---|---|
| Hex indexing vs UV, neighbor order | `tools/map/*`, `state/gamelike/*` | No verified map schema or orientation | UV/HexId roundtrip on 6 edge directions |
| Phase transitions and ar_ord replay | `state/game/game.py:811-900`, `state/game/actions/turn.py` | Incomplete start/end turn and deployment behavior | 2-faction start/deploy/end/undo trace |
| Move route MP/AP and ZoC | `state/game/actions/move.py`, `state/game/router_units.py` | Some decompilation failure markers | terrain, occupancy, river, ZoC route outcomes |
| Combat RNG and odds tables | `state/game/combat.py` | Explicit failure in combat run | fixed seed and inputs, compare casualties/retreat/suppression |
| Fog of war and hidden data | `state/proxy/visibility.py`, `state/proxy/game_proxy.py` | `VisibilityFaction` known but full visibility propagation TBD | two factions and concealment check |
| Multi-source supply path | `state/game/router_supply.py` | Cost rules and tie-breaking require verification | rail/port/bridge/trucks/weather/stragglers map |
| HQ resources / force pools | `state/entities/hq.py`, `state/game/actions/hq_*` | Some methods incomplete; rules may be config-driven | command action and loss of CP fixtures |
| Card/theater/prepositioned effects | `state/game/actions/card.py`, `theater_assets.py`, etc. | Many variants, limited reliable specs | one example per action class |
| AI visibility and FutureState cost | `state/ai/ai.py`, `future_state.py`, `game_data.py` | Overlay not necessarily equivalent to authoritative simulation | mission action trace and negative hidden-data test |
| Campaign outcome transfers | `state/campaign/campaign.py` | High decompilation uncertainty | before/after scenario outcome + conference save |
| Reference data formats | `tools/serialization`, `tools/map/*` | Proprietary content/resources may be incomplete | legal miniature imported/exported test fixture |


## Action-inventory follow-up (v0.6)

- Verify `action_start_turn(complete=False)` is replay/internal-only when `complete=true`; currently public seats reject `complete=true`.
- Determine actual `uvt` shape/orientation and implement a lossless parser; do not conflate it with `HexEdge`.
- Recover debug `objectives` schema before allowing the debug command through an internal capability.
- Confirm signed `set_trucks` deltas and source mapping of `fp_identifier`.
- Confirm `uv` and `route` conversions from legacy coordinates to stable HexId.
- Verify each `@action`, `@deployment_phase`, and `@action_and_deployment` decorator's *full* authorization conditions.
