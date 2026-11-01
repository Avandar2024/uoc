//! Deployment domain: source-informed API signatures; no game rule implementations.
use crate::{GameState, SimulationError};
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use uoc_domain::*;

/// `Game.deployment_start(self)`, decompiled_game.py:848.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn deployment_start(
    _state: &GameState,
    _command: &IssuedCommand,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("deployment_start"))
}

/// `Game.deployment_end(self)`, decompiled_game.py:851.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn deployment_end(
    _state: &GameState,
    _command: &IssuedCommand,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("deployment_end"))
}

/// `Game.deployment_store_deploy_to_unit(self, unit_id, fp_identifier)`, decompiled_game.py:854.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn deployment_store_deploy_to_unit(
    _state: &GameState,
    _command: &IssuedCommand, _unit_id: &UnitId, _fp_identifier: &ForcePoolIdentifier,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("deployment_store_deploy_to_unit"))
}

/// `Game.action_elite_store_deploy_to_unit(self, unit_id, fp_identifier)`, decompiled_game.py:858.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_elite_store_deploy_to_unit(
    _state: &GameState,
    _command: &IssuedCommand, _unit_id: &UnitId, _fp_identifier: &ForcePoolIdentifier,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_elite_store_deploy_to_unit"))
}

