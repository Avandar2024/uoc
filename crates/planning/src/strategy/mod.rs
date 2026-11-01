//! Receding-horizon, cross-mission planning. All inputs are faction-filtered.
//!
//! The legacy missions remain candidate providers. This module is a NEW design,
//! not a claim about Unity of Command 2's original implementation.
//! Algorithms may compare multi-mission bundles, but the executor only receives
//! the first plan; it must re-observe/replan before following the next mission.
//!
//! No game rules, enemy positions, supply or combat odds are approximated here.
pub mod candidate;
pub mod difficulty;
pub mod score;
pub mod search;
pub mod decision;
pub mod benchmark;
pub mod prediction;
pub use candidate::{CandidatePlan, CandidateContext, CandidateGenerator, MissionCandidateGenerator, ClaimResolver, MissingClaimResolver, ResourceClaims, ResourceKey, ResourceStockProvider, NoKnownStock, validate_bundle};
pub use difficulty::{Difficulty, StrategyLimits};
pub use score::{PlanEvaluator, PlanScore, MissingPlanEvaluator, EvaluationContext, ScoreBreakdown};
pub use search::{PlanSearch, SearchResult, SearchTrace, BoundedSubsetSearch, MissingPlanSearch};
pub use decision::{DecisionPolicy, LegacyFirstFit, CompetitiveDecision};
pub use prediction::{ForwardModel, ModelResult, MissingForwardModel, BeliefSampler, BeliefScenario, MissingBeliefSampler};
pub use benchmark::{BenchmarkCase, BenchmarkReport, BenchmarkRunner, MatchOutcome, MissingBenchmarkRunner};

#[cfg(test)]
mod tests;
