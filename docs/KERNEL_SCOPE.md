# Numerical kernel boundary

`uoc-kernel` owns the small numerical operations whose results or invariants
need a proof. The production build and the verifier use the same implementation.
The notion borrowed from Lean is the separation between generating a result and
checking it. Lean's kernel checks proof terms. In this project Verus checks the
Rust implementation, and a verified Rust checker can validate numerical
witnesses supplied by a search algorithm.

## Scope

| Area | In the kernel | In callers |
| --- | --- | --- |
| Hex geometry and indexing | Canonical edge endpoints, grid dimensions, UV and HexId conversion, six neighbor slots and direction lookup, UVT encoding and decoding. | Asset parsing, world-space geometry, the typed CSR graph and its construction. |
| Supply costs and labels | Checked sums of resolved edge charges, exact movement, distance and disruption updates, railway steps, reach calculation, field ranking and stable tie handling, and numerical dominance under its stated bounds. | Edge eligibility and charge selection from terrain, ownership, weather and scenario inputs, queues, traversal, and search budgets. |
| Supply network initialization | Validated supply-value complements, uncapped source and hub seeds, upstream penalties, one-based truck range indexing, bounded ship distance, checked road distance, and independent minima for road-cell contributions. | Source and hub selection, city and infrastructure facts, loading the range table, and traversing ship and road paths. |
| Path and field witnesses | Check numerical transitions on resolved edges. Prove that seed coverage and closure under every affordable transition preserve coverage of every feasible path and bound its field rank. | Generate and validate provenance, bind the certificate to the current seeds, directed CSR graph, and cost policy, and enumerate every outgoing arc for closure checking. |
| Resource quantities | Checked inventory additions and merges, capped removal and count conservation. | Queue layout and capacity arithmetic, allocation, turn-based delay selection, and state mutation. |

Floating-point geometry and dense computation stay in `uoc-numerics`. A
future numerical operation in that area needs an explicit error model before
it can join the kernel. UI, persistence, AI policy, and simulation authority
stay in their owning crates.

## Admission requirements

- Identify the production caller, the numerical result it relies on, and the
  source or project specification for the formula.
- Specify supported inputs, exact outputs, rejection cases, and overflow
  behavior. State any assumptions required of the caller.
- Verify the production implementation with the whole-crate command in
  [VERUS.md](VERUS.md). Kernel code has no runtime dependencies. Admissions
  require proofs with the strict runner.
- Keep integration checks for the boundary between verified numerical values
  and the caller's interpretation. Compare performance changes against the
  same specification and measure the affected workload.

## Concurrent and unsafe implementations

Concurrent and `unsafe` Rust implementations are allowed inside the kernel
for measured performance improvements. They must refine the same numerical
specification as the sequential reference, including overflow, rejection,
and deterministic tie behavior. The proof must cover the implementation
that runs in production.

- For concurrent work, prove ownership or synchronization of shared state,
  correctness of work partitioning, and equivalence of the merged result
  across schedules. In particular, preserve a specified tie order even if
  workers complete out of order.
- For `unsafe` code, keep each block local and record its safety argument.
  Prove the relevant bounds, initialization, aliasing, and lifetime
  conditions at the boundary. Any caller-supplied precondition must be
  reflected in the interface and discharged before entering the block.
  Keep the crate-wide ban until an implementation needs a scoped exception.
- Compare the candidate against a safe sequential baseline under the same
  release toolchain and workload. Retain the strict proof check and report
  both the affected operation and the end-to-end result when available.

`LegacyGrid::topology` uses Rayon in the spatial adapter to generate
bounded batches of independent adjacency rows. Rows keep their original
indices, and CSR assembly and validation use the same order as the serial
path. Each row uses the kernel's verified neighbor calculation.

## Path and field certification

A supply path witness supplies a destination and claimed label for each hop.
The checker starts from a caller-supplied trusted seed, checks each directed
edge and resolves its cost against the caller's topology and policy. The kernel
checks each claimed transition from the previous verified label, including the
zero-movement stopping rule. A successful check establishes feasibility for
those inputs. Results derived from a different map snapshot or cost policy
must be checked against the inputs for which they will be used.

The global supply certificate contains a reachable provenance record for each
retained label, a dominating retained label for each input seed, and one such
cover for each affordable outgoing transition of each retained label. Covers
must be at the same hex as the covered label. Provenance indices point only
to earlier records or to trusted input seeds. The verifier checks graph
adjacency and resolves costs independently of the search. It fails on
arithmetic overflow for any retained affordable arc, policy errors, or missing
coverage. An exhausted search budget produces no certificate.

The simulation's controlled supply query uses the field only after certificate
checking. Supply preparation consumes that field within the simulation
authority boundary.

Induction then covers every finite path with representable steps. The retained
labels are themselves reachable, so the checked field gives the best
disruption and distance rank for those inputs. Among equal ranks the
nondominated field retains the greatest remaining movement. A hex outside
the checked field has no feasible path under these rules. These guarantees
apply to the supplied graph, seeds, and policy and do not establish parity
with the legacy executable's search or equal-rank ordering.
