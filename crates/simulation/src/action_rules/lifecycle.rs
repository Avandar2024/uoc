//! Lifecycle domain: only transitions fully readable in source are ported.
use crate::rules::{HistoryEffect, ProposedAction};
use crate::session::IssuedCommand;
use crate::transition::{Change, StateDelta, StatePatch};
use crate::{GameState, SimulationError};
use std::collections::BTreeSet;
use uoc_domain::*;

/// Prepare the `set_supply_hubs_data` portion of StartTurn from a *complete*,
/// trusted connected-hub result for the active faction. This does not compute
/// connectivity or commit a partial StartTurn. Source: decompiled_game.py:1567-1571.
#[allow(dead_code)] // Awaiting the authoritative supply router and StartTurn transaction.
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

/// Prepare supply-derived patches for the eventual complete StartTurn proposal.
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

/// `Game.action_start_turn(self, complete=False)`, decompiled_game.py:861.
/// Still unported: `StartTurn.apply` recomputes weather, supply, HQ, objectives,
/// stragglers and fog. Porting only the scheduler fields would produce a state that
/// looks started but silently lacks those verified effects.
pub(crate) fn action_start_turn(
    _state: &GameState,
    _command: &IssuedCommand,
    _complete: &bool,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_start_turn"))
}

/// `Game.action_end_turn(self)`, decompiled_game.py:873; `EndTurn.apply`
/// (`actions/turn.py`): clear the action list, advance phase, wrap into the next turn,
/// mark the next turn as not started, or end the game on the last phase of the last turn.
/// The pending-HQ-upgrade guard is vacuous until HQ upgrades are modelled.
pub(crate) fn action_end_turn(
    state: &GameState,
    _command: &IssuedCommand,
) -> Result<ProposedAction, SimulationError> {
    let before = state.turn().clone();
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
        // `end_this_game(False)` scoring/outcome is not ported; only completion is known.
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
        // `_turn_started = False`: the next player must call `start_turn`.
        after.phase_kind = PhaseKind::AwaitingTurnStart;
    }

    let after_revision = state
        .revision()
        .checked_add(1)
        .ok_or(SimulationError::RevisionOverflow)?;
    Ok(ProposedAction {
        delta: StateDelta {
            before_revision: state.revision(),
            after_revision,
            patches: vec![
                StatePatch::Turn(Change { before, after }),
                // `EndTurn.apply` clears `ar_list`; `finalize_history_and_ordinal`
                // still advances `ar_ord` for this committed record.
                StatePatch::ActionHistory(Change {
                    before: state.action_history().to_vec(),
                    after: Vec::new(),
                }),
            ],
        },
        events: vec![DomainEvent::TurnBoundary],
        history: HistoryEffect::Clear,
    })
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
