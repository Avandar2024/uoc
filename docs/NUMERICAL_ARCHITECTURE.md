# Numerical architecture — interfaces only (v0.4)

## Non-negotiable constraints

- **No `petgraph`.** No direct graph crate. `spatial::topology::CsrTopology` provides sorted typed HexId nodes, sorted unique per-row destinations, and immutable Arc-backed CSR adjacency. Only its structural validation and neighbor iteration exist. The actual topology importer and shortest-path algorithms are TODO.
- Domain/simulation decisions use **integer** (quantized) costs and scores, never implicit floating-point tolerance or `NaN` sentinels. No implicit ordering of multiple criteria until the reference behavior is tested.
- `uoc-numerics` is the only crate that may depend directly on `ndarray`, `nalgebra`, or optional `faer`. Bevy rendering continues to use Bevy/glam types on frame-hot paths.
- The numerical layer has NO access to `GameState`, faction-privileged data, scenario commands, or Bevy World. `rendering::terrain` is a thin view-side adapter and must not compute rules. AI numeric evaluation accepts only `PlayerObservation`.
- Stubs must return explicit `NotImplemented`; never implement arbitrary formulas to make interfaces look complete.

## Library choice (as of 2026-11)

| Problem in source | Target | Reason |
|---|---|---|
| `common/heightmap.py` and `numpy` raster filters / NxMx3 grids | `ndarray` 0.17.2 | 2D/3D layouts, strided views, zip/broadcasting; keep CPU buffer allocations explicit |
| heightmap geometry, ray-plane intersections, transform math | `nalgebra` 0.35.0 | fixed-size 2D/3D vector math; avoid large matrix solve for these problems |
| actual dense linear system if discovered later | optional `faer` 0.24.4 | high-performance numerical kernels; NOT enabled by default |
| hex movement/supply/traffic and AI routes | typed `CsrTopology` + own solver traits | static sparse topology and dynamic weights; avoids unsuitable general graph API / dynamic allocations |
| combat, turn, movement and disruption arithmetic | typed integer `MovementPoints`, `Disruption`, `EvaluationScore` | deterministic, auditable; never assume unsigned/floating semantics in unverified formulas |

## Data flow / crate dependency

```mermaid
flowchart TD
  SC[Scenario importer] --> SP[Spatial: typed CSR topology]
  NUM[Numerics: ndarray, nalgebra, optional faer] --> SP
  SP --> LG[Logistics: supply cost policy]
  SP --> SIM[Simulation: authoritative state]
  LG --> SIM
  NUM --> PLAN[Planning: observation-based evaluation]
  OBS[Observation: filtered view] --> PLAN
  SIM -. filtered only .-> OBS
  SP --> RENDER[Rendering: Bevy/glam]
```

The simulation must NOT call any `ndarray` or `nalgebra` path directly. Only verified policy/adapters may cross from numeric representation to rule decisions.

## Source evidence, not a guaranteed specification

- `decompiled/uoc2/common/decompiled_heightmap.py` lines 16–27, 50–68, 86–108: 3-component cross products, neighbor maximum filters, tile-backed float32 heightmap grids.
- `decompiled/uoc2/state/game/decompiled_route_positions.py` lines 19–40, 108+: route candidates and budgeted traversal; legacy special `A` cost marker.
- `decompiled/uoc2/state/game/decompiled_router_supply.py` lines 14–94: weather/road/rail/river/bridge/stragglers affect movement cost and disruption, including special cases `A` and `A3`. **Cost comparison order is unresolved.**
- `decompiled/uoc2/state/ai/evaluation/decompiled_board.py` lines 21–45: cached territory/supply/objective/evaluation features; failures elsewhere in file mean algorithms require validation.

## API/implementation checkpoints

1. Validate hex coordinate convention and topology against one legacy scenario; build CSR deterministically. Until then do not guess axial/offset neighbor rules.
2. Determine movement-cost semantics and multiobjective label ordering (including special markers and tie-breaks) from reproducible fixtures.
3. Implement `RouteSolver` and `SupplyCostPolicy` using borrowed immutable topology; benchmark allocations and compare with source-oracle results.
4. Implement heightmap kernels using borrowed `ArrayView` / in-place `Zip` when beneficial, then profile tiled memory footprint.
5. Only enable `dense-linalg` after a verified dense-matrix workload and a representative benchmark exists.

## Performance checks

- No per-neighbor heap allocation in topology traversal; ordered CSR adjacency yields repeatable iteration.
- `HexId` is a domain identity, **not** a row index; the topology must translate it internally.
- Dynamic cost and visibility data cannot be baked into static topology. Avoid cloning entire maps in AI search.
- Cost equality and tie breaking must be explicitly tested; numerical library choice does not establish equivalence.
- Profiling before optimizing; no claimed speedups without paired benchmarks.
