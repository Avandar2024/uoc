//! Live HQ checks and reversible order effects. See ACTION_CONTRACTS.md.
use crate::{
    GameState, HqState, OrderInputs, RuleRejection as Reject, SimulationError as Error,
    rules::ProposedAction,
    session::IssuedCommand,
    state::MotorPoolState,
    transition::{Change, StatePatch as Patch},
};
use uoc_domain::*;

mod authorized;
mod unit;

fn missing(cmd: &IssuedCommand) -> Error {
    Error::MissingActionInputs(cmd.action().kind())
}
pub(super) fn inputs<'a>(s: &'a GameState, c: &IssuedCommand) -> Result<&'a OrderInputs, Error> {
    s.battle_resources
        .orders
        .inputs
        .as_deref()
        .ok_or_else(|| missing(c))
}
pub(super) fn phasing(s: &GameState, id: HqId) -> Result<&HqState, Error> {
    let h = s.hqs.get(&id).ok_or(Reject::UnknownHq)?;
    if h.faction != s.turn().active_faction {
        return Err(Reject::ForeignHq.into());
    }
    Ok(h)
}
pub(super) fn in_area(
    s: &GameState,
    h: &HqState,
    targets: &[HexId],
    missing: impl FnOnce() -> Error,
) -> Result<bool, Error> {
    Ok(
        if let Some((net, range)) = s
            .hq_network
            .as_ref()
            .and_then(|n| n.ranges.get(&h.id).map(|r| (n, *r)))
        {
            let area = net.area(s, h, range)?;
            targets.iter().any(|at| area.contains(at))
        } else {
            let area = &s
                .emergency_hqs
                .get(&h.id)
                .filter(|_| s.revision() == 0)
                .ok_or_else(missing)?
                .area;
            targets.iter().any(|at| area.contains(at))
        },
    )
}

impl crate::state::HqActionTerms {
    pub(super) fn branch_available(&self) -> bool {
        self.level >= self.required_level
    }
}

impl HqState {
    pub(super) fn placed(&self) -> bool {
        self.at.is_some()
    }
}

struct Debit {
    hq: HqId,
    before: i32,
    cost: std::num::NonZeroU16,
}

impl Debit {
    fn patch(self) -> Patch {
        Patch::HqCommandPoints {
            id: self.hq,
            value: Change {
                before: self.before,
                after: self.before - i32::from(self.cost.get()),
            },
        }
    }
}

pub(super) fn authorize(
    s: &GameState,
    c: &IssuedCommand,
    id: HqId,
    targets: &[HexId],
) -> Result<Option<Patch>, Error> {
    Ok(authorized_debit(s, c, id, targets)?.map(Debit::patch))
}

/// HQAction checks branch and CP before target eligibility. No state changes
/// until the caller has also validated the target and all resulting effects.
fn authorized_debit(
    s: &GameState,
    c: &IssuedCommand,
    id: HqId,
    targets: &[HexId],
) -> Result<Option<Debit>, Error> {
    let h = phasing(s, id)?;
    let term = inputs(s, c)?
        .terms
        .get(&(id, c.action().kind()))
        .filter(|t| t.branch_available())
        .ok_or(Reject::HqActionUnavailable)?;
    let cost = i32::from(term.cost);
    if h.command_points < cost {
        return Err(Reject::InsufficientResources.into());
    }
    if !h.placed() {
        return Err(Reject::HqActionUnavailable.into());
    }
    let inside = in_area(s, h, targets, || missing(c))?;
    if !inside {
        return Err(Reject::HqActionUnavailable.into());
    }
    Ok(std::num::NonZeroU16::new(term.cost).map(|cost| Debit {
        hq: id,
        before: h.command_points,
        cost,
    }))
}

fn spending_effects(debit: Option<Debit>) -> (Vec<Patch>, Vec<DomainEvent>) {
    match debit {
        Some(debit) => {
            let hq = debit.hq;
            (vec![debit.patch()], vec![DomainEvent::HqChanged { hq }])
        }
        None => (vec![], vec![]),
    }
}

pub(super) fn unit_order(
    s: &GameState,
    c: &IssuedCommand,
    h: HqId,
    id: UnitId,
) -> Result<ProposedAction, Error> {
    authorized::AuthorizedUnitOrder::check(s, c, h, id)?.propose()
}

pub(super) fn positionable(s: &GameState, c: &IssuedCommand, at: HexId) -> Result<bool, Error> {
    if s.playable_hexes.is_empty() {
        return Err(missing(c));
    }
    Ok(s.playable_hexes.contains(&at)
        && s.map().land_sea(at).ok_or_else(|| missing(c))? == uoc_spatial::LandSea::Land)
}

