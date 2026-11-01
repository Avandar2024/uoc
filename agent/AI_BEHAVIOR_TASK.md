# AI behavior implementation contract for coding agents

Read `docs/AI_BEHAVIOR_SOURCE_MAP.md` **before** touching `crates/planning`. Use supplied `decompiled.tar` as a reference, not as executable source. Each contribution must cite source file and lines, and mark confidence. Algorithm work is **not** authorized by this milestone.

## Interfaces to preserve

- `MissionKind` corresponds to exactly 23 registered keys, not all Python mission classes.
- `MissionPipeline` processes **configured order**, which may differ by `play_level`. Never sort by score or enum index without a verified policy.
- `AiCoordinator` issues one action, then awaits trusted feedback; only successful commits advance the index and trigger postcondition verification.
- `GuardEvaluator` models skip/play/result conditions separately. Missing evaluator must fail explicitly.
- `BoardQuery` and `FutureOverlay` only consume sanitized observations; search branches cannot access `GameState`.
- `AiRouteService` returns `Option<RouteCandidate>` for normal unreachable routes, and `PlanningError` for a genuine failure or unported logic.
- Any budget exhaustion is a typed outcome and must not appear as a completed plan.

## Next separate milestones

1. **AIB1 — observation coverage**: audit every legacy `GameData`, `Board` field against `PlayerObservation`. Extend sanitized observation (not `Planning`) only after writing fog-of-war tests and deciding which fields are public to the owning faction.
2. **AIB2 — mission config**: obtain real `ai.yml`, parse per-mission typed parameters and validate play-level, run-once and invalidation policies. Do not infer YAML from the registration map.
3. **AIB3 — mission lifecycle**: write fixtures for `get_next_action` and per-step success/rejection/skip/undo, then implement coordinator behavior differences.
4. **AIB4 — Board/Target/Front evaluations**: translate known safe analyses, invalidation and cache key policy; add source-fidelity tests.
5. **AIB5 — playbooks and routers**: implement tactical procedures and route cost rules only after checking failing methods and original game behavior.
6. **AIB6 — runtime integration**: use private runtime AI host and authenticated seat; map `AiPulse::Proposal` to ActionIntent, correlate request IDs, feed actual ActionOutcome back, publish fresh observation. Never issue `ActionActor::System` for AI.
7. **AIB7 — differential tests**: compare decision traces, mission order and required resources on saved game fixtures, distinguishing hidden/visible enemy information.

## Gates

```sh
python3 -u scripts/test_progress.py --mode static
python3 -u scripts/test_progress.py --mode ai --heartbeat 5
cargo check -p uoc-runtime --features ai-support
cargo test -p uoc-planning
```

Report the tests **actually run**. A static check passing is not proof of Rust compilation.
