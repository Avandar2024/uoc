# First task for coding Agent — M0

You are maintaining a source-informed Rust/Bevy 0.20.1 skeleton. Before changing code, read `AGENTS.md`, `docs/SOURCE_EVIDENCE.md`, `docs/ARCHITECTURE.md`, `docs/CONTRACTS.md`, `docs/BEVY_RUNTIME.md` and `agent/tasks.yaml`.

## Your task

1. Run `python3 scripts/check_architecture.py`.
2. Run `cargo fmt --all --check`, `cargo check --workspace`, `cargo test --workspace` and fix only genuine compile/lint errors without introducing game rules.
3. Validate that `apply_delta`/`undo_delta` restore exact state with duplicate or contradictory patches and failed mixed-patch transactions.
4. Audit all TODO / NotImplemented paths and confirm none present as a success result.
5. Update `docs/SOURCE_EVIDENCE.md` only if new evidence is inspected; never assume decompiled code is correct where failure markers exist.

## Do not

- Guess move/combat/supply formulas.
- Implement `observe` as an omniscient snapshot.
- Add UI/renderer before the headless domain pipeline compiles.
- Treat `GameState::empty_for_tests` as a real scenario.

## Deliverable

A compilable architecture skeleton, test report with commands/results, plus concise outstanding-rule uncertainty ledger. Then start M1 only on explicit direction.
