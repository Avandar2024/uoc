//! Lifecycle transitions. StartTurn uses the opt-in original battle model.
use crate::rules::{HistoryEffect, ProposedAction};
use crate::session::IssuedCommand;
use crate::transition::{Change, StateDelta, StatePatch};
use crate::{GameState, SimulationError};
use std::collections::BTreeSet;
use uoc_domain::*;

mod start_turn;

/// Prepare the `set_supply_hubs_data` portion of StartTurn from a *complete*,
/// trusted connected-hub result for the active faction. This does not compute
/// connectivity or commit a partial StartTurn. Source: decompiled_game.py:1567-1571.
fn prepare_hub_supply_updates(
    state: &GameState,
    connected: &BTreeSet<HexId>,
) -> Result<Vec<StatePatch>, SimulationError> {
    if !state.supply_hubs_complete {
        return Err(SimulationError::NotImplemented("complete supply hub input"));
    }
    let mut patches = Vec::new();
    for hub in state.supply_hubs().values() {
        if hub.faction != state.turn().active_faction {
            continue;
        }
        let mut after = hub.clone();
        after.in_supply = Some(connected.contains(&hub.at));
        if after != *hub {
            patches.push(StatePatch::SupplyHub {
                id: hub.id,
                value: Change {
                    before: Some(hub.clone()),
                    after: Some(after),
                },
            });
        }
    }
    Ok(patches)
}

/// Prepare the supply field and hub updates for the incoming phase.
pub(crate) fn prepare_start_turn_supply(
    policy: &crate::supply_search::BattleEdgePolicy<'_>,
    topology: &uoc_spatial::topology::CsrTopology,
    max_candidates: usize,
) -> Result<(crate::supply_search::BattleSupplyField, Vec<StatePatch>), SimulationError> {
    use crate::supply_search::HubConnection;

    let state = policy.state;
    let turn = state.turn();
    if state.turn_sequence().get(turn.phase_index) != Some(&turn.active_faction) {
        return Err(SimulationError::InvariantViolation {
            reason: "active faction does not match the supply phase",
        });
    }
    let phase_value = *state
        .battle_resources()
        .phase_supply_values
        .get(&turn.active_faction)
        .ok_or(SimulationError::NotImplemented(
            "effective phase supply value",
        ))?;
    let supply =
        policy.compute_supply_field(turn.phase_index, topology, phase_value, max_candidates)?;
    let connected = supply
        .network
        .hubs
        .values()
        .filter_map(|hub| match *hub {
            HubConnection::Direct { at, .. } | HubConnection::Road { at, .. } => Some(at),
            HubConnection::Disconnected => None,
        })
        .collect();
    let patches = prepare_hub_supply_updates(state, &connected)?;
    Ok((supply, patches))
}

/// Opt-in original battle rules. Fixed scenario weather persists across turns.
/// Complete construction before routing, with no intermediate live publication.
pub(crate) fn action_start_turn(
    state: &GameState,
    command: &IssuedCommand,
    complete: &bool,
) -> Result<ProposedAction, SimulationError> {
    if *complete {
        return Err(SimulationError::PermissionDenied);
    }
    let missing = || SimulationError::MissingActionInputs(ActionKind::StartTurn);
    if state.rng.algorithm_tag != crate::state::COMBAT_STREAM {
        return Err(missing());
    }
    let inputs = super::orders::inputs(state, command)?;
    let map = inputs.combat.as_ref().ok_or_else(missing)?;
    let mut turn = start_turn::TurnStart::new(state);
    turn.finish_construction();
    turn.remove_overrun_stragglers();
    let supply = turn.route_supply()?;
    turn.refresh_units(inputs, supply.as_ref())?;
    turn.refresh_headquarters(supply.as_ref())?;
    turn.replenish_resources()?;
    turn.refresh_objectives()?;
    turn.refresh_visibility(map)?;
    turn.propose()
}

