//! Lifecycle domain: source-informed API signatures; no game rule implementations.
use crate::{GameState, SimulationError};
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use uoc_domain::*;

/// `Game.action_start_turn(self, complete=False)`, decompiled_game.py:861.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_start_turn(
    _state: &GameState,
    _command: &IssuedCommand, _complete: &bool,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_start_turn"))
}

/// `Game.action_end_turn(self)`, decompiled_game.py:873.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_end_turn(
    _state: &GameState,
    _command: &IssuedCommand,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_end_turn"))
}

/// `Game.action_end_game(self)`, decompiled_game.py:876.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_end_game(
    _state: &GameState,
    _command: &IssuedCommand,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_end_game"))
}

/// `Game.action_surrender_game(self)`, decompiled_game.py:879.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_surrender_game(
    _state: &GameState,
    _command: &IssuedCommand,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_surrender_game"))
}

/// `Game.action_debug_end_game(self, objectives)`, decompiled_game.py:881.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_debug_end_game(
    _state: &GameState,
    _command: &IssuedCommand, _objectives: &DebugObjectivesUnresolved,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_debug_end_game"))
}

