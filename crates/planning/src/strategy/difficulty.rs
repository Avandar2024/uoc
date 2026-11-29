//! Algorithmic difficulty is compute budget, not extra information or free units.
use crate::actions::SearchBudget;
use crate::error::{PlanningError, PlanningResult};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Normal,
    Hard,
    Expert,
}
/// Hard resource ceilings; max_nodes counts explored (nonempty) subsets, not turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrategyLimits {
    pub max_nodes: usize,
    pub max_candidates: usize,
    pub max_bundle_size: usize,
    pub max_steps_per_plan: usize,
    /// Planning horizon is advisory for external estimators. This framework does
    /// not claim multi-turn prediction exists without a verified forward model.
    pub horizon_turns: u8,
}
impl Difficulty {
    pub fn limits(self) -> StrategyLimits {
        match self {
            Self::Normal => StrategyLimits {
                max_nodes: 32,
                max_candidates: 8,
                max_bundle_size: 1,
                max_steps_per_plan: 8,
                horizon_turns: 1,
            },
            Self::Hard => StrategyLimits {
                max_nodes: 256,
                max_candidates: 24,
                max_bundle_size: 3,
                max_steps_per_plan: 24,
                horizon_turns: 2,
            },
            Self::Expert => StrategyLimits {
                max_nodes: 2048,
                max_candidates: 64,
                max_bundle_size: 5,
                max_steps_per_plan: 48,
                horizon_turns: 3,
            },
        }
    }
}
impl StrategyLimits {
    pub fn bounded(self, host: SearchBudget) -> PlanningResult<Self> {
        if self.max_nodes == 0
            || self.max_candidates == 0
            || self.max_bundle_size == 0
            || self.max_steps_per_plan == 0
            || self.horizon_turns == 0
            || host.max_nodes == 0
            || host.max_candidates == 0
        {
            return Err(PlanningError::InvalidBudget);
        }
        Ok(Self {
            max_nodes: self.max_nodes.min(host.max_nodes),
            max_candidates: self.max_candidates.min(host.max_candidates),
            ..self
        })
    }
}
