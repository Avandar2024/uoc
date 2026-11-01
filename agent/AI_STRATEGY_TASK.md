# Agent task: implement strong AI without bypassing rule boundaries

## Hard rules
- Keep `AiCoordinator` as the only proposal/feedback lifecycle and `Simulation` as the only authority.
- `MissionPipeline` produces plans; `ClaimResolver` and `PlanEvaluator` are responsible for evidence. Never replace a missing score/resource with `0`, `Ok(None)` or empty claims.
- PlanSearch must respect `StrategyLimits`. Never decode hidden enemy data or import simulation into planning.
- Every plan dispatched must have verified step guards, source-reviewed claims, a permitted bundle and a fresh observation.
- Every costly search must expose bounded work and diagnostic counts; test with --mode ai --heartbeat 5.

## Integration tasks
1. S0 candidate provenance and resource claims for each of 63 actions.
2. S1 model-specific Board/evaluator traits and uncertainty model.
3. S2 constrained beam search and multi-turn rollouts (separate modules).
4. S3 benchmark runner with trusted simulator and opposing sides swapped.
5. S4 paired A/B regression against legacy-first-fit baseline, deterministic seeds.

## Acceptance
- `python3 -u scripts/test_progress.py --mode static`
- `cargo check --workspace`
- `cargo test -p uoc-planning -- --nocapture`
- `python3 -u scripts/test_progress.py --mode ai --heartbeat 5`
- Test: two plans contend for a unit; test: missing stock returns error; test: dependency order; test: no scoring does not silently produce a plan; test: step needs fresh post-commit observation; test: tie-break deterministic.
