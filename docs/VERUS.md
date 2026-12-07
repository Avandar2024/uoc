# Verus verification

From the repository root on x86_64 Linux:

```sh
nix develop .#verus -c python3 -u scripts/test_progress.py --mode verus --heartbeat 5
```

This runs the static contracts and verifies the entire `uoc-kernel` library.
The kernel is the proof boundary. See [KERNEL_SCOPE.md](KERNEL_SCOPE.md) for
admission rules and the division between result generation and checking.
Production crates call the same library through Cargo, and the proof runner
rejects trusted bodies, assumptions and partial verification. Keep numerical
code in the kernel only when it has a specification and is verified. Domain
types, error mapping, asset parsing, and application logic live in the callers.

To run only the proof:

```sh
nix develop .#verus -c cargo verus verify --locked -p uoc-kernel --features verus \
  --target-dir target/verus --fwd-verus-args-to roots \
  -- --no-external-by-default --no-cheating
```

The verification shell packages official Verus `0.2026.11.29.f823b28` (including
`cargo-verus` and Z3) and Rust `1.100.0`. No host rustup installation is needed.
The workspace lockfile pins the matching `vstd`. Ordinary builds leave the
`verus` feature off and compile the kernel without `vstd`.

`HexEdge::new` calls `uoc_kernel::endpoints::ordered`. For all `u32` inputs
the function rejects equal endpoints and otherwise returns
both endpoints in strictly increasing order. The harness also checks symmetry
under input reversal. The typed wrapper and other graph or gameplay code are
not formally verified by this target.

`LegacyGrid::id` and `LegacyGrid::uv` share the production row-major arithmetic
from `uoc_kernel::index`. Encoding returns
the mathematical index exactly when it fits in `usize`; decoding uses quotient
and remainder for a nonzero height. The harness proves both round trips for
representable indices and canonical coordinates (`v < height`). `LegacyGrid::new` also uses the verified `cell_count`: it accepts exactly the
positive mathematical cell counts within the caller's budget whose last index
fits in `u32`. For accepted dimensions, every in-bounds coordinate encodes to
an index below this count and representable as a `HexId`. This does not verify
the public wrappers' error mapping or the raster file layout.

`LegacyGrid::neighbors` uses `uoc_kernel::neighbor` for each of its six
coordinate steps. The contract checks the odd-column offset table against an
integer-coordinate specification: `None` exactly when the destination is
outside the rectangle, otherwise the exact destination without wraparound.
From any valid origin, following a successful step by the opposite direction
returns to that origin. A successful step always changes the coordinate, and
two distinct directions from the same origin cannot reach the same in-bounds
coordinate. These properties use the odd and even direction tables and the
rectangle check in `decompiled/tools/map/decompiled_hexmap.py:31-62`, inspected
as text. CSR construction and the HexId wrapper still rely on integration tests.
For in-bounds endpoints, the direct direction calculation returns a side
exactly when stepping in that direction reaches the destination. This lets
`LegacyGrid::edge_uvt` resolve the direction without generating a neighbor array.
The same path uses one row-major division to decode the origin. It locates
the destination within the origin or adjacent columns using index differences.
The proof checks that recovered coordinates match independent decoding and
that pairs rejected by the column filter cannot be adjacent.
When all six neighbors are needed, `LegacyGrid::neighbors` uses the kernel's
batch operation. It shares row bounds and linear column starts, returning
hex IDs directly. The proof checks that each slot matches the corresponding
single step followed by checked index encoding, and that all slots are empty
for an invalid origin.
Single-step neighbor lookup and UVT encoding use constant parity-indexed
tables. Their contracts still check the result against the same integer
coordinate specifications.

`LegacyGrid::edge_uvt` and `LegacyGrid::edge_from_uvt` use
`uoc_kernel::raster_edge` to convert between neighbor coordinates and UVT
raster slots. The proof checks that both directions of an adjacent pair yield
the same slot result, including rejection at the raster boundary, and that
every accepted result decodes to the original endpoints in either order.
The conversion tables come from `decompiled/tools/map/decompiled_hexmap.py:109-132`.
Raster data, map import and the public wrappers' error mapping remain covered
by Rust tests.

`SupplyLabel::advance` uses the verified arithmetic in
`uoc_kernel::supply`. The contract checks budget
rejection, exact distance and route-length overflow reporting, and the exact
disruption cap over the full `u32` input domain. Successful steps preserve the
sum of remaining movement and distance, and applying the same disruption
increment preserves disruption ordering after capping. The step formulas
come from `decompiled/uoc2/state/game/decompiled_router_supply.py:99-114` and
the terminal cost threshold from `decompiled/uoc2/state/decompiled_constants.py:21`.
This proof covers the numerical step. Edge-cost selection and route search
are outside its scope.

The field frontier uses the verified comparison in the same arithmetic
module. If it prefers one label to another at a hex, any common next step
that the other label can take from positive movement preserves that ordering,
provided the preferred label has room for the distance and route-length
increments. The verified sufficient bound for distance is
`distance + remaining <= u32::MAX`; this sum is preserved at each step.
The result respects the field ranking of least disruption, then greatest
distance. A checked example shows why distance is needed in the pruning
condition: adding disruption can bring both candidates to the cap and let
the initially more disrupted but farther label win.

