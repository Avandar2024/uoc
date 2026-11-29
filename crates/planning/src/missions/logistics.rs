//! Source-informed logistics missions.
//! All `find_future_state` implementations are deliberately unimplemented.
//! Never substitute a guessed heuristic or return `NoCandidate` to conceal a missing port.
use crate::{
    Mission, MissionContext, MissionKind, MissionSearchOutcome, PlanningError, PlanningResult,
};

/// Legacy `state/ai/missions/decompiled_supply.py:8` class `ClearRailCut`.
/// Config key: `clear_rail_cut`. Source file contains failure markers: `False`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Clear rail cut with a move.
/// Legacy _RUN_IT_ONCE=False; _INIT_RUN_DATA_ON=().
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct ClearRailCut;
impl Mission for ClearRailCut {
    fn kind(&self) -> MissionKind {
        MissionKind::ClearRailCut
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "ClearRailCut.find_future_state",
        ))
    }
}

/// Legacy `state/ai/missions/decompiled_supply.py:53` class `ReorgTruck`.
/// Config key: `reorg_truck`. Source file contains failure markers: `False`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Reorg not needed trucks.
/// Legacy _RUN_IT_ONCE=False; _INIT_RUN_DATA_ON=().
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct ReorgTruck;
impl Mission for ReorgTruck {
    fn kind(&self) -> MissionKind {
        MissionKind::ReorgTruck
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "ReorgTruck.find_future_state",
        ))
    }
}

/// Legacy `state/ai/missions/decompiled_supply.py:92` class `DeployTruck`.
/// Config key: `deploy_truck`. Source file contains failure markers: `False`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Deploy not needed trucks.
/// Legacy _RUN_IT_ONCE=False; _INIT_RUN_DATA_ON=().
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct DeployTruck;
impl Mission for DeployTruck {
    fn kind(&self) -> MissionKind {
        MissionKind::DeployTruck
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "DeployTruck.find_future_state",
        ))
    }
}

/// Legacy `state/ai/missions/decompiled_supply.py:139` class `CutEnemySupply`.
/// Config key: `cut_enemy_supply`. Source file contains failure markers: `False`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Cut enemy supply.
/// Legacy _RUN_IT_ONCE=False; _INIT_RUN_DATA_ON=().
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct CutEnemySupply;
impl Mission for CutEnemySupply {
    fn kind(&self) -> MissionKind {
        MissionKind::CutEnemySupply
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "CutEnemySupply.find_future_state",
        ))
    }
}
