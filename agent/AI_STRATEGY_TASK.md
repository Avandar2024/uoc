# AI strategy task

Read `docs/AI_STRATEGY_ARCHITECTURE.md` and follow `AGENTS.md` plus the applicable milestone. Keep `LegacyFirstFit` and `CompetitiveDecision` behind `DecisionPolicy`; planning remains observation-only with no simulation/Bevy dependency. Missing claim resolution, plan evaluation, forward modeling, and belief sampling must fail closed, never synthesize zero scores or empty claims as success. Preserve proposal/feedback lifecycle and revalidate after committed actions.

Acceptance: strategy contract checks, focused planning tests, and reproducible observable benchmark behavior pass where implemented. Report Cargo status and commands actually run.
