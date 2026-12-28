//! Logistics domain: source-informed, transactional action handlers.
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use crate::transition::{Change, StatePatch};
use crate::{GameState, RuleRejection, SimulationError};
use std::collections::BTreeSet;
use uoc_domain::*;

mod eligibility;
mod resolution;

use eligibility::TruckOperation;
use resolution::TruckResolution;
use uoc_logistics::trucks::TruckQueue;

struct TruckChange<'a> {
    at: HexId,
    hub: Option<&'a crate::SupplyHubState>,
    amount: i32,
}

struct TruckFacts<'a> {
    actor: FactionId,
    phase: PhaseKind,
    queue: &'a TruckQueue,
    hubs: &'a std::collections::BTreeMap<SupplyHubId, crate::SupplyHubState>,
}

// On an already verified owned hex, every source of this faction is eligible.
// The router keeps the last eligible declaration at each hex. A truck, rail,
// or port source contributes its own hex to _road_connections (router_supply.py:
// 151,173–183). This is sufficient for an existing hub, not a test for *all*
// connected positions; in particular, air and ship sources don't prove one.
pub(super) fn hub_has_direct_source(state: &GameState, hub: &crate::SupplyHubState) -> bool {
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

pub(super) fn unique_hub_at(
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

/// `Game.action_deploy_truck(self, uv)`, decompiled_game.py:896.
/// Check current availability first (decompiled_supply_hubs.py:11–15;
/// decompiled_gamelike.py:592–599). Existing hubs require a live route or direct source.
pub(crate) fn action_deploy_truck(
    state: &GameState,
    _command: &IssuedCommand,
    uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    let missing = || SimulationError::MissingActionInputs(ActionKind::DeployTruck);
    let actor = state.turn().active_faction;
    let queue = state
        .battle_resources()
        .truck_queues
        .get(&actor)
        .ok_or_else(missing)?;
    if queue.available(0) == 0 {
        return Err(RuleRejection::InsufficientResources.into());
    }
    let hub = TruckOperation::Deploy.target(state, &mut None, *uv)?;
    prepare_trucks(
        state,
        ActionKind::DeployTruck,
        &[TruckChange {
            at: *uv,
            hub,
            amount: 1,
        }],
    )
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
    let hub = TruckOperation::Reorganize.target(state, &mut None, *uv)?;
    prepare_trucks(
        state,
        ActionKind::ReorganizeTruck,
        &[TruckChange {
            at: *uv,
            hub,
            amount: -1,
        }],
    )
}

/// `Game.action_set_trucks(self, trucks)`, decompiled_game.py:902.
/// `SetTrucks.check_action` rejects duplicate positions before other checks
/// (`decompiled_supply_hubs.py:113-116`). Existing-hub effects follow verified
/// `SetTrucks.apply` bytecode; site eligibility is read from the pre-action network.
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
    let mut sites = None;
    for allocation in trucks.iter().filter(|allocation| allocation.change != 0) {
        let operation = if allocation.change < 0 {
            TruckOperation::Withdraw
        } else {
            TruckOperation::Allocate
        };
        let hub = operation.target(state, &mut sites, allocation.hex)?;
        changes.push(TruckChange {
            at: allocation.hex,
            hub,
            amount: allocation.change,
        });
    }
    prepare_trucks(state, ActionKind::SetTrucks, &changes)
}

// The three commands differ in target validation. Once validated they share
// the same ordered hub changes, refund schedule, single debit and undo data.
fn prepare_trucks(
    state: &GameState,
    kind: ActionKind,
    changes: &[TruckChange<'_>],
) -> Result<ProposedAction, SimulationError> {
    let actor = state.turn().active_faction;
    let queue = state
        .battle_resources()
        .truck_queues
        .get(&actor)
        .ok_or(SimulationError::MissingActionInputs(kind))?;
    let facts = TruckFacts {
        actor,
        phase: state.turn().phase_kind,
        queue,
        hubs: &state.supply_hubs,
    };
    let outcome = resolution::resolve(facts, kind, changes)?;
    propose_trucks(state, queue, outcome)
}

fn propose_trucks(
    state: &GameState,
    before: &TruckQueue,
    outcome: TruckResolution<'_>,
) -> Result<ProposedAction, SimulationError> {
    let actor = state.turn().active_faction;
    let TruckResolution {
        hubs,
        queue,
        refund,
    } = outcome;
    let mut patches: Vec<_> = hubs
        .into_iter()
        .map(resolution::HubOutcome::into_patch)
        .collect();
    let mut events = vec![DomainEvent::SupplyInvalidated];
    if let Some((delay, trucks)) = refund {
        events.push(DomainEvent::TruckReorganized {
            faction: actor,
            trucks,
            available_turn: u64::from(state.turn().turn) + delay as u64,
        });
    }
    if before != queue.as_ref() {
        patches.push(StatePatch::TruckQueue {
            faction: actor,
            value: Change {
                before: before.clone(),
                after: queue.into_owned(),
            },
        });
    }
    super::propose_patches(state, patches, events)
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
    let terms = state
        .battle_resources
        .orders
        .inputs
        .as_ref()
        .and_then(|d| d.terms.get(&(*hq_id, ActionKind::EmergencySupply)))
        .or(inputs.action.as_ref())
        .filter(|a| a.branch_available())
        .ok_or(RuleRejection::HqActionUnavailable)?;
    let cost = i32::from(terms.cost);
    if hq.command_points < cost {
        return Err(RuleRejection::InsufficientResources.into());
    }
    let unit = super::living_unit(state, *unit_id)?;
    if unit.hq != Some(*hq_id) || !hq.placed() {
        return Err(RuleRejection::UnitIneligible.into());
    }
    let at = unit.at.ok_or(RuleRejection::UnitIneligible)?;
    let in_range = super::orders::in_area(state, hq, &[at], missing)?;
    if !in_range || unit.fully_supplied() {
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
pub(crate) fn action_motor_pool(
    state: &GameState,
    command: &IssuedCommand,
    hq_id: &HqId,
    unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    super::orders::unit_order(state, command, *hq_id, *unit_id)
}

/// `Game.action_supply_dump(self, hq_id, unit_id)`, decompiled_game.py:944.
pub(crate) fn action_supply_dump(
    state: &GameState,
    command: &IssuedCommand,
    hq_id: &HqId,
    unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    super::orders::unit_order(state, command, *hq_id, *unit_id)
}

/// `Game.action_air_supply(self, unit_id)`, decompiled_game.py:998.
/// theater_assets.py:22–47. Stock and ordered recovery commit together.
pub(crate) fn action_air_supply(
    state: &GameState,
    _command: &IssuedCommand,
    unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    let faction = state.turn().active_faction;
    let asset = super::theater_asset::available(state, "air_supply", || {
        SimulationError::MissingActionInputs(ActionKind::AirSupply)
    })?;
    let unit = super::living_unit(state, *unit_id)?;
    if unit.faction != faction || unit.fully_supplied() {
        return Err(RuleRejection::UnitIneligible.into());
    }
    supply_proposal(
        state,
        unit,
        super::unit_supply::SupplySource::Air,
        vec![asset.spend()?],
        || SimulationError::MissingActionInputs(ActionKind::AirSupply),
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
