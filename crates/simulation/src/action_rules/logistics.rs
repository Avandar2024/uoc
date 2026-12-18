//! Logistics domain: source-informed, transactional action handlers.
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use crate::transition::{Change, StatePatch};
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

// The source orders ownership, terrain and capacity differently for each
// operation. Keep those priorities explicit while sharing the predicates.
#[derive(Clone, Copy)]
enum TruckOperation {
    Deploy,
    Reorganize,
    Allocate,
    Withdraw,
}

impl TruckOperation {
    fn target<'a>(
        self,
        state: &'a GameState,
        snapshot: &mut Option<crate::supply_search::HubSites>,
        hex: HexId,
    ) -> Result<Option<&'a crate::SupplyHubState>, SimulationError> {
        use TruckOperation::*;
        let missing = || {
            SimulationError::MissingActionInputs(match self {
                Deploy => ActionKind::DeployTruck,
                Reorganize => ActionKind::ReorganizeTruck,
                Allocate | Withdraw => ActionKind::SetTrucks,
            })
        };
        let actor = state.turn().active_faction;
        let owned = || match state.ownership().hex_owner.get(&hex) {
            Some(Some(owner)) if *owner == actor => Ok(()),
            Some(_) => Err(RuleRejection::TruckPositionNotOwned.into()),
            None => Err(missing()),
        };
        let site = || match check_truck_site(state, hex)? {
            true => Ok(()),
            false => Err(missing()),
        };
        let existing = || match unique_hub_at(state, hex)? {
            Some(h) => Ok(h),
            None if state.supply_hubs_complete => Err(RuleRejection::NoSupplyHub.into()),
            None => Err(missing()),
        };
        match self {
            Reorganize => {
                let hub = existing()?;
                owned()?;
                return Ok(Some(hub));
            }
            Withdraw => {
                owned()?;
                return existing().map(Some);
            }
            Deploy => {
                site()?;
                owned()?;
            }
            Allocate => {
                owned()?;
                site()?;
            }
        }

        let Some(h) = unique_hub_at(state, hex)? else {
            use uoc_scenario::terrain_supply::TerrainRelief;
            if !state.supply_hubs_complete {
                return Err(missing());
            }
            if state
                .prepositioned_assets
                .values()
                .any(|asset| asset.at == Some(hex))
                || matches!(
                    state.relief.get(&hex),
                    Some(TerrainRelief::Alpine | TerrainRelief::Mountain)
                )
            {
                return Err(RuleRejection::TruckPositionNotSupplied.into());
            }
            if !state.assets_complete || !state.relief.contains_key(&hex) {
                return Err(missing());
            }
            let routes = state.hub_routes.as_ref().ok_or_else(&missing)?;
            let sites = match snapshot {
                Some(s) => s,
                None => snapshot.insert(routes.sites(state)?),
            };
            if !sites.reaches(state, routes, hex)? {
                return Err(RuleRejection::TruckPositionNotSupplied.into());
            }
            return Ok(None);
        };
        if h.trucks >= MAX_HUB_TRUCKS {
            return Err(match self {
                Deploy => RuleRejection::SupplyHubFull,
                _ => RuleRejection::TruckPositionNotSupplied,
            }
            .into());
        }
        if h.faction != actor {
            return Err(RuleRejection::TruckPositionNotSupplied.into());
        }
        // router_supply.py:231–247: existing hubs use live connectivity.
        // Cache only for this command, never across a commit or undo.
        if let Some(routes) = &state.hub_routes {
            let sites = match snapshot {
                Some(ids) => ids,
                None => snapshot.insert(routes.sites(state)?),
            };
            if !sites.connected.contains(&h.id) {
                return Err(RuleRejection::TruckPositionNotSupplied.into());
            }
        } else if !hub_has_direct_source(state, h) {
            return Err(missing());
        }
        Ok(Some(h))
    }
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
    prepare_trucks(state, ActionKind::DeployTruck, &[(*uv, hub, 1)])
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
    let hub = TruckOperation::Reorganize.target(state, &mut None, *uv)?;
    prepare_trucks(state, ActionKind::ReorganizeTruck, &[(*uv, hub, -1)])
}

fn withdrawal_delay(
    phase: PhaseKind,
    hub: &crate::SupplyHubState,
    action: ActionKind,
) -> Result<usize, SimulationError> {
    match phase {
        PhaseKind::Deployment => Ok(0),
        PhaseKind::Playing => hub
            .in_supply
            .map(|supplied| if supplied { 1 } else { 2 })
            .ok_or(SimulationError::MissingActionInputs(action)),
        _ => Err(SimulationError::InvalidPhase),
    }
}

