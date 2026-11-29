//! Two interoperable decision policies share the same fail-closed AI executor.
//! The competitive policy evaluates *bundles*, then submits only the first
//! Mission. Remaining bundle members are merely planning evidence: replan on
//! a fresh observation rather than assuming previous hypotheses came true.
use super::candidate::{
    CandidateContext, CandidateGenerator, ClaimResolver, MissionCandidateGenerator, NoKnownStock,
    ResourceStockProvider,
};
use super::difficulty::{Difficulty, StrategyLimits};
use super::score::{EvaluationContext, PlanEvaluator};
use super::search::PlanSearch;
use crate::actions::Plan;
use crate::error::{PlanningError, PlanningResult};
use crate::missions::{MissionContext, MissionPipeline};

pub trait DecisionPolicy: Send {
    fn select(
        &mut self,
        pipeline: &mut MissionPipeline,
        context: MissionContext<'_>,
    ) -> PlanningResult<Option<Plan>>;
    fn begin_turn(&mut self) {}
}
/// Legacy behavior remains an explicit baseline, not the only scheduler.
#[derive(Default)]
pub struct LegacyFirstFit;
impl DecisionPolicy for LegacyFirstFit {
    fn select(
        &mut self,
        pipeline: &mut MissionPipeline,
        context: MissionContext<'_>,
    ) -> PlanningResult<Option<Plan>> {
        pipeline.select(context)
    }
}
/// Wires independently replaceable candidate ownership analysis, multi-mission
/// evaluation, and bounded search. Until all providers are supplied, errors
/// propagate; no fallback is made to hidden game state or guessed scores.
pub struct CompetitiveDecision {
    pub difficulty: Difficulty,
    pub claim_resolver: Box<dyn ClaimResolver>,
    pub evaluator: Box<dyn PlanEvaluator>,
    pub search: Box<dyn PlanSearch>,
    /// Source of per-revision visible resource stocks. No authority access.
    pub stock_provider: Box<dyn ResourceStockProvider>,
    pub last_search: Option<super::search::SearchTrace>,
}
impl CompetitiveDecision {
    pub fn new(
        difficulty: Difficulty,
        claim_resolver: Box<dyn ClaimResolver>,
        evaluator: Box<dyn PlanEvaluator>,
        search: Box<dyn PlanSearch>,
    ) -> Self {
        Self {
            difficulty,
            claim_resolver,
            evaluator,
            search,
            stock_provider: Box::new(NoKnownStock),
            last_search: None,
        }
    }
    pub fn limits(&self, context: MissionContext<'_>) -> PlanningResult<StrategyLimits> {
        self.difficulty.limits().bounded(context.budget)
    }
}
impl DecisionPolicy for CompetitiveDecision {
    fn select(
        &mut self,
        pipeline: &mut MissionPipeline,
        context: MissionContext<'_>,
    ) -> PlanningResult<Option<Plan>> {
        let limits = self.limits(context)?;
        let candidate_ctx = CandidateContext {
            observed: context.observed,
            board: context.board,
            budget: crate::actions::SearchBudget {
                max_nodes: context.budget.max_nodes,
                max_candidates: limits.max_candidates,
            },
        };
        let plans = {
            // Reborrow instead of moving the &mut pipeline: it is needed again
            // when we mark the selected mission after the search.
            let mut generator = MissionCandidateGenerator {
                pipeline: &mut *pipeline,
            };
            generator.generate(candidate_ctx)?
        };
        if plans.is_empty() {
            return Ok(None);
        }
        let mut candidates = Vec::new();
        for plan in plans {
            if plan.steps.len() > limits.max_steps_per_plan {
                continue;
            }
            candidates.push(self.claim_resolver.resolve(candidate_ctx, plan)?);
        }
        if candidates.is_empty() {
            return Ok(None);
        }
        let stock = self.stock_provider.visible_stock(candidate_ctx)?;
        let selection = self.search.search(
            EvaluationContext {
                observed: context.observed,
                board: context.board,
                horizon_turns: limits.horizon_turns,
            },
            &candidates,
            &stock,
            self.evaluator.as_ref(),
            limits,
        )?;
        if selection.trace.visited_nodes > limits.max_nodes {
            return Err(PlanningError::InvalidCandidate {
                reason: "search exceeded node budget",
            });
        }
        self.last_search = Some(selection.trace);
        // Revalidate an injected/third-party search implementation: it cannot
        // bypass conflict checks, budgets or order constraints.
        if selection.selected_indices.is_empty() {
            if selection.score.is_some() {
                return Err(PlanningError::InvalidCandidate {
                    reason: "score without selected bundle",
                });
            }
            return Ok(None);
        }
        if selection.score.is_none() {
            return Err(PlanningError::InvalidCandidate {
                reason: "unscored search result cannot execute",
            });
        }
        if selection.selected_indices.len() > limits.max_bundle_size {
            return Err(PlanningError::InvalidCandidate {
                reason: "search exceeded bundle size",
            });
        }
        super::candidate::validate_bundle(&candidates, &selection.selected_indices, &stock)?;
        // The search backend is not trusted to assert its own evaluation.
        let chosen: Vec<_> = selection
            .selected_indices
            .iter()
            .map(|&i| &candidates[i])
            .collect();
        let checked = self.evaluator.evaluate(
            EvaluationContext {
                observed: context.observed,
                board: context.board,
                horizon_turns: limits.horizon_turns,
            },
            &chosen,
        )?;
        if checked.as_ref().map(|x| x.value) != selection.score.as_ref().map(|x| x.value) {
            return Err(PlanningError::InvalidCandidate {
                reason: "search reported unverified score",
            });
        }
        let first = selection.selected_indices[0];
        let plan = candidates[first].plan().clone();
        pipeline.mark_selected(plan.origin);
        Ok(Some(plan))
    }
    fn begin_turn(&mut self) {
        self.last_search = None;
    }
}
