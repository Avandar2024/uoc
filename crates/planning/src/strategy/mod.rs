//! Receding-horizon, cross-mission planning. All inputs are faction-filtered.
//!
//! The legacy missions remain candidate providers. This module is a NEW design,
//! not a claim about Unity of Command 2's original implementation.
//! Algorithms may compare multi-mission bundles, but the executor only receives
//! the first plan; it must re-observe/replan before following the next mission.
//!
//! No game rules, enemy positions, supply or combat odds are approximated here.
pub mod benchmark;
pub mod candidate;
pub mod decision;
pub mod difficulty;
pub mod prediction;
pub mod score;
pub mod search;
pub use benchmark::{
    BenchmarkCase, BenchmarkReport, BenchmarkRunner, MatchOutcome, MissingBenchmarkRunner,
};
pub use candidate::{
    CandidateContext, CandidateGenerator, CandidatePlan, ClaimResolver, MissingClaimResolver,
    MissionCandidateGenerator, NoKnownStock, ResourceClaims, ResourceKey, ResourceStockProvider,
    validate_bundle,
};
pub use decision::{CompetitiveDecision, DecisionPolicy, LegacyFirstFit};
pub use difficulty::{Difficulty, StrategyLimits};
pub use prediction::{
    BeliefSampler, BeliefScenario, ForwardModel, MissingBeliefSampler, MissingForwardModel,
    ModelResult,
};
pub use score::{
    EvaluationContext, MissingPlanEvaluator, PlanEvaluator, PlanScore, ScoreBreakdown,
};
pub use search::{BoundedSubsetSearch, MissingPlanSearch, PlanSearch, SearchResult, SearchTrace};

#[cfg(test)]
mod tests;
