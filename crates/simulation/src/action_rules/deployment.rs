//! Deployment commands and phase transitions.
mod handoff;
mod store;
pub(super) use handoff::prepare_handoff;
pub(super) use store::{Purchase, decode, take_stock};
pub(crate) mod hq;
use crate::rules::{HistoryEffect, ProposedAction};
use crate::session::IssuedCommand;
use crate::state::FactionState;
use crate::transition::{Change, StateDelta, StatePatch};
use crate::{GameState, SimulationError};
use uoc_domain::*;

/// `Game.deployment_start(self)`, decompiled_game.py:848.
/// Still unported: `StartDeployment.apply` generates weather, rebuilds HQ/supply/objective
/// data and refreshes fog. The scheduler stages the verified handoff effects below.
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

    let after = next_deployment_phase(state)?;
    let after_revision = state
        .revision()
        .checked_add(1)
        .ok_or(SimulationError::RevisionOverflow)?;
    let mut events = Vec::new();
    let mut patches = vec![StatePatch::Faction {
        id: faction,
        value: Change {
            before: Some(current),
            after: Some(FactionState { deployed: true }),
        },
    }];
    prepare_handoff(state, &after, &mut patches, &mut events)?;
    patches.push(StatePatch::Turn(Change { before, after }));
    Ok(ProposedAction {
        delta: StateDelta {
            before_revision: state.revision(),
            after_revision,
            patches,
        },
        events,
        history: HistoryEffect::Clear,
    })
}

fn next_deployment_phase(state: &GameState) -> Result<crate::TurnState, SimulationError> {
    let before = state.turn();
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

    Ok(after)
}

/// `Game.deployment_store_deploy_to_unit(self, unit_id, fp_identifier)`, decompiled_game.py:854.
pub(crate) fn deployment_store_deploy_to_unit(
    state: &GameState,
    _command: &IssuedCommand,
    unit_id: &UnitId,
    fp_identifier: &ForcePoolIdentifier,
) -> Result<ProposedAction, SimulationError> {
    store::purchase(state, *unit_id, fp_identifier, store::Store::Standard)
}

/// `Game.action_elite_store_deploy_to_unit(self, unit_id, fp_identifier)`, decompiled_game.py:858.
pub(crate) fn action_elite_store_deploy_to_unit(
    state: &GameState,
    _command: &IssuedCommand,
    unit_id: &UnitId,
    fp_identifier: &ForcePoolIdentifier,
) -> Result<ProposedAction, SimulationError> {
    store::purchase(state, *unit_id, fp_identifier, store::Store::Elite)
}
