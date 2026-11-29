//! Deployment domain: only transitions fully readable in source are ported.
use crate::rules::{HistoryEffect, ProposedAction};
use crate::session::IssuedCommand;
use crate::state::FactionState;
use crate::transition::{Change, StateDelta, StatePatch};
use crate::{GameState, SimulationError};
use uoc_domain::*;

/// `Game.deployment_start(self)`, decompiled_game.py:848.
/// Still unported: `StartDeployment.apply` generates weather, rebuilds HQ/supply/objective
/// data, refreshes fog and sets deployment unit data. Only the scheduler wrapper is known.
pub(crate) fn deployment_start(
    _state: &GameState,
    _command: &IssuedCommand,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("deployment_start"))
}

/// `Game.deployment_end(self)`, decompiled_game.py:851; `EndDeployment.apply`:
/// mark the phasing faction deployed, clear the action list, then move to the next
/// deployment phase when one remains, otherwise back to phase 0.
pub(crate) fn deployment_end(
    state: &GameState,
    _command: &IssuedCommand,
) -> Result<ProposedAction, SimulationError> {
    let before = state.turn().clone();
    if !state.is_in_deployment_phase_at(before.phase_index) {
        return Err(SimulationError::InvalidPhase);
    }
    let faction = before.active_faction;
    let current =
        state
            .factions()
            .get(&faction)
            .cloned()
            .ok_or(SimulationError::InvariantViolation {
                reason: "phasing faction is missing",
            })?;

    let next_phase = before.phase_index + 1;
    let phase_index = if next_phase >= state.turn_sequence().len()
        || !state.is_in_deployment_phase_at(next_phase)
    {
        0
    } else {
        next_phase
    };
    let mut after = before.clone();
    after.phase_index = phase_index;
    after.active_faction =
        *state
            .turn_sequence()
            .get(phase_index)
            .ok_or(SimulationError::InvariantViolation {
                reason: "phase index outside turn sequence",
            })?;
    // `EndDeployment.apply` does not start a turn; the host must call `start_turn`.
    after.phase_kind = if phase_index == 0 {
        PhaseKind::AwaitingTurnStart
    } else {
        PhaseKind::Deployment
    };

    let after_revision = state
        .revision()
        .checked_add(1)
        .ok_or(SimulationError::RevisionOverflow)?;
    Ok(ProposedAction {
        delta: StateDelta {
            before_revision: state.revision(),
            after_revision,
            patches: vec![
                StatePatch::Faction {
                    id: faction,
                    value: Change {
                        before: Some(current),
                        after: Some(FactionState { deployed: true }),
                    },
                },
                StatePatch::Turn(Change { before, after }),
                // `EndDeployment.apply` clears `ar_list`.
                StatePatch::ActionHistory(Change {
                    before: state.action_history().to_vec(),
                    after: Vec::new(),
                }),
            ],
        },
        events: Vec::new(),
        history: HistoryEffect::Clear,
    })
}

/// `Game.deployment_store_deploy_to_unit(self, unit_id, fp_identifier)`, decompiled_game.py:854.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn deployment_store_deploy_to_unit(
    _state: &GameState,
    _command: &IssuedCommand,
    _unit_id: &UnitId,
    _fp_identifier: &ForcePoolIdentifier,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented(
        "deployment_store_deploy_to_unit",
    ))
}

/// `Game.action_elite_store_deploy_to_unit(self, unit_id, fp_identifier)`, decompiled_game.py:858.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_elite_store_deploy_to_unit(
    _state: &GameState,
    _command: &IssuedCommand,
    _unit_id: &UnitId,
    _fp_identifier: &ForcePoolIdentifier,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented(
        "action_elite_store_deploy_to_unit",
    ))
}