/// `Game.action_end_turn(self)`, decompiled_game.py:873; `EndTurn.apply`
/// (`actions/turn.py`): clear the action list, advance phase, wrap into the next turn,
/// mark the next turn as not started, or end the game on the last phase of the last turn.
/// The pending-HQ-upgrade guard is vacuous until HQ upgrades are modelled.
pub(crate) fn action_end_turn(
    state: &GameState,
    _command: &IssuedCommand,
) -> Result<ProposedAction, SimulationError> {
    let after = next_phase(state)?;
    let last_phase_of_last_turn = after.phase_kind == PhaseKind::Completed;
    let before = state.turn().clone();
    let after_revision = state
        .revision()
        .checked_add(1)
        .ok_or(SimulationError::RevisionOverflow)?;
    let mut patches = Vec::new();
    let mut events = vec![DomainEvent::TurnBoundary];
    super::objectives::settle(state, last_phase_of_last_turn, &mut patches, &mut events)?;
    super::deployment::prepare_handoff(state, &after, &mut patches, &mut events)?;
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

/// Select the incoming seat before checking its deployment policy.
fn next_phase(state: &GameState) -> Result<crate::TurnState, SimulationError> {
    let before = state.turn();
    let last_phase =
        state
            .turn_sequence()
            .len()
            .checked_sub(1)
            .ok_or(SimulationError::InvariantViolation {
                reason: "turn sequence is empty",
            })?;
    let last_phase_of_last_turn =
        before.turn == state.num_turns() && before.phase_index == last_phase;

    let mut after = before.clone();
    if last_phase_of_last_turn {
        // Timed goals settle against the outgoing phase before the switch.
        after.phase_kind = PhaseKind::Completed;
    } else {
        let mut phase_index = before.phase_index + 1;
        let mut turn = before.turn;
        if phase_index >= state.turn_sequence().len() {
            phase_index = 0;
            turn = turn
                .checked_add(1)
                .ok_or(SimulationError::InvariantViolation {
                    reason: "turn counter overflow",
                })?;
        }
        after.phase_index = phase_index;
        after.turn = turn;
        after.active_faction =
            *state
                .turn_sequence()
                .get(phase_index)
                .ok_or(SimulationError::InvariantViolation {
                    reason: "phase index outside turn sequence",
                })?;
        // Game.is_in_deployment_phase (game.py:457-463) is evaluated after
        // advancing the phase (game_world/ctrl.py:209-226). The second seat
        // can have deployment enabled even when the first seat did not.
        after.phase_kind = if state.is_in_deployment_phase_at(phase_index) {
            PhaseKind::Deployment
        } else {
            PhaseKind::AwaitingTurnStart
        };
    }

    Ok(after)
}

/// `Game.action_end_game(self)`, decompiled_game.py:876.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_end_game(
    state: &GameState,
    _command: &IssuedCommand,
) -> Result<ProposedAction, SimulationError> {
    if state.turn().phase_kind == PhaseKind::Completed {
        return Err(SimulationError::InvalidPhase);
    }
    if !state.battle_resources.goals.is_empty() {
        if state.turn.turn != state.num_turns()
            || state.turn.phase_index + 1 != state.turn_sequence.len()
        {
            return Err(SimulationError::InvalidPhase);
        }
        return action_end_turn(state, _command);
    }
    let owner = *state
        .turn_sequence()
        .first()
        .ok_or(SimulationError::InvariantViolation {
            reason: "empty turn sequence",
        })?;
    let objectives: Vec<_> = state
        .objectives()
        .values()
        .filter(|o| o.primary && o.player_faction == Some(owner))
        .collect();
    if objectives.iter().any(|o| {
        !state
            .battle_resources()
            .orders
            .inputs
            .as_ref()
            .is_some_and(|i| i.final_captures.contains_key(&o.id))
    }) {
        return Err(SimulationError::MissingActionInputs(ActionKind::EndGame));
    }
    let outcome = if objectives.is_empty()
        || objectives.iter().all(|o| {
            state
                .battle_resources()
                .orders
                .inputs
                .as_ref()
                .and_then(|i| i.final_captures.get(&o.id))
                == Some(&true)
        }) {
        crate::state::BattleOutcome::Victory
    } else {
        crate::state::BattleOutcome::Defeat
    };
    let mut turn = state.turn().clone();
    turn.phase_kind = PhaseKind::Completed;
    super::propose_patches(
        state,
        vec![
            StatePatch::Turn(Change {
                before: state.turn().clone(),
                after: turn,
            }),
            StatePatch::BattleResources(Change {
                before: state.battle_resources().clone(),
                after: {
                    let mut b = state.battle_resources().clone();
                    b.outcome = Some(outcome);
                    b
                },
            }),
        ],
        vec![DomainEvent::TurnBoundary],
    )
}

