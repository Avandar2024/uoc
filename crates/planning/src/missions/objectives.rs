//! Source-informed objectives missions.
//! All `find_future_state` implementations are deliberately unimplemented.
//! Never substitute a guessed heuristic or return `NoCandidate` to conceal a missing port.
use crate::{
    Mission, MissionContext, MissionKind, MissionSearchOutcome, PlanningError, PlanningResult,
};

/// Legacy `state/ai/missions/decompiled_objectives_defend.py:11` class `ObjectivesDefendStatic`.
/// Config key: `objectives_static`. Source file contains failure markers: `False`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Leave units on not static positions.
/// Legacy _RUN_IT_ONCE=True; _INIT_RUN_DATA_ON=().
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct ObjectivesDefendStatic;
impl Mission for ObjectivesDefendStatic {
    fn kind(&self) -> MissionKind {
        MissionKind::ObjectivesStatic
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "ObjectivesDefendStatic.find_future_state",
        ))
    }
}

/// Legacy `state/ai/missions/decompiled_objectives_defend.py:24` class `ObjectivesDefendPlaceUnit`.
/// Config key: `objectives_defend_place_unit`. Source file contains failure markers: `False`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Place units on not occupied objectives.
/// Legacy _RUN_IT_ONCE=True; _INIT_RUN_DATA_ON=('ownership', 'fow', 'kill_enemy').
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct ObjectivesDefendPlaceUnit;
impl Mission for ObjectivesDefendPlaceUnit {
    fn kind(&self) -> MissionKind {
        MissionKind::ObjectivesDefendPlaceUnit
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "ObjectivesDefendPlaceUnit.find_future_state",
        ))
    }
}

/// Legacy `state/ai/missions/decompiled_objectives_defend.py:148` class `ObjectivesDefendFrontLine`.
/// Config key: `objectives_defend_front_line`. Source file contains failure markers: `False`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Position units on the front line to prevent enemy movement toward objectives in the next turn..
/// Legacy _RUN_IT_ONCE=True; _INIT_RUN_DATA_ON=().
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct ObjectivesDefendFrontLine;
impl Mission for ObjectivesDefendFrontLine {
    fn kind(&self) -> MissionKind {
        MissionKind::ObjectivesDefendFrontLine
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "ObjectivesDefendFrontLine.find_future_state",
        ))
    }
}

/// Legacy `state/ai/missions/decompiled_objectives_defend.py:189` class `ObjectivesDefendStrategic`.
/// Config key: `objectives_defend_strategic`. Source file contains failure markers: `False`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Position units on strategic positions on enemy route to objectives.
/// Legacy _RUN_IT_ONCE=True; _INIT_RUN_DATA_ON=('ownership', 'fow', 'kill_enemy').
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct ObjectivesDefendStrategic;
impl Mission for ObjectivesDefendStrategic {
    fn kind(&self) -> MissionKind {
        MissionKind::ObjectivesDefendStrategic
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "ObjectivesDefendStrategic.find_future_state",
        ))
    }
}

/// Legacy `state/ai/missions/decompiled_objectives_capture.py:33` class `AttackTargets`.
/// Config key: `attack_targets`. Source file contains failure markers: `False`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Attack enemy units on targets.
/// Legacy _RUN_IT_ONCE=False; _INIT_RUN_DATA_ON=('ownership', 'fow', 'kill_enemy').
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct AttackTargets;
impl Mission for AttackTargets {
    fn kind(&self) -> MissionKind {
        MissionKind::AttackTargets
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "AttackTargets.find_future_state",
        ))
    }
}

/// Legacy `state/ai/missions/decompiled_objectives_capture.py:56` class `KillTargets`.
/// Config key: `kill_targets`. Source file contains failure markers: `False`.
/// TODO: port mission-specific initialization, ranking, preconditions and replay checks.
/// Source intent: Kill enemy units on targets.
/// Legacy _RUN_IT_ONCE=False; _INIT_RUN_DATA_ON=('ownership', 'fow', 'kill_enemy').
/// In the future verify exact prerequisites, available actions, resource budget,
/// candidate ranking, and postcondition checks against reference fixtures.
#[derive(Default)]
pub struct KillTargets;
impl Mission for KillTargets {
    fn kind(&self) -> MissionKind {
        MissionKind::KillTargets
    }
    fn find_future_state(
        &mut self,
        _ctx: MissionContext<'_>,
    ) -> PlanningResult<MissionSearchOutcome> {
        Err(PlanningError::NotImplemented(
            "KillTargets.find_future_state",
        ))
    }
}
