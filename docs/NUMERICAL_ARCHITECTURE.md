# Numerical architecture — interfaces and boundaries

## Non-negotiable constraints

- **No `petgraph`.** No direct graph crate. `spatial::topology::CsrTopology` provides sorted typed HexId nodes, sorted unique per-row destinations, and immutable Arc-backed CSR adjacency. The constructor validates row offsets, target indices and edge endpoints. `HexMap::to_topology` expands only declared edges in both directions. `LegacyGrid::topology` derives adjacency from validated dimensions. Movement and supply searches consume these interfaces.
- Domain/simulation decisions use **integer** (quantized) costs and scores, never implicit floating-point tolerance or `NaN` sentinels. No implicit ordering of multiple criteria until the reference behavior is tested.
- `uoc-numerics` is the only crate that may depend directly on `ndarray`, `nalgebra`, or optional `faer`. Bevy rendering continues to use Bevy/glam types on frame-hot paths.
- The numerical layer has NO access to `GameState`, faction-privileged data, scenario commands, or Bevy World. `rendering::terrain` is a thin view-side adapter and must not compute rules. AI numeric evaluation accepts only `PlayerObservation`.
- Stubs must return explicit `NotImplemented`; never implement arbitrary formulas to make interfaces look complete.
- Optional Differential Dataflow/Timely experiments are isolated in `uoc-numerics`; see `INCREMENTAL_DATAFLOW.md`. They are not an authoritative state store or a replacement for typed CSR topology.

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

1. The explicit `LegacyGrid` uses the source UV offset-neighbor table and constructs deterministic typed CSR; its linear IDs are scaffold-owned. Validate scenario/playable-mask and map import before use in gameplay; do not infer world projection.
2. Validate movement-cost semantics and multiobjective label selection against reproducible fixtures. Supply-node single-step arithmetic and partial dominance are transcribed in `uoc-logistics::supply_label` from `decompiled_router_supply.py:96-116`; edge-cost calculation, complete search and tie-breaking remain unverified.
3. Implement `RouteSolver` and game-specific `SupplyCostPolicy` using borrowed immutable topology. A bounded generic supply frontier search exists with caller-supplied costs; it does not implement game supply rules. Benchmark representative workloads before claiming performance gains.
4. Implement heightmap kernels using borrowed `ArrayView` / in-place `Zip` when beneficial, then profile tiled memory footprint.
5. Only enable `dense-linalg` after a verified dense-matrix workload and a representative benchmark exists.

## Performance checks

- No per-neighbor heap allocation in topology traversal; ordered CSR adjacency yields repeatable iteration.
- `HexId` is a domain identity, **not** a row index; the topology must translate it internally.
- Dynamic cost and visibility data cannot be baked into static topology. Avoid cloning entire maps in AI search.
- Cost equality and tie breaking must be explicitly tested; numerical library choice does not establish equivalence.
- Profiling before optimizing; no claimed speedups without paired benchmarks.


## Topology and import regression fixtures

The spatial unit tests cover directed rows with sparse IDs, isolated nodes,
empty graphs, invalid offsets, out-of-range targets and noncanonical adjacency.
An empty row belongs to a known node. An absent node returns `None`.

The vector suite checks the corner transitions of even and odd columns,
the six side directions, and line coordinates stored as either `f32` or `f64`.
On 64-bit targets it also checks the last cell of a 65,536 by 65,536 grid.
The grid can use every `u32` identifier. Adding another column exceeds the
identifier range. This test uses only the dimensions and the corner's two
edges, without allocating the full topology.

With installed assets and converted Parquet data, run these from the project root.

```sh
./scripts/dev bash -c 'export UOC_VECTOR_DIR="$UOC_SOURCE_ROOT/_packages/base/data/maps/europe_10/game_data"; python3 -u scripts/test_progress.py --mode vector --heartbeat 5'
./scripts/dev python3 -u scripts/test_progress.py --mode control --heartbeat 5
```

The control suite imports `tutorial_93` twice. It compares the Louisiana
map and initial objects across imports and checks the map CSR against the
grid CSR. Every cell round-trips through the map and grid coordinate lookups.
Terrain tags use the original NPZ code and land/sea classification comes from
the installed terrain table. The test compares river, road and rail samples
against the original archives. It checks permanent bridge membership and the
single damaged side `[54, 47, 0]` from the scenario's `bridges.yml`.
These checks cover the installed fixture and project ID mapping. Historical
persistent IDs and world-space projection remain UNVERIFIED.
