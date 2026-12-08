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

// On an already verified owned hex, every source of this faction is eligible.
// The router keeps the last eligible declaration at each hex. A truck, rail,
// or port source contributes its own hex to _road_connections (router_supply.py:
// 151,173–183). This is sufficient for an existing hub, not a test for *all*
// connected positions; in particular, air and ship sources don't prove one.
fn hub_has_direct_source(state: &GameState, hub: &crate::SupplyHubState) -> bool {
    use uoc_scenario::supply_sources::SourceKind;
    state.supply_sources_complete()
        && state
            .supply_sources()
            .values()
            .filter(|s| s.at == hub.at && s.faction == hub.faction)
            .max_by_key(|s| s.declaration_order)
            .is_some_and(|s| {
                matches!(
                    s.source_kind,
                    SourceKind::Truck | SourceKind::Rail | SourceKind::Port
                )
            })
}

/// `Game.action_deploy_truck(self, uv)`, decompiled_game.py:896.
/// Check current availability first (decompiled_supply_hubs.py:11–15;
/// decompiled_gamelike.py:592–599). Only direct-source existing hubs can commit.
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
                    if hub_has_direct_source(state, hub) {
                        if hub.trucks < 1 {
                            return Err(SimulationError::InvariantViolation {
                                reason: "invalid supply hub truck count",
                            });
                        }
                        let mut after = state.battle_resources().clone();
                        let current = after.truck_queues.get_mut(owner).ok_or(
                            SimulationError::InvariantViolation {
                                reason: "validated truck queue missing",
                            },
                        )?;
                        current.remove(0, 1);
                        let mut updated = hub.clone();
                        updated.trucks += 1;
                        return propose_hub_change(state, hub, Some(updated), after);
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
    let delay = withdrawal_delay(state.turn().phase_kind, hub, "action_reorg_truck")?;
    if !(1..=MAX_HUB_TRUCKS).contains(&hub.trucks) {
        return Err(SimulationError::InvariantViolation {
            reason: "invalid supply hub truck count",
        });
    }
    let mut after = state.battle_resources().clone();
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
    let mut proposed = propose_hub_change(state, hub, next_hub, after)?;
    // SuppyHubReorg._changes: first increased queue slot, relative to the current turn.
    proposed.events.push(DomainEvent::TruckReorganized {
        faction: state.turn().active_faction,
        available_turn: u64::from(state.turn().turn) + delay as u64,
    });
    Ok(proposed)
}

fn withdrawal_delay(
    phase: PhaseKind,
    hub: &crate::SupplyHubState,
    action: &'static str,
) -> Result<usize, SimulationError> {
    match phase {
        PhaseKind::Deployment => Ok(0),
        PhaseKind::Playing => hub
            .in_supply
            .map(|supplied| if supplied { 1 } else { 2 })
            .ok_or(SimulationError::NotImplemented(action)),
        _ => Err(SimulationError::InvalidPhase),
    }
}

fn propose_hub_change(
    state: &GameState,
    hub: &crate::SupplyHubState,
    next_hub: Option<crate::SupplyHubState>,
    after: crate::BattleResources,
) -> Result<ProposedAction, SimulationError> {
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
                StatePatch::BattleResources(Change {
                    before: state.battle_resources().clone(),
                    after,
                }),
            ],
        },
        events: vec![DomainEvent::SupplyInvalidated],
        history: HistoryEffect::Record,
    })
}

