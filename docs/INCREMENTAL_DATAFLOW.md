# Incremental dataflow pilot

`uoc-numerics` contains an opt-in `incremental-dataflow` feature using
Differential Dataflow and Timely. Enable it only for experiments. The
integration test exercises insertion, retraction, and completed timestamps on
synthetic numbers; it does not implement or validate gameplay behavior.
The test also compares each completed snapshot with a simple full recomputation,
including an empty state, skipped revision numbers and a complete rebuild.
This is a test harness, not a production revision or visibility barrier.

Run `python3 -u scripts/test_progress.py --mode dataflow --heartbeat 5` inside
the project development environment. The test uses one worker and consolidates
results into sorted keys before comparison. The feature is off by default and
no game code currently invokes it.

Future adapters must accept only explicitly supplied, appropriately sanitized
derived data. They cannot own or mutate `GameState`, replace typed CSR topology,
or decide action legality. Planning inputs remain faction-filtered observations.
An incremental result is a discardable cache, never authoritative; callers must
define revision barriers, invalidation and full-recompute equivalence before use.
No performance improvement is claimed without representative measurements.

Potential board and supply analyses remain unverified. See
`docs/NUMERICAL_ARCHITECTURE.md` and the source paths cited there; dataflow does
not supply the missing rules or establish their correctness.
