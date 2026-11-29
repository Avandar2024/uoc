//! The mission manager is ordered, stateful and source-configured.
//! `Mission.find_future_state()` may return no candidate (normal) or a plan.
//! Searches must not mutate the real game state. Execution is owned by Runtime.
use crate::actions::{Plan, SearchBudget};
use crate::board::{BoardQuery, ChangeSet};
use crate::catalog::MissionKind;
use crate::config::RunPolicy;
use crate::error::PlanningResult;
use uoc_observation::PlayerObservation;

pub mod headquarters;
pub mod infrastructure;
pub mod logistics;
pub mod objectives;
pub mod tactical;
pub mod units;

#[derive(Clone, Copy)]
pub struct MissionContext<'a> {
    pub observed: &'a PlayerObservation,
    pub board: &'a dyn BoardQuery,
    pub budget: SearchBudget,
}
#[derive(Clone, Debug)]
pub enum MissionSearchOutcome {
    NoCandidate,
    Proposed(Plan),
    /// Used when a heuristic needs a source-defined datum not present in observation.
    Deferred {
        reason: &'static str,
    },
}
/// Each legacy mission class gets one typed Rust skeleton in `missions/`.
pub trait Mission: Send {
    fn kind(&self) -> MissionKind;
    fn find_future_state(
        &mut self,
        context: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome>;
    /// Mirrors legacy `_INIT_RUN_DATA_ON` and `set_clean`. Reinitialization triggers
    /// remain explicit until the original per-class dependency tags are validated.
    fn invalidate(&mut self, _changes: &ChangeSet) {}
}
struct MissionEntry {
    mission: Box<dyn Mission>,
    policy: RunPolicy,
    ran_since_invalidated: bool,
}
#[derive(Default)]
pub struct MissionPipeline {
    entries: Vec<MissionEntry>,
}
impl MissionPipeline {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn push(&mut self, mission: Box<dyn Mission>, policy: RunPolicy) {
        self.entries.push(MissionEntry {
            mission,
            policy,
            ran_since_invalidated: false,
        });
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn begin_turn(&mut self) {
        // A new mission lifecycle begins each AI turn. Avoid stale once-only flags.
        for entry in &mut self.entries {
            entry.ran_since_invalidated = false;
        }
    }
    pub fn invalidate(&mut self, changes: &ChangeSet) {
        for entry in &mut self.entries {
            let resets = entry.mission.kind().descriptor().is_some_and(|desc| {
                changes.iter().any(|tag| {
                    *tag == crate::board::ChangeTag::Unclassified
                        || desc.legacy_reinit_on.contains(&tag.legacy_name())
                })
            });
            if resets {
                entry.mission.invalidate(changes);
                entry.ran_since_invalidated = false;
            }
        }
    }
    /// Generate up to `limit` alternative mission plans WITHOUT marking run-once
    /// missions executed. Generators must be idempotent for a fixed observation;
    /// legacy mission implementations with destructive reads require adaptation.
    /// Deferred and NoCandidate are not silent replacements for missing algorithms.
    pub fn propose_candidates(
        &mut self,
        context: MissionContext<'_>,
        limit: usize,
    ) -> PlanningResult<Vec<Plan>> {
        if limit == 0 {
            return Err(crate::PlanningError::InvalidBudget);
        }
        let mut result = Vec::new();
        for entry in &mut self.entries {
            if entry.policy == RunPolicy::OnceUntilInvalidated && entry.ran_since_invalidated {
                continue;
            }
            match entry.mission.find_future_state(context)? {
                MissionSearchOutcome::NoCandidate | MissionSearchOutcome::Deferred { .. } => {}
                MissionSearchOutcome::Proposed(plan) => {
                    plan.validate_shape()?;
                    if plan.origin != entry.mission.kind() {
                        return Err(crate::PlanningError::InvalidCandidate {
                            reason: "mission result origin mismatch",
                        });
                    }
                    result.push(plan);
                    if result.len() >= limit {
                        break;
                    }
                }
            }
        }
        Ok(result)
    }
    /// The decision policy marks only the Mission actually selected for execution.
    /// Considering a candidate is not running it.
    pub fn mark_selected(&mut self, kind: crate::catalog::MissionKind) {
        for entry in &mut self.entries {
            if entry.mission.kind() == kind {
                entry.ran_since_invalidated = true;
                break;
            }
        }
    }
    /// Returns the FIRST applicable proposal, as in `AI.tick`.
    pub fn select(&mut self, context: MissionContext<'_>) -> PlanningResult<Option<Plan>> {
        for entry in &mut self.entries {
            if entry.policy == RunPolicy::OnceUntilInvalidated && entry.ran_since_invalidated {
                continue;
            }
            match entry.mission.find_future_state(context)? {
                MissionSearchOutcome::NoCandidate => {}
                MissionSearchOutcome::Deferred { .. } => { /* Defer this mission; consider others */
                }
                MissionSearchOutcome::Proposed(plan) => {
                    plan.validate_shape()?;
                    if plan.origin != entry.mission.kind() {
                        return Err(crate::PlanningError::InvalidCandidate {
                            reason: "mission result origin mismatch",
                        });
                    }
                    entry.ran_since_invalidated = true;
                    return Ok(Some(plan));
                }
            }
        }
        Ok(None)
    }
}
