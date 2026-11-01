# v1.1 — Pluggable cross-mission AI planning

This is a **new AI design**, not a claim that the original UOC2 AI used advanced combinatorial search.

- Preserved all original 23 registered Mission handlers, original `MissionPipeline::select`, guards, action feedback and authority boundary.
- `AiCoordinator::new` retains legacy-first-fit decision; `AiCoordinator::with_decision` accepts an injected `DecisionPolicy`.
- Added observation-only `CandidateGenerator`, `MissionCandidateGenerator`, verified `CandidatePlan` and `ResourceClaims` with hard conflicts and dependency checks.
- Added `Difficulty`/`StrategyLimits`, fixed-point `PlanScore`, `PlanEvaluator`, `PlanSearch` and a deterministic bounded generic subset search.
- Added `CompetitiveDecision`: evaluates cross-mission bundles but dispatches only the first Mission; next Mission requires fresh re-planning.
- Added `ForwardModel`, `BeliefSampler` interfaces; their implementations explicitly fail until real rules and uncertainty models are available.
- Added paired `BenchmarkRunner` trait and baseline/advanced scenario comparison entry points. The `ai-benchmark --profiles` command prints profile settings; `--run` still refuses to fabricate match data.
- Added `--mode strategy` to `scripts/test_progress.py` to test only the pure Rust planning crate with progress heartbeats, avoiding Bevy rebuilds.
- Added structural `scripts/check_strategy_contracts.py` plus Rust fixture tests covering bundle selection, conflicting unit claims, dependency order, unknown resource stock, unscored candidates, node budgets and coordinator feedback.

## Not implemented

- Tactical candidate generators (still return `NotImplemented`), actual combat/supply/territory evaluation, authenticated resource attestation, rules-faithful forward models, belief sampling, MCTS/beam search, full scenario games and measurable win-rate.
- Actual `cargo check` / `cargo test` was impossible in this generation container without Rust toolchain.
