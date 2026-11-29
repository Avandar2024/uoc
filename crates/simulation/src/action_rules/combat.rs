//! Combat domain: source-informed API signatures; no game rule implementations.
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use crate::{GameState, SimulationError};
use uoc_domain::*;

/// `Game.action_combat(self, att_id, dfe_id)`, decompiled_game.py:893.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_combat(
    _state: &GameState,
    _command: &IssuedCommand,
    _att_id: &UnitId,
    _dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_combat"))
}

/// `Game.action_assault_crossing(self, hq_id, att_id, dfe_id)`, decompiled_game.py:932.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_assault_crossing(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _att_id: &UnitId,
    _dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_assault_crossing"))
}

/// `Game.action_pindown(self, hq_id, att_id, dfe_id)`, decompiled_game.py:947.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_pindown(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _att_id: &UnitId,
    _dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_pindown"))
}

/// `Game.action_set_piece_attack(self, hq_id, att_id, dfe_id)`, decompiled_game.py:950.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_set_piece_attack(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _att_id: &UnitId,
    _dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_set_piece_attack"))
}

/// `Game.action_suppressive_fire(self, hq_id, att_id, dfe_id)`, decompiled_game.py:953.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_suppressive_fire(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _att_id: &UnitId,
    _dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_suppressive_fire"))
}

/// `Game.action_naval_assault(self, att_id, dfe_id)`, decompiled_game.py:1007.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_naval_assault(
    _state: &GameState,
    _command: &IssuedCommand,
    _att_id: &UnitId,
    _dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_naval_assault"))
}
