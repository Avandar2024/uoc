//! Movement domain: source-informed API signatures; no game rule implementations.
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use crate::{GameState, SimulationError};
use uoc_domain::*;

/// `Game.action_move(self, unit_id, route)`, decompiled_game.py:890.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_move(
    _state: &GameState,
    _command: &IssuedCommand,
    _unit_id: &UnitId,
    _route: &Vec<HexId>,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_move"))
}

/// `Game.action_enroute_unit(self, unit_id, uv)`, decompiled_game.py:905.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_enroute_unit(
    _state: &GameState,
    _command: &IssuedCommand,
    _unit_id: &UnitId,
    _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_enroute_unit"))
}

/// `Game.action_enroute_hq(self, hq_id, uv)`, decompiled_game.py:908.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_enroute_hq(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_enroute_hq"))
}

/// `Game.action_naval_landing(self, unit_id, uv)`, decompiled_game.py:1004.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_naval_landing(
    _state: &GameState,
    _command: &IssuedCommand,
    _unit_id: &UnitId,
    _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_naval_landing"))
}

/// `Game.action_para_drop(self, unit_id, uv)`, decompiled_game.py:1010.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_para_drop(
    _state: &GameState,
    _command: &IssuedCommand,
    _unit_id: &UnitId,
    _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_para_drop"))
}
