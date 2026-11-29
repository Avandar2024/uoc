//! Headquarters domain: source-informed API signatures; no game rule implementations.
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use crate::{GameState, SimulationError};
use uoc_domain::*;

/// `Game.action_hq_move(self, hq_id, uv)`, decompiled_game.py:911.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_hq_move(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_hq_move"))
}

/// `Game.action_hq_reorg(self, hq_id)`, decompiled_game.py:914.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_hq_reorg(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_hq_reorg"))
}

/// `Game.action_hq_upgrade(self, hq_id, desc)`, decompiled_game.py:917.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_hq_upgrade(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _desc: &UpgradeDescription,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_hq_upgrade"))
}

/// `Game.action_entrenchment(self, hq_id, unit_id)`, decompiled_game.py:935.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_entrenchment(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_entrenchment"))
}

/// `Game.action_no_retreat(self, hq_id, unit_id)`, decompiled_game.py:956.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_no_retreat(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_no_retreat"))
}

/// `Game.action_rearguard(self, hq_id, unit_id)`, decompiled_game.py:959.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_rearguard(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_rearguard"))
}

/// `Game.action_elastic_defense(self, hq_id, unit_id)`, decompiled_game.py:962.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_elastic_defense(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_elastic_defense"))
}

/// `Game.action_recon_in_force(self, hq_id, unit_id, uv)`, decompiled_game.py:965.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_recon_in_force(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _unit_id: &UnitId,
    _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_recon_in_force"))
}
