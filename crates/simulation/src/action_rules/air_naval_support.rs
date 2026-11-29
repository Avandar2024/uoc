//! AirAndNavalSupport domain: source-informed API signatures; no game rule implementations.
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use crate::{GameState, SimulationError};
use uoc_domain::*;

/// `Game.action_air_attack(self, dfe_id)`, decompiled_game.py:983.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_air_attack(
    _state: &GameState,
    _command: &IssuedCommand,
    _dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_air_attack"))
}

/// `Game.action_saturation_strike(self, dfe_id)`, decompiled_game.py:986.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_saturation_strike(
    _state: &GameState,
    _command: &IssuedCommand,
    _dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_saturation_strike"))
}

/// `Game.action_flying_artillery(self, dfe_id)`, decompiled_game.py:989.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_flying_artillery(
    _state: &GameState,
    _command: &IssuedCommand,
    _dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_flying_artillery"))
}

/// `Game.action_precision_bombing(self, uv=None, uvt=None)`, decompiled_game.py:992.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_precision_bombing(
    _state: &GameState,
    _command: &IssuedCommand,
    _uv: &Option<HexId>,
    _uvt: &Option<LegacyUvt>,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_precision_bombing"))
}

/// `Game.action_naval_bombardment(self, dfe_id)`, decompiled_game.py:995.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_naval_bombardment(
    _state: &GameState,
    _command: &IssuedCommand,
    _dfe_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_naval_bombardment"))
}

/// `Game.action_long_range_recon(self, uv)`, decompiled_game.py:1001.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_long_range_recon(
    _state: &GameState,
    _command: &IssuedCommand,
    _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_long_range_recon"))
}
