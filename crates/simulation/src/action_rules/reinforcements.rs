//! Reinforcements domain: source-informed API signatures; no game rule implementations.
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use crate::{GameState, SimulationError};
use uoc_domain::*;

/// `Game.action_deploy(self, hq_id, unit_id, fp_identifier)`, decompiled_game.py:968.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_deploy(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _unit_id: &UnitId,
    _fp_identifier: &ForcePoolIdentifier,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_deploy"))
}

/// `Game.action_reorg(self, hq_id, unit_id, fp_identifier)`, decompiled_game.py:972.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_reorg(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _unit_id: &UnitId,
    _fp_identifier: &ForcePoolIdentifier,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_reorg"))
}

/// `Game.action_transfer(self, hq_id, from_unit_id, to_unit_id, fp_identifier)`, decompiled_game.py:976.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_transfer(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _from_unit_id: &UnitId,
    _to_unit_id: &UnitId,
    _fp_identifier: &ForcePoolIdentifier,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_transfer"))
}

/// `Game.action_security_unit(self, hq_id, nationality, uv, steps, name_brief, name_full)`, decompiled_game.py:980.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_security_unit(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _nationality: &NationalityCode,
    _uv: &HexId,
    _steps: &i32,
    _name_brief: &String,
    _name_full: &String,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_security_unit"))
}
