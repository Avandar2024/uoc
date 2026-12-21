//! Live HQ checks and reversible order effects. See ACTION_CONTRACTS.md.
use crate::{
    GameState, HqState, OrderInputs, RuleRejection as Reject, SimulationError as Error,
    rules::ProposedAction,
    session::IssuedCommand,
    state::{MotorPoolState, Orders},
    transition::{Change, StatePatch as Patch},
};
use uoc_domain::*;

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
fn phasing(s: &GameState, id: HqId) -> Result<&HqState, Error> {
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

/// HQAction checks branch and CP before target eligibility. No state changes
/// until the caller has also validated the target and all resulting effects.
pub(super) fn authorize(
    s: &GameState,
    c: &IssuedCommand,
    id: HqId,
    targets: &[HexId],
) -> Result<Vec<Patch>, Error> {
    let h = phasing(s, id)?;
    let term = inputs(s, c)?
        .terms
        .get(&(id, c.action().kind()))
        .filter(|t| t.level >= t.required_level)
        .ok_or(Reject::HqActionUnavailable)?;
    let cost = i32::from(term.cost);
    if h.command_points < cost {
        return Err(Reject::InsufficientResources.into());
    }
    if h.at.is_none() {
        return Err(Reject::HqActionUnavailable.into());
    }
    let inside = in_area(s, h, targets, || missing(c))?;
    if !inside {
        return Err(Reject::HqActionUnavailable.into());
    }
    Ok(if cost == 0 {
        vec![]
    } else {
        vec![Patch::HqCommandPoints {
            id,
            value: Change {
                before: h.command_points,
                after: h.command_points - cost,
            },
        }]
    })
}

fn spending_events(patches: &[Patch], hq: HqId) -> Vec<DomainEvent> {
    if patches
        .iter()
        .any(|p| matches!(p, Patch::HqCommandPoints { .. }))
    {
        vec![DomainEvent::HqChanged { hq }]
    } else {
        vec![]
    }
}

fn order_patch(s: &GameState, orders: Orders) -> Patch {
    let before = s.battle_resources.clone();
    let mut after = before.clone();
    after.orders = orders;
    Patch::BattleResources(Change { before, after })
}

pub(super) fn unit_order(
    s: &GameState,
    c: &IssuedCommand,
    h: HqId,
    id: UnitId,
) -> Result<ProposedAction, Error> {
    use ActionKind::*;
    let u = super::living_unit(s, id)?;
    let at = u.at.ok_or(Reject::UnitIneligible)?;
    let mut patches = authorize(s, c, h, &[at])?;
    if u.hq != Some(h) {
        return Err(Reject::UnitIneligible.into());
    }
    let data = inputs(s, c)?;
    let mut next = u.clone();
    let mut orders = s.battle_resources.orders.clone();
    let kind = c.action().kind();
    let supplied = u.supply_level == 3;
    let exhaust = match kind {
        MotorPool
            if !u.has_equipment && u.motor_pool.is_none() && !matches!(u.action_points, 0 | 2) =>
        {
            next.motor_pool = Some(if u.action_points == 1 {
                let bonus = data.motor_pool_mp.ok_or_else(|| missing(c))?;
                next.move_points = u
                    .move_points
                    .checked_add(i32::from(bonus))
                    .ok_or(Error::InvalidPatch("motor pool MP overflow"))?;
                MotorPoolState::Used
            } else {
                MotorPoolState::Available
            });
            false
        }
        SupplyDump if supplied && orders.dumps.insert(id) => !data.oversupply.contains(&h),
        Entrench
            if supplied
                && u.active_steps > 0
                && u.entrenchment < 2
                && orders.entrenched.insert(id) =>
        {
            if s.turn().phase_kind != PhaseKind::Deployment
                && (u.action_points != 3
                    || u.move_points
                        < i32::from(*data.movement.get(&id).ok_or_else(|| missing(c))?))
            {
                return Err(Reject::UnitIneligible.into());
            }
            next.entrenchment += 1;
            false
        }
        NoRetreat | Rearguard | ElasticDefense
            if supplied
                && u.experience >= 100
                && u.active_steps > 2
                && u.retreated == 0
                && !u.has_defense_flag =>
        {
            if kind == ElasticDefense
                && !(data.mobile_armor.contains(&id) && data.elastic_terrain.contains(&at))
            {
                return Err(Reject::UnitIneligible.into());
            }
            next.has_defense_flag = true;
            orders.defenses.insert(id, kind);
            true
        }
        _ => return Err(Reject::UnitIneligible.into()),
    };
    if exhaust {
        next.action_points = 0;
        next.move_points = 0;
    }
    patches.push(Patch::Unit {
        id,
        value: Change {
            before: Some(u.clone()),
            after: Some(next),
        },
    });
    if kind != MotorPool {
        patches.push(order_patch(s, orders));
    }
    let mut events = spending_events(&patches, h);
    if kind == MotorPool {
        events.push(DomainEvent::UnitMotorPoolChanged { unit: id });
    }
    super::propose_patches(s, patches, events)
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
    let mut patches = authorize(s, c, h, &ends)?;
    let data = inputs(s, c)?;
    let actor = s.turn().active_faction;
    let zoc = data.enemy_zoc.get(&actor).ok_or_else(|| missing(c))?;
    if ends.iter().all(|at| zoc.contains(at)) {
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
    let mut orders = s.battle_resources.orders.clone();
    match kind {
        ActionKind::BridgeRepair
            if permanent
                && s.infrastructure.destroyed_bridges.contains(&edge)
                && orders.repairing.insert(edge) =>
        {
            patches.push(order_patch(s, orders))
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
    let mut events = spending_events(&patches, h);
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
    patches.push(Patch::BattleResources(Change { before, after }));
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
    unit.supply_level = 3;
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
            Patch::BattleResources(Change { before, after }),
        ],
        vec![],
    )
}
