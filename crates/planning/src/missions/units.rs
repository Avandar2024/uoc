//! Source-informed units missions.
//! All `find_future_state` implementations are deliberately unimplemented.
//! Never substitute a guessed heuristic or return `NoCandidate` to conceal a missing port.
use crate::{
    Mission, MissionContext, MissionKind, MissionSearchOutcome, PlanningError, PlanningResult,
};

/// Legacy `state/ai/missions/decompiled_units.py:57` class `EntrenchUnit`.
/// Config key: `entrench_unit`. Source file contains failure markers: `True`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Entrench unit.
/// Legacy _RUN_IT_ONCE=False; _INIT_RUN_DATA_ON=('ownership',).
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct EntrenchUnit;
impl Mission for EntrenchUnit {
    fn kind(&self) -> MissionKind {
        MissionKind::EntrenchUnit
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "EntrenchUnit.find_future_state",
        ))
    }
}

/// Legacy `state/ai/missions/decompiled_units.py:166` class `SetDefenseMarkers`.
/// Config key: `set_defense_markers`. Source file contains failure markers: `True`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Set defense markers to units.
/// Legacy _RUN_IT_ONCE=False; _INIT_RUN_DATA_ON=().
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct SetDefenseMarkers;
impl Mission for SetDefenseMarkers {
    fn kind(&self) -> MissionKind {
        MissionKind::SetDefenseMarkers
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "SetDefenseMarkers.find_future_state",
        ))
    }
}

/// Legacy `state/ai/missions/decompiled_units.py:124` class `AddSecurityUnit`.
/// Config key: `add_security_unit`. Source file contains failure markers: `True`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Adds security unit on front line cover.
/// Legacy _RUN_IT_ONCE=False; _INIT_RUN_DATA_ON=().
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct AddSecurityUnit;
impl Mission for AddSecurityUnit {
    fn kind(&self) -> MissionKind {
        MissionKind::AddSecurityUnit
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "AddSecurityUnit.find_future_state",
        ))
    }
}

/// Legacy `state/ai/missions/decompiled_units.py:146` class `EmergencySupplyUnit`.
/// Config key: `emergency_supply_unit`. Source file contains failure markers: `True`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Emergency supply unit.
/// Legacy _RUN_IT_ONCE=False; _INIT_RUN_DATA_ON=().
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct EmergencySupplyUnit;
impl Mission for EmergencySupplyUnit {
    fn kind(&self) -> MissionKind {
        MissionKind::EmergencySupplyUnit
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "EmergencySupplyUnit.find_future_state",
        ))
    }
}