/// `Game.action_set_trucks(self, trucks)`, decompiled_game.py:902.
/// `SetTrucks.check_action` rejects duplicate positions before other checks
/// (`decompiled_supply_hubs.py:113-116`). Existing-hub effects follow verified
/// `SetTrucks.apply` bytecode; new sites and unresolved routes fail closed.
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
    // Validate the *whole* request against the pre-action state. In particular,
    // a removal cannot change the eligibility of a later addition.
    let mut changes = Vec::new();
    let unsupported = SimulationError::NotImplemented("action_set_trucks");
    let actor = state.turn().active_faction;
    for allocation in trucks.iter().filter(|allocation| allocation.change != 0) {
        match state.ownership().hex_owner.get(&allocation.hex) {
            Some(owner) if *owner != Some(state.turn().active_faction) => {
                return Err(RuleRejection::TruckPositionNotOwned.into());
            }
            // Negative allocations require an existing hub (source lines 125–128).
            // Missing data cannot establish absence, or even ownership.
            Some(_) if allocation.change < 0 => {
                if let Some(hub) = unique_hub_at(state, allocation.hex)? {
                    changes.push((hub, allocation.change));
                    continue;
                }
                if state.supply_hubs_complete {
                    return Err(RuleRejection::NoSupplyHub.into());
                }
                return Err(unsupported);
            }
            Some(_) => {
                if !check_truck_site(state, allocation.hex)? {
                    return Err(unsupported);
                }
                let Some(hub) = unique_hub_at(state, allocation.hex)? else {
                    return Err(unsupported);
                };
                if hub.trucks >= MAX_HUB_TRUCKS || hub.faction != actor {
                    return Err(RuleRejection::TruckPositionNotSupplied.into());
                }
                if !hub_has_direct_source(state, hub) {
                    return Err(unsupported);
                }
                changes.push((hub, allocation.change));
            }
            None => return Err(unsupported),
        }
    }
    if changes.is_empty() {
        return Err(unsupported);
    }
    let mut after = state.battle_resources().clone();
    let Some(queue) = after.truck_queues.get_mut(&actor) else {
        return Err(unsupported);
    };
    let additions: u128 = changes
        .iter()
        .filter(|(_, n)| *n > 0)
        .map(|(_, n)| *n as u128)
        .sum();
    let refunds: u128 = changes
        .iter()
        .filter(|(_, n)| *n < 0)
        .map(|(_, n)| u128::from(n.unsigned_abs()))
        .sum();
    let immediate = if state.turn().phase_kind == PhaseKind::Deployment {
        refunds
    } else {
        0
    };
    if additions > u128::from(queue.available(0)) + immediate {
        return Err(RuleRejection::InsufficientResources.into());
    }
    let mut patches = Vec::new();
    for (hub, n) in changes {
        let Some(count) = hub.trucks.checked_add(n) else {
            return Err(unsupported);
        };
        // Out-of-range bulk counts are not interpreted as saturation or clamping.
        if !(1..=MAX_HUB_TRUCKS).contains(&hub.trucks) || !(0..=MAX_HUB_TRUCKS).contains(&count) {
            return Err(unsupported);
        }
        if n < 0 {
            queue.add(
                withdrawal_delay(state.turn().phase_kind, hub, "action_set_trucks")?,
                n.unsigned_abs(),
            )?;
        }
        let next = (count != 0).then(|| {
            let mut next = hub.clone();
            next.trucks = count;
            next
        });
        patches.push(StatePatch::SupplyHub {
            id: hub.id,
            value: Change {
                before: Some(hub.clone()),
                after: next,
            },
        });
    }
    // All refunds precede the single debit (SetTrucks.apply offsets 720–788).
    let debit = u32::try_from(additions).map_err(|_| SimulationError::InvariantViolation {
        reason: "truck debit exceeds queue representation",
    })?;
    queue.remove(0, debit);
    patches.push(StatePatch::BattleResources(Change {
        before: state.battle_resources().clone(),
        after,
    }));
    Ok(ProposedAction {
        delta: StateDelta {
            before_revision: state.revision(),
            after_revision: state
                .revision()
                .checked_add(1)
                .ok_or(SimulationError::RevisionOverflow)?,
            patches,
        },
        events: vec![DomainEvent::SupplyInvalidated],
        history: HistoryEffect::Record,
    })
}