// gamelike.py:259–261,652–663 and entities/supply.py:117–125.
// The ID set follows request order, including reuse after removing the maximum.
fn hub_patch(
    ids: &mut BTreeSet<SupplyHubId>,
    actor: FactionId,
    at: HexId,
    hub: Option<&crate::SupplyHubState>,
    change: i32,
) -> Result<StatePatch, SimulationError> {
    let mut next = match hub {
        Some(h) if (1..=MAX_HUB_TRUCKS).contains(&h.trucks) => h.clone(),
        Some(_) => {
            return Err(SimulationError::InvariantViolation {
                reason: "invalid supply hub truck count",
            });
        }
        None => {
            let id = SupplyHubId(ids.last().map_or(0, |id| id.0).checked_add(1).ok_or(
                SimulationError::InvariantViolation {
                    reason: "supply hub id overflow",
                },
            )?);
            ids.insert(id);
            crate::SupplyHubState {
                id,
                at,
                faction: actor,
                trucks: 0,
                value: 100,
                in_supply: Some(true),
            }
        }
    };
    let id = next.id;
    // The Python checker only tests the original count. Reject malformed bulk
    // requests outside the entity schema (supply.py:129–138) before patching.
    let count = i64::from(next.trucks) + i64::from(change);
    if count < 0 {
        return Err(RuleRejection::InsufficientResources.into());
    }
    if count > i64::from(MAX_HUB_TRUCKS) {
        return Err(RuleRejection::SupplyHubFull.into());
    }
    next.trucks = count as i32;
    if count == 0 {
        ids.remove(&id);
    }
    Ok(StatePatch::SupplyHub {
        id,
        value: Change {
            before: hub.cloned(),
            after: (count != 0).then_some(next),
        },
    })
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
        changes.push((allocation.hex, hub, allocation.change));
    }
    prepare_trucks(state, ActionKind::SetTrucks, &changes)
}

// The three commands differ in target validation. Once validated they share
// the same ordered hub changes, refund schedule, single debit and undo data.
fn prepare_trucks(
    state: &GameState,
    kind: ActionKind,
    changes: &[(HexId, Option<&crate::SupplyHubState>, i32)],
) -> Result<ProposedAction, SimulationError> {
    let actor = state.turn().active_faction;
    let mut after = state.battle_resources().clone();
    let queue = after
        .truck_queues
        .get_mut(&actor)
        .ok_or(SimulationError::MissingActionInputs(kind))?;
    let additions: u128 = changes
        .iter()
        .filter(|(_, _, n)| *n > 0)
        .map(|(_, _, n)| *n as u128)
        .sum();
    let refunds: u128 = changes
        .iter()
        .filter(|(_, _, n)| *n < 0)
        .map(|(_, _, n)| u128::from(n.unsigned_abs()))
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
    let mut ids = state.supply_hubs.keys().copied().collect();
    let mut first_refund: Option<(usize, u32)> = None;
    for &(at, hub, n) in changes {
        patches.push(hub_patch(&mut ids, actor, at, hub, n)?);
        if n < 0 {
            let delay = withdrawal_delay(
                state.turn().phase_kind,
                hub.ok_or(RuleRejection::NoSupplyHub)?,
                kind,
            )?;
            if first_refund.is_none_or(|(first, _)| delay < first) {
                first_refund = Some((delay, queue.available(delay)));
            }
            queue.add(delay, n.unsigned_abs())?;
        }
    }
    // All refunds precede the single debit (SetTrucks.apply offsets 720–788).
    let debit = u32::try_from(additions).map_err(|_| SimulationError::InvariantViolation {
        reason: "truck debit exceeds queue representation",
    })?;
    let refund = first_refund.map(|(delay, before)| (delay, queue.available(delay) - before));
    if queue.remove(0, debit) != debit {
        return Err(SimulationError::InvariantViolation {
            reason: "validated truck debit exceeds current slot",
        });
    }
    let mut events = vec![DomainEvent::SupplyInvalidated];
    if let Some((delay, trucks)) = refund {
        events.push(DomainEvent::TruckReorganized {
            faction: actor,
            trucks,
            available_turn: u64::from(state.turn().turn) + delay as u64,
        });
    }
    if &after != state.battle_resources() {
        patches.push(StatePatch::BattleResources(Change {
            before: state.battle_resources().clone(),
            after,
        }));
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
    let terms = inputs
        .action
        .as_ref()
        .filter(|a| a.level >= a.required_level)
        .ok_or(RuleRejection::HqActionUnavailable)?;
    let cost = i32::from(terms.cost);
    if hq.command_points < cost {
        return Err(RuleRejection::InsufficientResources.into());
    }
    let unit = super::living_unit(state, *unit_id)?;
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
    if unit.faction != faction || unit.supply_level == 3 {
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
