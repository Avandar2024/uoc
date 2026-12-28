//! Shared by EndTurn and EndDeployment. Never update the live outgoing seat.
use super::super::logistics;
use super::hq;
use crate::transition::{Change, StatePatch};
use crate::{GameState, SimulationError};
use uoc_domain::*;

/// Both phase boundaries use the incoming phase, while the live state still
/// belongs to the outgoing seat. Game.set_supply_hubs_data / set_initial_fow
/// (decompiled_game.py:1567-1575). Preserve faction-specific fog masks.
pub(in crate::rules::action_rules) fn prepare_handoff(
    state: &GameState,
    incoming: &crate::TurnState,
    patches: &mut Vec<StatePatch>,
    events: &mut Vec<DomainEvent>,
) -> Result<(), SimulationError> {
    if incoming.phase_kind != PhaseKind::Deployment {
        return Ok(());
    }
    let faction = incoming.active_faction;
    prepare_supply(state, incoming, patches, events)?;
    prepare_units(state, patches);
    clear_intel(state, faction, patches, events);
    Ok(())
}

fn prepare_supply(
    state: &GameState,
    incoming: &crate::TurnState,
    patches: &mut Vec<StatePatch>,
    events: &mut Vec<DomainEvent>,
) -> Result<(), SimulationError> {
    let faction = incoming.active_faction;
    let routed_hqs = state.hub_routes.is_some()
        && state.rng.algorithm_tag == crate::state::COMBAT_STREAM
        && !state.hqs.is_empty();
    let has_hubs = state.supply_hubs().values().any(|h| h.faction == faction);
    if routed_hqs || has_hubs {
        // Ship landings consult the active turn as well as the routing phase.
        let mut staged;
        let snapshot = if state.hub_routes.is_some() {
            staged = state.clone();
            staged.turn = incoming.clone();
            // Outgoing objective rewards may already have changed resources.
            // Use that exact result as the baseline for incoming pool edits.
            if let Some(resources) = patches.iter().rev().find_map(|patch| match patch {
                StatePatch::BattleResources(change) => Some(&change.after),
                _ => None,
            }) {
                staged.battle_resources.clone_from(resources);
            }
            &staged
        } else {
            state
        };
        if routed_hqs {
            hq::prepare(snapshot, patches, events)?;
        } else {
            prepare_hubs(snapshot, faction, patches)?;
        }
    }
    Ok(())
}

fn clear_intel(
    state: &GameState,
    faction: FactionId,
    patches: &mut Vec<StatePatch>,
    events: &mut Vec<DomainEvent>,
) {
    let mut changed = false;
    for (markers, layer) in [
        (true, &state.visibility.intel_markers),
        (false, &state.visibility.intel_positions),
    ] {
        if let Some(old) = layer.get(&faction).filter(|set| !set.is_empty()) {
            let value = Change {
                before: Some(old.clone()),
                after: Some(Default::default()),
            };
            patches.push(if markers {
                StatePatch::IntelMarkers { faction, value }
            } else {
                StatePatch::IntelPositions { faction, value }
            });
            changed = true;
        }
    }
    if changed {
        events.push(DomainEvent::VisibilityChanged { faction });
    }
}

fn prepare_hubs(
    state: &GameState,
    faction: FactionId,
    patches: &mut Vec<StatePatch>,
) -> Result<(), SimulationError> {
    let mut hubs = state
        .supply_hubs()
        .values()
        .filter(|h| h.faction == faction)
        .peekable();
    if hubs.peek().is_some() {
        let sites = state
            .hub_routes
            .as_ref()
            .map(|routes| routes.sites(state))
            .transpose()?;
        use uoc_scenario::supply_sources::SourceKind::{Port, Rail, Truck};
        let no_roots = state.supply_sources_complete()
            && !state
                .supply_sources()
                .values()
                .any(|s| s.faction == faction && matches!(s.source_kind, Truck | Rail | Port));
        for hub in hubs {
            let supplied = if let Some(sites) = &sites {
                Some(sites.connected.contains(&hub.id))
            } else {
                // Without a network, never carry a stale positive flag across
                // the boundary or infer disconnection from missing route data.
                match state.ownership().hex_owner.get(&hub.at) {
                    _ if no_roots => Some(false),
                    Some(owner) if *owner != Some(faction) => Some(false),
                    Some(_) if logistics::hub_has_direct_source(state, hub) => Some(true),
                    _ => None,
                }
            };
            if supplied != hub.in_supply {
                let mut after = hub.clone();
                after.in_supply = supplied;
                patches.push(StatePatch::SupplyHub {
                    id: hub.id,
                    value: Change {
                        before: Some(hub.clone()),
                        after: Some(after),
                    },
                });
            }
        }
    }
    Ok(())
}