/// `HQUnitAction.check_action` + `SupplyEmergency._apply`: HQ terms and live
/// command area precede recovery; no theater asset is used.
pub(crate) fn action_supply_emergency(
    state: &GameState,
    _command: &IssuedCommand,
    hq_id: &HqId,
    unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    let missing = || SimulationError::NotImplemented("action_supply_emergency");
    let hq = state.hqs.get(hq_id).ok_or(RuleRejection::UnknownHq)?;
    if hq.faction != state.turn().active_faction {
        return Err(RuleRejection::ForeignHq.into());
    }
    let router = state
        .hq_network
        .as_ref()
        .and_then(|net| net.ranges.get(hq_id).map(|&range| (net, range)));
    let inputs = state
        .emergency_hqs
        .get(hq_id)
        .filter(|_| router.is_some() || state.revision() == 0)
        .ok_or_else(missing)?;
    let terms = inputs
        .action
        .as_ref()
        .filter(|a| a.level >= a.required_level)
        .ok_or(RuleRejection::HqActionUnavailable)?;
    let cost = i32::from(terms.cost);
    if hq.command_points < cost {
        return Err(RuleRejection::InsufficientResources.into());
    }
    let unit = state
        .units
        .get(unit_id)
        .filter(|u| u.active_steps != 0 || u.suppressed_steps != 0)
        .ok_or(RuleRejection::UnknownUnit(*unit_id))?;
    if unit.hq != Some(*hq_id) || hq.at.is_none() {
        return Err(RuleRejection::UnitIneligible.into());
    }
    let at = unit.at.ok_or(RuleRejection::UnitIneligible)?;
    let in_range = match router {
        Some((net, range)) => net.area(state, hq, range)?.contains(&at),
        None => inputs.area.contains(&at),
    };
    if !in_range || unit.supply_level == 3 {
        return Err(RuleRejection::UnitIneligible.into());
    }
    let mut patches = Vec::new();
    if cost != 0 {
        patches.push(StatePatch::HqCommandPoints {
            id: *hq_id,
            value: Change {
                before: hq.command_points,
                after: hq.command_points - cost,
            },
        });
    }
    supply_proposal(
        state,
        unit,
        super::unit_supply::SupplySource::Hq,
        patches,
        missing,
    )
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
    state: &GameState,
    _command: &IssuedCommand,
    unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    let faction = state.turn().active_faction;
    let asset = super::theater_asset::available(state, "air_supply", || {
        SimulationError::NotImplemented("action_air_supply")
    })?;
    let unit = state
        .units
        .get(unit_id)
        .filter(|u| u.active_steps != 0 || u.suppressed_steps != 0)
        .ok_or(RuleRejection::UnknownUnit(*unit_id))?;
    if unit.faction != faction || unit.supply_level == 3 {
        return Err(RuleRejection::UnitIneligible.into());
    }
    supply_proposal(
        state,
        unit,
        super::unit_supply::SupplySource::Air,
        vec![asset.spend()?],
        || SimulationError::NotImplemented("action_air_supply"),
    )
}

fn supply_proposal(
    state: &GameState,
    unit: &crate::UnitState,
    source: super::unit_supply::SupplySource,
    mut patches: Vec<StatePatch>,
    missing: impl FnOnce() -> SimulationError,
) -> Result<ProposedAction, SimulationError> {
    use super::unit_supply::{EffectError, emergency_resupply};
    let relief = unit.at.and_then(|hex| state.relief.get(&hex).copied());
    let next = emergency_resupply(unit, source, relief).map_err(|e| match e {
        EffectError::MissingInputs => missing(),
        EffectError::Invariant(reason) => SimulationError::InvariantViolation { reason },
    })?;
    patches.push(StatePatch::Unit {
        id: unit.id,
        value: Change {
            before: Some(unit.clone()),
            after: Some(next),
        },
    });
    super::propose_patches(
        state,
        patches,
        vec![DomainEvent::UnitSupplied { unit: unit.id }],
    )
}
