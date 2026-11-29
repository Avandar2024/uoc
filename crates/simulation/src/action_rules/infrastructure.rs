//! Infrastructure domain: source-informed API signatures; no game rule implementations.
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use crate::{GameState, SimulationError};
use uoc_domain::*;

/// `Game.action_bridge_repair(self, hq_id, uvt)`, decompiled_game.py:920.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_bridge_repair(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _uvt: &LegacyUvt,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_bridge_repair"))
}

/// `Game.action_bridge_destroy(self, hq_id, uvt)`, decompiled_game.py:923.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_bridge_destroy(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _uvt: &LegacyUvt,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_bridge_destroy"))
}

/// `Game.action_bridge_create(self, hq_id, uvt)`, decompiled_game.py:926.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_bridge_create(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _uvt: &LegacyUvt,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_bridge_create"))
}

/// `Game.action_river_crossing(self, hq_id, unit_id, uv)`, decompiled_game.py:929.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_river_crossing(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _unit_id: &UnitId,
    _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_river_crossing"))
}
