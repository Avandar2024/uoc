//! Source-informed infrastructure missions.
//! All `find_future_state` implementations are deliberately unimplemented.
//! Never substitute a guessed heuristic or return `NoCandidate` to conceal a missing port.
use crate::{
    Mission, MissionContext, MissionKind, MissionSearchOutcome, PlanningError, PlanningResult,
};

/// Legacy `state/ai/missions/decompiled_bridges.py:7` class `RepairBridge`.
/// Config key: `repair_bridge`. Source file contains failure markers: `False`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Repairs bridge on AI supply network.
/// Legacy _RUN_IT_ONCE=False; _INIT_RUN_DATA_ON=().
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct RepairBridge;
impl Mission for RepairBridge {
    fn kind(&self) -> MissionKind {
        MissionKind::RepairBridge
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "RepairBridge.find_future_state",
        ))
    }
}

/// Legacy `state/ai/missions/decompiled_bridges.py:29` class `DestroyBridge`.
/// Config key: `destroy_bridge`. Source file contains failure markers: `False`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Destroy bridge on enemy route to the objective(s), to obstruct movement.
/// Legacy _RUN_IT_ONCE=False; _INIT_RUN_DATA_ON=().
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct DestroyBridge;
impl Mission for DestroyBridge {
    fn kind(&self) -> MissionKind {
        MissionKind::DestroyBridge
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "DestroyBridge.find_future_state",
        ))
    }
}