/// `Game.action_surrender_game(self)`, decompiled_game.py:879.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_surrender_game(
    state: &GameState,
    _command: &IssuedCommand,
) -> Result<ProposedAction, SimulationError> {
    if state.turn().phase_kind == PhaseKind::Completed {
        return Err(SimulationError::InvalidPhase);
    }
    let mut turn = state.turn().clone();
    turn.phase_kind = PhaseKind::Completed;
    let mut resources = state.battle_resources().clone();
    resources.outcome = Some(crate::state::BattleOutcome::Surrender);
    resources.surrendered_by = Some(state.turn.active_faction);
    super::propose_patches(
        state,
        vec![
            StatePatch::Turn(Change {
                before: state.turn().clone(),
                after: turn,
            }),
            StatePatch::BattleResources(Change {
                before: state.battle_resources().clone(),
                after: resources,
            }),
        ],
        vec![DomainEvent::TurnBoundary],
    )
}

/// `Game.action_debug_end_game(self, objectives)`, decompiled_game.py:881.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_debug_end_game(
    _state: &GameState,
    _command: &IssuedCommand,
    _objectives: &DebugObjectivesUnresolved,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_debug_end_game"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use uoc_spatial::HexMap;

    fn state() -> GameState {
        let mut state = GameState::empty_for_tests(
            Arc::new(HexMap::empty_for_tests()),
            crate::TurnState {
                turn: 2,
                phase_index: 0,
                active_faction: FactionId(1),
                phase_kind: PhaseKind::AwaitingTurnStart,
                action_ordinal: 4,
            },
        );
        state.supply_hubs_complete = true;
        for (id, faction, at, status) in [
            (1, 1, 10, None),
            (2, 1, 20, Some(true)),
            (3, 2, 30, Some(true)),
        ] {
            state.supply_hubs.insert(
                SupplyHubId(id),
                crate::SupplyHubState {
                    id: SupplyHubId(id),
                    faction: FactionId(faction),
                    at: HexId(at),
                    trucks: 1,
                    value: 100,
                    in_supply: status,
                },
            );
        }
        state
    }

    #[test]
    fn prepared_hub_status_patches_are_faction_scoped_and_reversible() {
        let mut state = state();
        let original = state.clone();
        let patches = prepare_hub_supply_updates(&state, &BTreeSet::from([HexId(10)])).unwrap();
        assert_eq!(patches.len(), 2);
        let delta = StateDelta {
            before_revision: 0,
            after_revision: 1,
            patches,
        };
        crate::transition::apply_delta(&mut state, &delta).unwrap();
        assert_eq!(state.supply_hubs[&SupplyHubId(1)].in_supply, Some(true));
        assert_eq!(state.supply_hubs[&SupplyHubId(2)].in_supply, Some(false));
        assert_eq!(state.supply_hubs[&SupplyHubId(3)].in_supply, Some(true));
        crate::transition::undo_delta(&mut state, &delta).unwrap();
        assert_eq!(state, original);
    }

    #[test]
    fn missing_hub_inventory_never_produces_updates() {
        let mut state = state();
        state.supply_hubs_complete = false;
        let original = state.clone();
        assert_eq!(
            prepare_hub_supply_updates(&state, &BTreeSet::new()),
            Err(SimulationError::NotImplemented("complete supply hub input"))
        );
        assert_eq!(state, original);
    }
}
