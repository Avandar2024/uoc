//! Logistics domain: source-informed API signatures; no game rule implementations.
use crate::{GameState, SimulationError};
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use uoc_domain::*;

/// `Game.action_deploy_truck(self, uv)`, decompiled_game.py:896.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_deploy_truck(
    _state: &GameState,
    _command: &IssuedCommand, _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_deploy_truck"))
}

/// `Game.action_reorg_truck(self, uv)`, decompiled_game.py:899.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_reorg_truck(
    _state: &GameState,
    _command: &IssuedCommand, _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_reorg_truck"))
}

/// `Game.action_set_trucks(self, trucks)`, decompiled_game.py:902.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_set_trucks(
    _state: &GameState,
    _command: &IssuedCommand, _trucks: &Vec<TruckAllocation>,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_set_trucks"))
}

/// `Game.action_supply_emergency(self, hq_id, unit_id)`, decompiled_game.py:938.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_supply_emergency(
    _state: &GameState,
    _command: &IssuedCommand, _hq_id: &HqId, _unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_supply_emergency"))
}

/// `Game.action_motor_pool(self, hq_id, unit_id)`, decompiled_game.py:941.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_motor_pool(
    _state: &GameState,
    _command: &IssuedCommand, _hq_id: &HqId, _unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_motor_pool"))
}

/// `Game.action_supply_dump(self, hq_id, unit_id)`, decompiled_game.py:944.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_supply_dump(
    _state: &GameState,
    _command: &IssuedCommand, _hq_id: &HqId, _unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_supply_dump"))
}

/// `Game.action_air_supply(self, unit_id)`, decompiled_game.py:998.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_air_supply(
    _state: &GameState,
    _command: &IssuedCommand, _unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_air_supply"))
}