The ranking follows `decompiled/uoc2/state/game/decompiled_router_supply.py:115-123`.
The three-criterion pruning rule is project-owned. The proof checks an
arbitrary finite sequence of identical resolved edge costs for both labels.
If the discarded label can traverse the sequence, the preferred label can
also traverse it and retains at least as good a rank. In addition to the
distance bound above, the preferred label must satisfy
`route_length + number_of_steps <= u32::MAX` at the start. The proof applies
the search's zero-movement stopping rule at each step. Frontier insertion
order, search budgets, edge-cost selection and arbitrary seeds that can
overflow remain outside this path proof.

Field projection now uses the kernel's rank comparison and reach conversion.
The rank proof checks that applying the comparison across any nonempty list
selects the first label with minimum disruption and, among those, maximum
distance. Reach is exactly `remaining + 1`, with overflow reported at
`u32::MAX`. These formulas come from
`decompiled/uoc2/state/game/decompiled_router_supply.py:117-123`.
The first-tie claim applies to the retained labels in the order presented to
projection.

`uoc_kernel::trucks` verifies the integer arithmetic used by
`TruckQueue`. Adding or merging counts reports overflow exactly when the
sum exceeds `u32::MAX`. Removal is capped at the current count and conserves
`remaining + removed`. The queue adapter checks whether the required length
`delay + 1` is representable. The source operations are in
`decompiled/uoc2/state/gamelike/decompiled_gamelike.py:588-605,612-633`.
Queue storage, allocation, and the choice of delay are handled by callers.

Railway propagation calls `uoc_kernel::supply::advance_rail` after the caller
resolves edge eligibility and cost. It proves the capped disruption sum,
the exact distance increment, and rejection precisely at distance overflow.
For two successive representable steps, the result is the initial disruption
plus both costs capped at 100, and the initial distance plus two. The formula
comes from `decompiled/uoc2/state/game/decompiled_router_supply.py:421-424`.
Rail traversal, edge costs, and candidate ordering remain outside this proof.

`uoc_kernel::network` checks signed supply values against `0..=100` and
converts them to `100 - value`. The source seed is the uncapped sum of the
phase, source and ruins contributions. Hub seeds use the upstream disruption
plus the hub contribution, with the upstream-truck penalty applied separately
on the road branch. The numerical formulas follow
`decompiled_router_supply.py:150-156,175-201` and
`decompiled_supply.py:23,127`; see [SOURCE_EVIDENCE.md](SOURCE_EVIDENCE.md)
for the read-only bytecode cross-check of the branch with decompiler failure
markers. The proofs check the exact sums and overflow, monotonicity under
higher source values, and the exact difference between successful direct
and road hub seeds.

Road distances increase by one per counted hop. Intermediate road cells
merge disruption and distance independently using their respective minima.
The proof shows that these merges are commutative, associative, and
idempotent, and that incrementing representable road distances preserves
their minimum. Source and hub eligibility, graph traversal, and endpoint
selection remain in the caller.
The selected hub table is indexed at `trucks - 1` for counts 1 through 5,
with other counts rejected. The table values and its five-entry format follow
the current scenario adapter and the evidence recorded in
[SOURCE_EVIDENCE.md](SOURCE_EVIDENCE.md). Ship traversal uses a checked
increment bounded by its configured range.

The edge-cost policy calls `uoc_kernel::supply::sum_edge_charges` after
selecting the applicable numerical charges. The proof establishes the exact
uncapped sum when it fits in `u32`, exact overflow rejection, and equivalence
to sequential checked additions. The logistic adapter keeps the initial
disruption check before crossing rejection and checks ridge movement before
any traffic override, preserving the behavior of the bounded Rust policy.
Charge selection follows the readable branches of
`decompiled/uoc2/state/game/decompiled_router_supply.py:43-94` and remains
in the caller.

`uoc_kernel::supply::check_path_step` verifies a claimed next label on an edge
whose cost has been resolved by its caller. It checks all four label fields,
rejects continuation from zero movement, and distinguishes arithmetic
overflow from an incorrect claim. The composition proof checks movement
conservation and the exact route-length increment across accepted hops.
`uoc_logistics::supply_search::check_supply_path` supplies the directed CSR
and cost-policy checks around that kernel operation. It checks a witness for
the supplied seed and goal without changing the search or game state.

The global certificate checker in
`uoc_logistics::supply_certificate::check_supply_certificate` checks
reachable provenance, seed coverage and closure over all affordable outgoing
steps of the retained labels. The kernel proof in
`certificate_proof.rs` establishes that a checked closure covers every
finite feasible path starting from a covered seed. A second induction proves
that checked provenance is reachable and ties the two results into an exact
reachability equivalence. The checker projects the field with the verified
three-criterion rank and the proof shows that its winner outranks or ties
every covered label.

Call `search_certified_supply_field` when both the field and its witness
are needed. The combined entry point caches each resolved directed row for
search, provenance, and closure checking. Standalone verification resolves
each required row once. Closure uses one direct retained-record index per
successful transition, and the producer compacts unused ancestry in linear
time. The simulation's controlled supply query uses the checked field for
supply preparation. The ordinary field API remains available for callers
that do not need evidence.
