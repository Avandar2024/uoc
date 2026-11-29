//! Bounded generic subset search. This is coordination scaffolding, NOT tactics.
//! Scoring and resource estimates are injected; no fake UOC2 rules are embedded.
use super::candidate::{CandidatePlan, ResourceKey, conflicts, validate_bundle};
use super::difficulty::StrategyLimits;
use super::score::{EvaluationContext, PlanEvaluator, ScoreBreakdown};
use crate::error::{PlanningError, PlanningResult};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchTrace {
    pub visited_nodes: usize,
    pub feasible_bundles: usize,
    pub unscored_bundles: usize,
    pub truncated: bool,
}
#[derive(Clone, Debug)]
pub struct SearchResult {
    /// Indices into the *unmodified* candidate slice, in execution order.
    pub selected_indices: Vec<usize>,
    pub score: Option<ScoreBreakdown>,
    pub trace: SearchTrace,
}
pub trait PlanSearch: Send {
    fn search(
        &mut self,
        context: EvaluationContext<'_>,
        candidates: &[CandidatePlan],
        stock: &BTreeMap<ResourceKey, u32>,
        evaluator: &dyn PlanEvaluator,
        limits: StrategyLimits,
    ) -> PlanningResult<SearchResult>;
}
pub struct MissingPlanSearch;
impl PlanSearch for MissingPlanSearch {
    fn search(
        &mut self,
        _: EvaluationContext<'_>,
        _: &[CandidatePlan],
        _: &BTreeMap<ResourceKey, u32>,
        _: &dyn PlanEvaluator,
        _: StrategyLimits,
    ) -> PlanningResult<SearchResult> {
        Err(PlanningError::NotImplemented("advanced search backend"))
    }
}
/// Deterministic bounded enumeration for smoke tests and first integrations.
/// Work is O(nodes * bundle validation). Nodes are strictly bounded, so no hang.
/// Increasing the budget MAY improve results, but does not guarantee stronger AI.
#[derive(Default)]
pub struct BoundedSubsetSearch;
impl PlanSearch for BoundedSubsetSearch {
    fn search(
        &mut self,
        context: EvaluationContext<'_>,
        candidates: &[CandidatePlan],
        stock: &BTreeMap<ResourceKey, u32>,
        evaluator: &dyn PlanEvaluator,
        limits: StrategyLimits,
    ) -> PlanningResult<SearchResult> {
        if limits.max_nodes == 0 || limits.max_candidates == 0 || limits.max_bundle_size == 0 {
            return Err(PlanningError::InvalidBudget);
        }
        let n = candidates.len().min(limits.max_candidates);
        let mut trace = SearchTrace::default();
        let mut best: Option<(Vec<usize>, ScoreBreakdown)> = None;
        // Enumerate in stable source order. Never silently shuffle candidates.
        // Depth-first stack; every nonempty subset consumes one node of budget.
        let mut stack: Vec<Vec<usize>> = vec![Vec::new()];
        while let Some(prefix) = stack.pop() {
            if !prefix.is_empty() {
                if trace.visited_nodes >= limits.max_nodes {
                    trace.truncated = true;
                    break;
                }
                trace.visited_nodes += 1;
                match validate_bundle(candidates, &prefix, stock) {
                    Ok(()) => {
                        trace.feasible_bundles += 1;
                        let selected: Vec<&CandidatePlan> =
                            prefix.iter().map(|&i| &candidates[i]).collect();
                        match evaluator.evaluate(
                            EvaluationContext {
                                observed: context.observed,
                                board: context.board,
                                horizon_turns: context.horizon_turns,
                            },
                            &selected,
                        )? {
                            Some(score) => {
                                let better = best.as_ref().is_none_or(|(old, prev)| {
                                    score.value > prev.value
                                        || (score.value == prev.value && prefix < *old)
                                });
                                if better {
                                    best = Some((prefix.clone(), score));
                                }
                            }
                            None => trace.unscored_bundles += 1,
                        }
                    }
                    Err(PlanningError::MissingObservation) => {
                        return Err(PlanningError::MissingObservation);
                    }
                    Err(PlanningError::InvalidCandidate { .. }) => {} // rejected conflicting bundle
                    Err(other) => return Err(other),
                }
            }
            if prefix.len() >= limits.max_bundle_size {
                continue;
            }
            let start = prefix.last().map_or(0, |i| i + 1);
            // Push reverse so ascending candidate order is visited first.
            for index in (start..n).rev() {
                if prefix
                    .iter()
                    .any(|&previous| conflicts(&candidates[previous], &candidates[index]))
                {
                    continue;
                }
                let mut branch = prefix.clone();
                branch.push(index);
                stack.push(branch);
            }
        }
        // Comparing a scored candidate to an unknown but feasible alternative
        // would invent an ordering. Refuse the entire decision instead.
        if trace.unscored_bundles > 0 {
            return Err(PlanningError::MissingObservation);
        }
        if let Some((selected_indices, score)) = best {
            Ok(SearchResult {
                selected_indices,
                score: Some(score),
                trace,
            })
        } else {
            Ok(SearchResult {
                selected_indices: Vec::new(),
                score: None,
                trace,
            })
        }
    }
}
