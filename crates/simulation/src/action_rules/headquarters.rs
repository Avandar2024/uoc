//! Headquarters domain: typed action handlers.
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
pub(crate) fn action_hq_upgrade(
    state: &GameState,
    command: &IssuedCommand,
    hq_id: &HqId,
    desc: &UpgradeDescription,
) -> Result<ProposedAction, SimulationError> {
    super::orders::upgrade(state, command, *hq_id, desc)
}

/// `Game.action_entrenchment(self, hq_id, unit_id)`, decompiled_game.py:935.
pub(crate) fn action_entrenchment(
    state: &GameState,
    command: &IssuedCommand,
    hq_id: &HqId,
    unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    super::orders::unit_order(state, command, *hq_id, *unit_id)
}

/// `Game.action_no_retreat(self, hq_id, unit_id)`, decompiled_game.py:956.
pub(crate) fn action_no_retreat(
    state: &GameState,
    command: &IssuedCommand,
    hq_id: &HqId,
    unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    super::orders::unit_order(state, command, *hq_id, *unit_id)
}

/// `Game.action_rearguard(self, hq_id, unit_id)`, decompiled_game.py:959.
pub(crate) fn action_rearguard(
    state: &GameState,
    command: &IssuedCommand,
    hq_id: &HqId,
    unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    super::orders::unit_order(state, command, *hq_id, *unit_id)
}

/// `Game.action_elastic_defense(self, hq_id, unit_id)`, decompiled_game.py:962.
pub(crate) fn action_elastic_defense(
    state: &GameState,
    command: &IssuedCommand,
    hq_id: &HqId,
    unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    super::orders::unit_order(state, command, *hq_id, *unit_id)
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
