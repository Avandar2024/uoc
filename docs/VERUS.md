# Verus verification

From the repository root on x86_64 Linux:

```sh
nix develop .#verus -c python3 -u scripts/test_progress.py --mode verus --heartbeat 5
```

This runs the static contracts and verifies the entire `uoc-kernel` library.
The kernel is the proof boundary. Production crates call the same library
through Cargo, and the proof runner rejects trusted bodies, assumptions and
partial verification. Keep numerical code in the kernel only when it has a
specification and is verified. Domain types, error mapping, asset parsing,
and application logic live in the callers.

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
the search's zero-movement stopping rule at each step. Exact tie selection,
search budgets, edge-cost selection and arbitrary seeds that can overflow
remain outside the proof.
