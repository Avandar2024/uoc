//! Logistics domain: source-informed, transactional action handlers.
use crate::rules::{HistoryEffect, ProposedAction};
use crate::session::IssuedCommand;
use crate::transition::{Change, StateDelta, StatePatch};
use crate::{GameState, RuleRejection, SimulationError};
use std::collections::BTreeSet;
use uoc_domain::*;

// decompiled_constants.py:22 (max_supply_hubs).
const MAX_HUB_TRUCKS: i32 = 5;

// is_uv_positionable = playable && !sea (decompiled_gamelike.py:900–901).
// Returns true only if positionability AND absence of stragglers are known.
fn check_truck_site(state: &GameState, hex: HexId) -> Result<bool, RuleRejection> {
    let terrain = state.map().land_sea(hex);
    let playable = state.playable_hexes.contains(&hex);
    if terrain == Some(uoc_spatial::LandSea::Sea)
        || (state.map().has_hex(hex) && !state.playable_hexes.is_empty() && !playable)
    {
        return Err(RuleRejection::TruckPositionNotPositionable);
    }
    if !playable || terrain != Some(uoc_spatial::LandSea::Land) {
        return Ok(false);
    }
    // gamelike.py:373–374: membership, independent of faction or step count.
    if state.stragglers().contains_key(&hex) {
        return Err(RuleRejection::TruckPositionHasStragglers);
    }
    Ok(state.stragglers_complete)
}

/// `Game.action_deploy_truck(self, uv)`, decompiled_game.py:896.
/// Check current availability first (decompiled_supply_hubs.py:11–15;
/// decompiled_gamelike.py:592–599). Later eligibility and effects are unported.
pub(crate) fn action_deploy_truck(
    state: &GameState,
    _command: &IssuedCommand,
    uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    let queue = state
        .battle_resources()
        .truck_queues
        .get(&state.turn().active_faction)
        .ok_or(SimulationError::NotImplemented("action_deploy_truck"))?;
    if queue.available(0) == 0 {
        return Err(RuleRejection::InsufficientResources.into());
    }
    if check_truck_site(state, *uv)? {
        match state.ownership().hex_owner.get(uv) {
            Some(Some(owner)) if *owner == state.turn().active_faction => {
                // Deploy checks capacity before supply eligibility (supply_hubs.py:24–30).
                if let Some(hub) = unique_hub_at(state, *uv)? {
                    if hub.trucks >= MAX_HUB_TRUCKS {
                        return Err(RuleRejection::SupplyHubFull.into());
                    }
                    if hub.faction != *owner {
                        return Err(RuleRejection::TruckPositionNotSupplied.into());
                    }
                }
            }
            Some(_) => return Err(RuleRejection::TruckPositionNotOwned.into()),
            None => {}
        }
    }
    Err(SimulationError::NotImplemented("action_deploy_truck"))
}

fn unique_hub_at(
    state: &GameState,
    hex: HexId,
) -> Result<Option<&crate::SupplyHubState>, SimulationError> {
    let mut hubs = state.supply_hubs().values().filter(|hub| hub.at == hex);
    let hub = hubs.next();
    if hubs.next().is_some() {
        return Err(SimulationError::InvariantViolation {
            reason: "multiple supply hubs at one hex",
        });
    }
    Ok(hub)
}