pub(super) fn bridge(
    s: &GameState,
    c: &IssuedCommand,
    h: HqId,
    side: &LegacyUvt,
) -> Result<ProposedAction, Error> {
    let edge = decode_edge(s, c, side)?;
    bridge_order(s, c, h, edge)
}

pub(super) fn decode_edge(
    s: &GameState,
    c: &IssuedCommand,
    side: &LegacyUvt,
) -> Result<HexEdge, Error> {
    let grid = s
        .recon_grid
        .or_else(|| s.hub_routes.as_ref().map(|r| r.terrain.grid()))
        .ok_or_else(|| missing(c))?;
    let coord = |x: i32| usize::try_from(x).map_err(|_| Reject::InvalidBridge);
    let edge = grid
        .edge_from_uvt(uoc_spatial::legacy_grid::LegacyUvt {
            u: coord(side.u)?,
            v: coord(side.v)?,
            t: coord(side.t)?,
        })
        .map_err(|_| Reject::InvalidBridge)?;
    Ok(edge)
}

pub(super) fn demolish(s: &GameState, c: &IssuedCommand, edge: HexEdge) -> Result<Patch, Error> {
    let permanent = s
        .map_object_baseline
        .as_ref()
        .ok_or_else(|| missing(c))?
        .permanent_bridges
        .contains(&edge);
    if permanent && !s.infrastructure.destroyed_bridges.contains(&edge) {
        Ok(Patch::DestroyedBridge {
            edge,
            value: Change {
                before: false,
                after: true,
            },
        })
    } else if !permanent && s.infrastructure.pontoon_bridges.get(&edge) == Some(&false) {
        Ok(Patch::PontoonBridge {
            edge,
            value: Change {
                before: Some(false),
                after: None,
            },
        })
    } else {
        Err(Reject::InvalidBridge.into())
    }
}

fn bridge_order(
    s: &GameState,
    c: &IssuedCommand,
    h: HqId,
    edge: HexEdge,
) -> Result<ProposedAction, Error> {
    let kind = c.action().kind();
    let ends = [edge.low, edge.high];
    let debit = authorized_debit(s, c, h, &ends)?;
    let (mut patches, mut events) = spending_effects(debit);
    let data = inputs(s, c)?;
    let actor = s.turn().active_faction;
    if super::combat::both_banks_threatened(s, data, kind, ends)? {
        return Err(Reject::InvalidBridge.into());
    }
    for at in ends {
        if !positionable(s, c, at)?
            || (s.ownership().hex_owner.get(&at) != Some(&Some(actor))
                && s.units.values().any(|u| u.at == Some(at)))
        {
            return Err(Reject::InvalidBridge.into());
        }
    }
    let permanent = s
        .map_object_baseline
        .as_ref()
        .ok_or_else(|| missing(c))?
        .permanent_bridges
        .contains(&edge);
    match kind {
        ActionKind::BridgeRepair
            if permanent
                && s.infrastructure.destroyed_bridges.contains(&edge)
                && !s.battle_resources.orders.repairing.contains(&edge) =>
        {
            patches.push(Patch::PendingRepair {
                edge,
                value: Change {
                    before: false,
                    after: true,
                },
            })
        }
        ActionKind::BridgeCreate
            if !permanent
                && !s.infrastructure.pontoon_bridges.contains_key(&edge)
                && data.rivers.contains(&edge) =>
        {
            patches.push(Patch::PontoonBridge {
                edge,
                value: Change {
                    before: None,
                    after: Some(true),
                },
            })
        }
        ActionKind::BridgeDestroy => patches.push(demolish(s, c, edge)?),
        _ => return Err(Reject::InvalidBridge.into()),
    }
    if kind == ActionKind::BridgeDestroy {
        events.push(DomainEvent::SupplyInvalidated);
    }
    super::propose_patches(s, patches, events)
}

