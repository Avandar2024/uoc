# Verus verification pilot

Run `python3 -u scripts/test_progress.py --mode verus --heartbeat 5` after
installing an official [Verus release](https://github.com/verus-lang/verus/blob/main/INSTALL.md).
Set `VERUS` to the executable path if it is not on `PATH`. The runner executes
the existing static contract checks first, enforces its usual timeout, and fails
if Verus is unavailable or reports an error. This mode is separate from normal
Cargo builds and does not add runtime dependencies.

`verification/hex_edge_model.rs` states the symmetry, ordering and endpoint
preservation properties of a model of the unordered `HexEdge` contract in
`crates/domain/src/ids.rs`. It uses no assumptions about game rules. The model
is separate from the production implementation: even a successful proof does
**not** establish that `HexEdge::new` implements the model. It also does not
prove graph topology, transaction rollback, fog, action dispatch or gameplay.
Changes to the implementation or model require review of their correspondence.

The next milestone is to verify production code directly with a compatible
Verus/Cargo integration, without widening crate APIs or weakening the existing
architecture checks. Record the Verus version and actual verifier output when
running the proof; a missing verifier is not a successful verification.
