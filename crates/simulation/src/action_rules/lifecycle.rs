//! Lifecycle transitions. StartTurn uses the opt-in original battle model.
use crate::rules::{HistoryEffect, ProposedAction};
use crate::session::IssuedCommand;
use crate::transition::{Change, StateDelta, StatePatch};
use crate::{GameState, SimulationError};
use std::collections::BTreeSet;
use uoc_domain::*;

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
    use crate::supply_search::{BattleEdgePolicy, StateInfrastructure};
    if *complete {
        return Err(SimulationError::PermissionDenied);
    }
    let missing = || SimulationError::MissingActionInputs(ActionKind::StartTurn);
    if state.rng.algorithm_tag != crate::state::COMBAT_STREAM {
        return Err(missing());
    }
    let inputs = super::orders::inputs(state, command)?;
    let map = inputs.combat.as_ref().ok_or_else(missing)?;
    let faction = state.turn().active_faction;
    let mut resources = state.battle_resources.clone();
    let mut patches = Vec::new();
    let mut events = vec![DomainEvent::TurnBoundary, DomainEvent::SupplyInvalidated];
    let mut staged = state.clone();

    for edge in std::mem::take(&mut resources.orders.repairing) {
        if staged.infrastructure.destroyed_bridges.remove(&edge) {
            patches.push(StatePatch::DestroyedBridge {
                edge,
                value: Change { before: true, after: false },
            });
        }
    }
    for (&edge, building) in &mut staged.infrastructure.pontoon_bridges {
        if *building {
            *building = false;
            patches.push(StatePatch::PontoonBridge {
                edge,
                value: Change { before: Some(true), after: Some(false) },
            });
        }
    }

    // Remove overrun stragglers before computing the field. A stale three-step
    // group must not continue to obstruct the new owner's supply route.
    for (&hex, group) in &state.stragglers {
        if group.faction == faction && state.ownership.hex_owner.get(&hex) != Some(&Some(faction)) {
            staged.stragglers.remove(&hex);
            patches.push(StatePatch::Stragglers {
                hex,
                value: Change { before: Some(group.clone()), after: None },
            });
        }
    }
    let supply = if let Some(routes) = &staged.hub_routes {
        let infrastructure = StateInfrastructure(&staged);
        let policy = BattleEdgePolicy {
            state: &staged,
            terrain: &routes.terrain,
            vectors: &routes.vectors,
            table: &routes.table,
            config: &routes.config,
            infrastructure: &infrastructure,
        };
        let (field, hubs) = prepare_start_turn_supply(&policy, &routes.topology, 1_000_000)?;
        patches.extend(hubs);
        Some(field.cells)
    } else {
        // Explicit lightweight fixtures retain the supplied counters.
        None
    };

    for u in state.units.values().filter(|u| u.faction == faction) {
        resources.orders.defenses.remove(&u.id);
        resources.orders.entrenched.remove(&u.id);
        let dump = resources.orders.dumps.remove(&u.id);
        let Some(at) = u.at else { continue };
        let mut next = u.clone();
        if let Some(field) = &supply {
            next.supply_level = if dump || field.contains_key(&at) {
                3
            } else {
                (u.supply_level - 1).max(0)
            };
        }
        next.supplied_by = 0;
        next.has_defense_flag = false;
        next.hidden_defense = true;
        next.retreated = 0;
        next.motor_pool = None;
        // Recover one eligible loss at full supply, respecting tow restrictions.
        if next.supply_level == 3 && (u.suppressed_steps > 0 || u.specialists.iter().any(|x| !x.active)) {
            let queue = next.recovery_queue.as_mut().ok_or_else(missing)?;
            if !queue.matches(u.suppressed_steps as usize, &u.specialists) {
                return Err(SimulationError::InvalidPatch("turn recovery queue"));
            }
            let slot = queue.inactive.iter().position(|loss| match loss {
                crate::RecoveryLoss::Step => true,
                crate::RecoveryLoss::Specialist(i) => {
                    !queue.tow_blocked.contains(i) && !u.specialists[*i].captured
                }
            });
            if let Some(slot) = slot {
                match queue.inactive.remove(slot) {
                    crate::RecoveryLoss::Step => {
                        next.suppressed_steps -= 1;
                        next.active_steps = next.active_steps.checked_add(1)
                            .ok_or(SimulationError::InvalidPatch("turn strength overflow"))?;
                    }
                    crate::RecoveryLoss::Specialist(i) => next.specialists[i].active = true,
                }
            }
        }
        if next.active_steps > 0 && next.supply_level == 3
            && inputs.specialist_limits.get(&u.id).is_some_and(|limit| next.specialists.len() < usize::from(*limit))
            && let Some(reserve) = resources.specialist_reserves.get_mut(&faction)
            && !reserve.is_empty()
        {
            next.specialists.push(crate::SpecialistState {
                type_tag: reserve.remove(0), active: true, captured: false,
            });
        }
        next.ap_start_turn = next.active_steps > 0;
        next.action_points = if next.ap_start_turn { 3 } else { 0 };
        next.move_points = if next.ap_start_turn {
            let base = i32::from(*inputs.movement.get(&u.id).ok_or_else(missing)?);
            if next.supply_level == 0 { base / 2 } else { base }
        } else { 0 };
        if let Some(row) = staged.units.get_mut(&u.id) {
            row.clone_from(&next);
        }
        if next != *u {
            patches.push(StatePatch::Unit {
                id: u.id,
                value: Change { before: Some(u.clone()), after: Some(next) },
            });
        }
    }
    for h in state.hqs.values().filter(|h| h.faction == faction) {
        let Some(at) = h.at else { continue };
        let mut next = h.clone();
        let mut orders_changed = false;
        if let Some(field) = &supply {
            let supplied = field.contains_key(&at);
            orders_changed = super::headquarters::refresh_orders(
                &mut resources, &mut next, state.turn.turn, supplied, &mut staged.rng, state.map(),
            )?;
            if supplied {
                next.supply = 3;
            } else if let Some(reorganized) = super::headquarters::outage(h, &mut resources, state.turn.turn)? {
                // Sight below must see the removal before committing the delta.
                staged.hqs.insert(h.id, reorganized.clone());
                patches.push(StatePatch::Hq {
                    id: h.id,
                    value: Change { before: Some(h.clone()), after: Some(reorganized) },
                });
                events.push(DomainEvent::HqChanged { hq: h.id });
                continue;
            } else {
                next.supply = h.supply.saturating_sub(1);
            }
        }
        let bonus = resources.command_bonus.get(&faction).copied().unwrap_or(0);
        let capacity = h.max_cp.checked_add(bonus).ok_or(SimulationError::InvalidPatch("HQ capacity overflow"))?;
        next.command_points = if next.supply == 0 { capacity / 2 } else { capacity };
        next.max_cp = capacity;
        next.motor_pool_flag = false;
        let counters_changed = next != *h;
        if counters_changed {
            patches.push(StatePatch::Hq {
                id: h.id,
                value: Change { before: Some(h.clone()), after: Some(next) },
            });
        }
        if orders_changed || counters_changed {
            events.push(DomainEvent::HqChanged { hq: h.id });
        }
    }
    if state.hqs.values().any(|h| h.faction == faction && h.at.is_some()) {
        resources.command_bonus.remove(&faction);
    }
    if let Some(queue) = resources.truck_queues.get_mut(&faction) {
        queue.advance()?;
        events.push(DomainEvent::TrucksChanged { faction });
    }
    // A pre-existing deck is phase-zero only.
    if state.turn().phase_index == 0 {
        if let Some(cards) = resources.cards.as_mut() {
            for card in cards.deck.values_mut().filter(|card| card.persistent) {
                card.used = false;
            }
            events.push(DomainEvent::CardDeckChanged);
        }
    }
    resources.arty_prep = false;
    let stock = match (state.turn().phase_index, resources.cards.as_mut()) {
        (0, Some(cards)) => Some(&mut cards.player_assets),
        _ => resources.theater_assets.get_mut(&faction),
    };
    if let Some(stock) = stock {
        for asset in stock {
            asset.to_use = asset.uses_total.map_or(asset.uses_turn, |n| n.min(asset.uses_turn));
            asset.to_use_not_used = None;
        }
    }
    for obj in state.objectives.values() {
        let Some(at) = obj.at else { continue };
        let owner = *state.ownership.hex_owner.get(&at).ok_or_else(missing)?;
        if owner != obj.controlling_faction {
            let mut next = obj.clone();
            next.controlling_faction = owner;
            patches.push(StatePatch::Objective {
                id: obj.id,
                value: Change { before: Some(obj.clone()), after: Some(next) },
            });
        }
    }
    for (&side, hidden) in &state.visibility.hidden_hexes {
        let seen = super::combat::refresh::sight(&staged, map, side)?;
        let mask: BTreeSet<_> = state.map().cells().keys().copied()
            .filter(|h| !seen.contains(h)).collect();
        if &mask != hidden {
            patches.push(StatePatch::HiddenHexes {
                faction: side,
                value: Change { before: Some(hidden.clone()), after: Some(mask) },
            });
        }
    }
    if let Some(old) = state.visibility.intel_positions.get(&faction) {
        patches.push(StatePatch::IntelPositions {
            faction, value: Change { before: Some(old.clone()), after: Some(BTreeSet::new()) },
        });
    }
    if let Some(old) = state.visibility.intel_markers.get(&faction) {
        patches.push(StatePatch::IntelMarkers {
            faction, value: Change { before: Some(old.clone()), after: Some(BTreeSet::new()) },
        });
    }
    if staged.rng != state.rng {
        patches.push(StatePatch::Rng(Change {
            before: state.rng.clone(),
            after: staged.rng,
        }));
    }
    events.push(DomainEvent::VisibilityInvalidated);
    if resources != state.battle_resources {
        patches.push(StatePatch::BattleResources(Change {
            before: state.battle_resources.clone(), after: resources,
        }));
    }
    let mut after = state.turn().clone();
    after.phase_kind = PhaseKind::Playing;
    patches.push(StatePatch::Turn(Change { before: state.turn().clone(), after }));
    super::propose_patches(state, patches, events)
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
        if state.turn.turn != state.num_turns() || state.turn.phase_index + 1 != state.turn_sequence.len() {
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