pub(super) fn upgrade(
    s: &GameState,
    c: &IssuedCommand,
    id: HqId,
    desc: &UpgradeDescription,
) -> Result<ProposedAction, Error> {
    let h = phasing(s, id)?;
    let before = s.battle_resources.clone();
    let mut after = before.clone();
    let orders = &mut after.orders;
    let data = std::sync::Arc::make_mut(orders.inputs.as_mut().ok_or_else(|| missing(c))?);
    let offer = data
        .upgrades
        .get_mut(&id)
        .and_then(|q| q.pop_front())
        .ok_or(Reject::InvalidUpgrade)?;
    // next_hq_upgrade evaluates these against current CP and specialization
    // counts, so one choice can change the alternatives in the next group.
    let used = |action| {
        data.specializations
            .get(&(id, action))
            .copied()
            .unwrap_or(0)
    };
    let free = offer.free.filter(|&action| used(action) == 0);
    let prestige_available = h.max_cp >= 9 || offer.paid.is_none() || free.is_none();
    let mut patches = vec![];
    let (delta, specialize) = match desc.0.as_str() {
        "cp_upgrade" if h.max_cp < 9 => {
            let mut next = h.clone();
            next.command_points = h
                .command_points
                .checked_add(1)
                .ok_or(Error::InvalidPatch("HQ CP overflow"))?;
            next.max_cp += 1;
            patches.push(Patch::Hq {
                id,
                value: Change {
                    before: Some(h.clone()),
                    after: Some(next),
                },
            });
            (
                -i64::from(*offer.cp_costs.get(&h.max_cp).ok_or_else(|| missing(c))?),
                None,
            )
        }
        "paid_specialization" => {
            let (action, prices) = offer.paid.ok_or(Reject::InvalidUpgrade)?;
            let cost = *prices
                .get(usize::from(used(action)))
                .ok_or_else(|| missing(c))?;
            (-i64::from(cost), Some(action))
        }
        "free_specialization" => (0, Some(free.ok_or(Reject::InvalidUpgrade)?)),
        "prestige" if prestige_available => (
            i64::from(offer.prestige.ok_or(Reject::InvalidUpgrade)?),
            None,
        ),
        _ => return Err(Reject::InvalidUpgrade.into()),
    };
    if let Some(action) = specialize {
        let term = data
            .terms
            .get_mut(&(id, action))
            .ok_or_else(|| missing(c))?;
        term.cost = term.cost.checked_sub(1).ok_or(Reject::InvalidUpgrade)?;
        let count = data.specializations.entry((id, action)).or_default();
        *count = count
            .checked_add(1)
            .ok_or(Error::InvalidPatch("specialization overflow"))?;
    }
    if delta != 0 {
        let budget = after.cards.as_mut().ok_or_else(|| missing(c))?;
        budget.prestige = budget
            .prestige
            .checked_add(delta)
            .filter(|v| *v >= 0)
            .ok_or(Reject::InsufficientResources)?;
    }
    patches.push(Patch::battle_resources(Change { before, after }));
    let mut events = vec![DomainEvent::HqChanged { hq: id }];
    if delta != 0 {
        events.push(DomainEvent::PrestigeChanged);
    }
    super::propose_patches(s, patches, events)
}

pub(super) fn arrive(
    s: &GameState,
    c: &IssuedCommand,
    id: UnitId,
    at: HexId,
) -> Result<ProposedAction, Error> {
    let data = inputs(s, c)?;
    let row = data.arrivals.get(&id).ok_or(Reject::InvalidArrival)?;
    let actor = s.turn().active_faction;
    if !s.battle_resources.enroute_units.contains(&id)
        || s.units.contains_key(&id)
        || row.unit.faction != actor
        || !row.positions.contains(&at)
        || s.ownership().hex_owner.get(&at) != Some(&Some(actor))
        || !positionable(s, c, at)?
        || s.units.values().any(|u| u.at == Some(at))
    {
        return Err(Reject::InvalidArrival.into());
    }
    let mut unit = row.unit.clone();
    unit.at = Some(at);
    let steps = usize::try_from(unit.suppressed_steps)
        .map_err(|_| Error::InvalidPatch("negative arrival strength"))?;
    let tow = unit
        .recovery_queue
        .take()
        .map(|q| q.tow_blocked)
        .unwrap_or_default();
    super::unit_supply::rebuild_losses(&mut unit, steps, tow);
    unit.supply_level = i32::from(uoc_domain::SupplyLevel::Full.get());
    unit.supplied_by = 0;
    unit.action_points = 3;
    unit.move_points = i32::from(*data.movement.get(&id).ok_or_else(|| missing(c))?);
    let before = s.battle_resources.clone();
    let mut after = before.clone();
    after.enroute_units.remove(&id);
    if !row.already_in_campaign {
        after.orders.new_campaign_units.insert(id);
    }
    super::propose_patches(
        s,
        vec![
            Patch::Unit {
                id,
                value: Change {
                    before: None,
                    after: Some(unit),
                },
            },
            Patch::battle_resources(Change { before, after }),
        ],
        vec![],
    )
}
