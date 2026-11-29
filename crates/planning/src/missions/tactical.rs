//! Source-informed tactical missions.
//! All `find_future_state` implementations are deliberately unimplemented.
//! Never substitute a guessed heuristic or return `NoCandidate` to conceal a missing port.
use crate::{
    Mission, MissionContext, MissionKind, MissionSearchOutcome, PlanningError, PlanningResult,
};

/// Legacy `state/ai/missions/decompiled_position_units.py:7` class `MoveUnitsToBetterPosition`.
/// Config key: `move_units_to_better_position`. Source file contains failure markers: `False`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Move units in the back to better position.
/// Legacy _RUN_IT_ONCE=True; _INIT_RUN_DATA_ON=().
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct MoveUnitsToBetterPosition;
impl Mission for MoveUnitsToBetterPosition {
    fn kind(&self) -> MissionKind {
        MissionKind::MoveUnitsToBetterPosition
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "MoveUnitsToBetterPosition.find_future_state",
        ))
    }
}

/// Legacy `state/ai/missions/decompiled_questionable.py:23` class `OpportunisticAttack`.
/// Config key: `opportunistic_attack`. Source file contains failure markers: `False`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Opportunistic attack.
/// Legacy _RUN_IT_ONCE=False; _INIT_RUN_DATA_ON=().
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct OpportunisticAttack;
impl Mission for OpportunisticAttack {
    fn kind(&self) -> MissionKind {
        MissionKind::OpportunisticAttack
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "OpportunisticAttack.find_future_state",
        ))
    }
}

/// Legacy `state/ai/missions/decompiled_questionable.py:48` class `OpportunisticMoveAndAttack`.
/// Config key: `opportunistic_move_and_attack`. Source file contains failure markers: `False`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Opportunistic move and attack.
/// Legacy _RUN_IT_ONCE=False; _INIT_RUN_DATA_ON=().
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct OpportunisticMoveAndAttack;
impl Mission for OpportunisticMoveAndAttack {
    fn kind(&self) -> MissionKind {
        MissionKind::OpportunisticMoveAndAttack
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "OpportunisticMoveAndAttack.find_future_state",
        ))
    }
}

/// Legacy `state/ai/missions/decompiled_attacks.py:8` class `TheaterAssetAttacks`.
/// Config key: `theater_asset_attacks`. Source file contains failure markers: `False`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Attack with theater assets.
/// Legacy _RUN_IT_ONCE=False; _INIT_RUN_DATA_ON=().
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct TheaterAssetAttacks;
impl Mission for TheaterAssetAttacks {
    fn kind(&self) -> MissionKind {
        MissionKind::TheaterAssetAttacks
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "TheaterAssetAttacks.find_future_state",
        ))
    }
}

/// Legacy `state/ai/missions/decompiled_questionable.py:9` class `FixEntrenchedUnits`.
/// Config key: `fix_entrenched_units`. Source file contains failure markers: `False`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Set entrenched units to be not movable.
/// Legacy _RUN_IT_ONCE=True; _INIT_RUN_DATA_ON=().
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct FixEntrenchedUnits;
impl Mission for FixEntrenchedUnits {
    fn kind(&self) -> MissionKind {
        MissionKind::FixEntrenchedUnits
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "FixEntrenchedUnits.find_future_state",
        ))
    }
}
