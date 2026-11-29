//! Cards domain: source-informed API signatures; no game rule implementations.
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use crate::{GameState, SimulationError};
use uoc_domain::*;

/// `Game.action_recoup_card(self, position)`, decompiled_game.py:1013.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_recoup_card(
    _state: &GameState,
    _command: &IssuedCommand,
    _position: &CardPosition,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_recoup_card"))
}

/// `Game.action_change_card_position(self, from_position, to_position)`, decompiled_game.py:1016.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_change_card_position(
    _state: &GameState,
    _command: &IssuedCommand,
    _from_position: &CardPosition,
    _to_position: &CardPosition,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented(
        "action_change_card_position",
    ))
}

/// `Game.action_add_pending_card(self, position, card_type, unit_id)`, decompiled_game.py:1019.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_add_pending_card(
    _state: &GameState,
    _command: &IssuedCommand,
    _position: &CardPosition,
    _card_type: &CardTypeTag,
    _unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_add_pending_card"))
}

/// `Game.action_play_card(self, position)`, decompiled_game.py:1022.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_play_card(
    _state: &GameState,
    _command: &IssuedCommand,
    _position: &CardPosition,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_play_card"))
}

/// `Game.action_card_truck(self, position, hq_id)`, decompiled_game.py:1025.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_card_truck(
    _state: &GameState,
    _command: &IssuedCommand,
    _position: &CardPosition,
    _hq_id: &HqId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_card_truck"))
}

/// `Game.action_power_hq(self, position, hq_id)`, decompiled_game.py:1028.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_power_hq(
    _state: &GameState,
    _command: &IssuedCommand,
    _position: &CardPosition,
    _hq_id: &HqId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_power_hq"))
}

/// `Game.action_card_elite_store(self, position)`, decompiled_game.py:1031.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_card_elite_store(
    _state: &GameState,
    _command: &IssuedCommand,
    _position: &CardPosition,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_card_elite_store"))
}

/// `Game.action_card_espionage(self, position)`, decompiled_game.py:1034.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_card_espionage(
    _state: &GameState,
    _command: &IssuedCommand,
    _position: &CardPosition,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_card_espionage"))
}

/// `Game.action_card_arty_prep(self, position)`, decompiled_game.py:1037.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_card_arty_prep(
    _state: &GameState,
    _command: &IssuedCommand,
    _position: &CardPosition,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_card_arty_prep"))
}

/// `Game.action_card_sabotage(self, position, uv=None, uvt=None)`, decompiled_game.py:1040.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_card_sabotage(
    _state: &GameState,
    _command: &IssuedCommand,
    _position: &CardPosition,
    _uv: &Option<HexId>,
    _uvt: &Option<LegacyUvt>,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_card_sabotage"))
}

/// `Game.action_tactical_naval_landing(self, position, uv)`, decompiled_game.py:1043.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_tactical_naval_landing(
    _state: &GameState,
    _command: &IssuedCommand,
    _position: &CardPosition,
    _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented(
        "action_tactical_naval_landing",
    ))
}

/// `Game.action_tactical_naval_assault(self, position, dfe_id)`, decompiled_game.py:1046.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_tactical_naval_assault(
    _state: &GameState,
    _command: &IssuedCommand,
    _position: &CardPosition,
    _dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented(
        "action_tactical_naval_assault",
    ))
}

/// `Game.action_tactical_naval_in_fow(self, position, uv)`, decompiled_game.py:1049.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_tactical_naval_in_fow(
    _state: &GameState,
    _command: &IssuedCommand,
    _position: &CardPosition,
    _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented(
        "action_tactical_naval_in_fow",
    ))
}

/// `Game.action_tactical_para_drop(self, position, uv)`, decompiled_game.py:1052.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_tactical_para_drop(
    _state: &GameState,
    _command: &IssuedCommand,
    _position: &CardPosition,
    _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_tactical_para_drop"))
}