/// Stage the verified unit portion of StartDeployment on handoff. The
/// simulation retains eliminated records, unlike the source living roster.
fn prepare_units(state: &GameState, patches: &mut Vec<StatePatch>) {
    for unit in state.units().values() {
        if (unit.active_steps == 0 && unit.suppressed_steps == 0)
            || (unit.action_points == 0 && unit.move_points == 0 && unit.hidden_defense)
        {
            continue;
        }
        let mut after = unit.clone();
        after.enter_deployment();
        patches.push(StatePatch::Unit {
            id: unit.id,
            value: Change {
                before: Some(unit.clone()),
                after: Some(after),
            },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supply_inputs_preserve_deployment_reset_and_explicit_loss_order() {
        let id = UnitId(1);
        for deploying in [false, true] {
            let mut scenario = uoc_scenario::fixtures::synthetic_duel();
            scenario.deployment_enabled.insert(FactionId(1), deploying);
            let input = crate::InitialSupplyCondition {
                level: 2,
                xp: 110,
                ap: 3,
                mp: 5,
            };
            let queue = crate::RecoveryQueue {
                inactive: vec![crate::RecoveryLoss::Step],
                tow_blocked: Default::default(),
            };
            let session = crate::SimulationSession::from_scenario(&scenario)
                .unwrap()
                .with_unit_losses(id, 0, vec![], queue.clone())
                .unwrap()
                .with_supply_conditions(Default::default(), [(id, input)].into())
                .unwrap();
            let state = session.state_for_tests();
            let unit = &state.units()[&id];
            assert_eq!(
                (unit.action_points, unit.move_points),
                if deploying { (0, 0) } else { (3, 5) }
            );
            assert_eq!((unit.supply_level, unit.experience), (2, 110));
            assert!(unit.hidden_defense && unit.ap_start_turn);
            assert_eq!(unit.recovery_queue.as_ref(), Some(&queue));
            assert_eq!((state.revision(), state.turn().action_ordinal), (0, 1));
            assert_eq!(state.action_history().len(), 1);
        }
    }

    #[test]
    fn empty_incoming_intel_does_not_emit_visibility_changes() {
        let mut state =
            crate::bootstrap::state_from_scenario(&uoc_scenario::fixtures::synthetic_duel())
                .unwrap();
        let incoming = FactionId(2);
        state
            .visibility
            .intel_positions
            .insert(incoming, Default::default());
        state.visibility.intel_markers.remove(&incoming);
        state
            .visibility
            .intel_markers
            .insert(FactionId(1), [HexId(2)].into());
        let mut patches = Vec::new();
        let mut events = Vec::new();
        clear_intel(&state, incoming, &mut patches, &mut events);
        assert!(patches.is_empty());
        assert!(events.is_empty());
    }

    #[test]
    fn awaiting_turn_start_skips_all_deployment_effects() {
        let mut state =
            crate::bootstrap::state_from_scenario(&uoc_scenario::fixtures::synthetic_duel())
                .unwrap();
        let mut incoming = state.turn().clone();
        incoming.phase_kind = PhaseKind::AwaitingTurnStart;
        state
            .visibility
            .intel_positions
            .insert(incoming.active_faction, [HexId(2)].into());
        let mut patches = Vec::new();
        let mut events = Vec::new();
        prepare_handoff(&state, &incoming, &mut patches, &mut events).unwrap();
        assert!(patches.is_empty());
        assert!(events.is_empty());
    }
}