/// `Game.action_reorg_truck(self, uv)`, decompiled_game.py:899.
/// `SuppyHubReorg.check_action` first requires a hub and then checks ownership
/// (`decompiled_supply_hubs.py:62-108`). Deployment returns one truck immediately;
/// playing uses the stored start-of-turn hub supply status.
pub(crate) fn action_reorg_truck(
    state: &GameState,
    _command: &IssuedCommand,
    uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    let hub = match unique_hub_at(state, *uv)? {
        Some(hub) => hub,
        None if state.supply_hubs_complete => return Err(RuleRejection::NoSupplyHub.into()),
        None => return Err(SimulationError::NotImplemented("action_reorg_truck")),
    };
    match state.ownership().hex_owner.get(uv) {
        Some(Some(owner)) if *owner == state.turn().active_faction => {}
        Some(_) => return Err(RuleRejection::TruckPositionNotOwned.into()),
        None => return Err(SimulationError::NotImplemented("action_reorg_truck")),
    }
    let delay = match state.turn().phase_kind {
        PhaseKind::Deployment => 0,
        PhaseKind::Playing => match hub.in_supply {
            Some(true) => 1,
            Some(false) => 2,
            None => return Err(SimulationError::NotImplemented("action_reorg_truck")),
        },
        _ => return Err(SimulationError::InvalidPhase),
    };
    if !(1..=MAX_HUB_TRUCKS).contains(&hub.trucks) {
        return Err(SimulationError::InvariantViolation {
            reason: "invalid supply hub truck count",
        });
    }
    let before = state.battle_resources().clone();
    let mut after = before.clone();
    let queue = after
        .truck_queues
        .get_mut(&state.turn().active_faction)
        .ok_or(SimulationError::NotImplemented("action_reorg_truck"))?;
    queue.add(delay, 1)?;
    let next_hub = if hub.trucks == 1 {
        None
    } else {
        let mut updated = hub.clone();
        updated.trucks -= 1;
        Some(updated)
    };
    Ok(ProposedAction {
        delta: StateDelta {
            before_revision: state.revision(),
            after_revision: state
                .revision()
                .checked_add(1)
                .ok_or(SimulationError::RevisionOverflow)?,
            patches: vec![
                StatePatch::SupplyHub {
                    id: hub.id,
                    value: Change {
                        before: Some(hub.clone()),
                        after: next_hub,
                    },
                },
                StatePatch::BattleResources(Change { before, after }),
            ],
        },
        events: vec![DomainEvent::SupplyInvalidated],
        history: HistoryEffect::Record,
    })
}

/// `Game.action_set_trucks(self, trucks)`, decompiled_game.py:902.
/// `SetTrucks.check_action` rejects duplicate positions before other checks
/// (`decompiled_supply_hubs.py:113-116`). Its effect has a decompiler failure
/// marker and remains unimplemented.
pub(crate) fn action_set_trucks(
    state: &GameState,
    _command: &IssuedCommand,
    trucks: &Vec<TruckAllocation>,
) -> Result<ProposedAction, SimulationError> {
    let mut positions = BTreeSet::new();
    if trucks
        .iter()
        .any(|allocation| !positions.insert(allocation.hex))
    {
        return Err(RuleRejection::DuplicateTruckPosition.into());
    }
    // Source lines 121–145 check entries in order. Only advance past an entry
    // whose per-position checks are known; batch effects remain unimplemented.
    for allocation in trucks.iter().filter(|allocation| allocation.change != 0) {
        match state.ownership().hex_owner.get(&allocation.hex) {
            Some(owner) if *owner != Some(state.turn().active_faction) => {
                return Err(RuleRejection::TruckPositionNotOwned.into());
            }
            // Negative allocations require an existing hub (source lines 125–128).
            // Missing data cannot establish absence, or even ownership.
            Some(_) if allocation.change < 0 => {
                if unique_hub_at(state, allocation.hex)?.is_some() {
                    continue;
                }
                if state.supply_hubs_complete {
                    return Err(RuleRejection::NoSupplyHub.into());
                }
                break;
            }
            Some(_) => {
                if check_truck_site(state, allocation.hex)?
                    && unique_hub_at(state, allocation.hex)?.is_some_and(|hub| {
                        hub.trucks >= MAX_HUB_TRUCKS || hub.faction != state.turn().active_faction
                    })
                {
                    // router_supply.py:238,244: traffic excludes every existing hub;
                    // the eligible hubs set excludes full and other-faction hubs.
                    return Err(RuleRejection::TruckPositionNotSupplied.into());
                }
                // A non-full hub alone is not proof of current router eligibility.
                break;
            }
            None => break,
        }
    }
    Err(SimulationError::NotImplemented("action_set_trucks"))
}

/// `Game.action_supply_emergency(self, hq_id, unit_id)`, decompiled_game.py:938.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_supply_emergency(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_supply_emergency"))
}

/// `Game.action_motor_pool(self, hq_id, unit_id)`, decompiled_game.py:941.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_motor_pool(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_motor_pool"))
}

/// `Game.action_supply_dump(self, hq_id, unit_id)`, decompiled_game.py:944.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_supply_dump(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_supply_dump"))
}

/// `Game.action_air_supply(self, unit_id)`, decompiled_game.py:998.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_air_supply(
    _state: &GameState,
    _command: &IssuedCommand,
    _unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_air_supply"))
}
