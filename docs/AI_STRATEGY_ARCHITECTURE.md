# v1.1: Multi-mission strategy framework

## Provenance and departure from original AI

`docs/AI_BEHAVIOR_SOURCE_MAP.md` records what the decompiled original AI actually did. The new strategy layer is a **new design**, not a faithful reconstruction. Legacy `MissionPipeline::select` remains accessible as the first-fit baseline; `AiCoordinator::new` retains legacy behavior. `AiCoordinator::with_decision` switches to the new decision provider.

## Interfaces

`MissionPipeline::propose_candidates` calls the same 23 registered mission implementations but **does not mark them executed** merely because they were considered. It yields candidate `Plan`s, which require previously audited per-step guards. `ClaimResolver` must then explicitly attest exclusive unit/HQ/hex reservations, quantitative resources and prerequisites. Default `MissingClaimResolver` returns `NotImplemented`.

`PlanEvaluator` scores a *bundle* of candidates given only `PlayerObservation` and `BoardQuery`. No hidden enemy fields. `Ok(None)` is unknown, not score=0. Default `MissingPlanEvaluator` returns `NotImplemented`. Scores are fixed-point `i64` with checked addition and explicit rationale. A real implementation should include objective value, combat effects, supply feasibility, future risks and uncertainty. These ARE NOT implemented here.

`PlanSearch` consumes bounded candidates, a per-observation `ResourceStockProvider`, and an injected evaluator. `BoundedSubsetSearch` is a deterministic **generic enumerator** with a strict visited-node bound. It is not MCTS or a battle planner. It compares bundles of nonoverlapping candidates under conservative resource and dependency constraints; it does not predict combat. `MissingPlanSearch` is an explicit stub for custom search backends. Multi-mission bundles are scored together, but the coordinator **only executes the first Mission**, obtains trusted commit feedback, checks the fresh observation, and then runs a new selection. This is model-predictive / receding-horizon dispatch rather than falsely assuming the bundle is already committed.

`Difficulty::{Normal,Hard,Expert}` controls bounded compute. All use identical observation and simulation privileges; changing budgets does not guarantee stronger AI. No buffs, privileged fog knowledge or extra resources. Explicit `StrategyLimits.horizon_turns` is advisory and does not imply a multi-turn model currently exists.

## Authority boundaries

`uoc-planning` depends only on `domain`, `observation`, `numerics`, not `simulation`, `runtime` or `bevy`. The only state-changing route remains `AiCoordinator -> Runtime -> Simulation` through `ActionIntent`. Neither `FutureOverlay` nor search predictions can commit a move. Any action rejection invalidates the active plan and triggers a later re-evaluation. A plan with unreviewed guards, unknown claims, unresolved resource stock or missing evaluation cannot dispatch.

## Planned work, in implementation order

1. Write observation-only, verified resource claim resolvers per action category, including HQ, supply, river/bridge and truck constraints.
2. Port enough Board analysis and a rules-faithful forward model for probabilistic combat, supply and territory effects; unknown enemy data must remain unknown.
3. Implement deterministic multi-term PlanEvaluator and test each term against source-recovered fixtures (not arbitrary weights).
4. Add beam/A*/MCTS and belief-state scenario sampling as independent `PlanSearch` implementations. Always cap nodes/elapsed budget and report truncation.
5. Add `BenchmarkRunner` in `apps/ai-benchmark`, run paired games with swapped factions and identical seed; report win/turn, targets, losses, supply, invalid actions, nodes/time; never display synthetic scores as measured results.
6. Validate mission generator idempotence: some legacy generators mutate their own per-turn caches; candidate enumeration must not consume a mission until chosen.

## Known limitations

- ResourceClaims are attestations from a caller, **not guaranteed by the type system** to match gameplay. The authoritative Simulation must always reject illegal intents.
- A missing quantitative stock is a hard error if a candidate attempts to reserve that resource.
- Search currently prunes exclusive conflicts and validates prerequisites/order/stock; an optimizer cannot safely schedule plans sharing a unit without explicit sequential-effect modelling.
- Without a credible forward model, multi-turn search horizon is metadata only.
- `run_once` semantics on unsuccessful selected plans need comparison against original AI behavior.
- No Rust compiler was available in the generation environment; compile tests must be run locally.
