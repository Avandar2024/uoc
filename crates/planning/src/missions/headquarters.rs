//! Source-informed headquarters missions.
//! All `find_future_state` implementations are deliberately unimplemented.
//! Never substitute a guessed heuristic or return `NoCandidate` to conceal a missing port.
use crate::{
    Mission, MissionContext, MissionKind, MissionSearchOutcome, PlanningError, PlanningResult,
};

/// Legacy `state/ai/missions/decompiled_hqs.py:14` class `DeployHQ`.
/// Config key: `deploy_hq`. Source file contains failure markers: `True`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Deploy disbanded HQs.
/// Legacy _RUN_IT_ONCE=False; _INIT_RUN_DATA_ON=('ownership',).
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct DeployHQ;
impl Mission for DeployHQ {
    fn kind(&self) -> MissionKind {
        MissionKind::DeployHQ
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented("DeployHQ.find_future_state"))
    }
}

/// Legacy `state/ai/missions/decompiled_hqs.py:42` class `MoveHQ`.
/// Config key: `move_hq`. Source file contains failure markers: `True`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Move HQ into better position.
/// Legacy _RUN_IT_ONCE=False; _INIT_RUN_DATA_ON=().
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct MoveHQ;
impl Mission for MoveHQ {
    fn kind(&self) -> MissionKind {
        MissionKind::MoveHQ
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented("MoveHQ.find_future_state"))
    }
}
