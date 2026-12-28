//! Resolve a unit order after authorization and attachment checks.
use super::{Error, MotorPoolState, OrderInputs, Reject};
use crate::UnitState;
use crate::state::Orders;
use uoc_domain::*;

pub(super) enum OrderUpdate {
    MotorPool,
    SupplyDump,
    Entrench,
    Defense(ActionKind),
}

pub(super) struct ResolvedOrder {
    pub unit: UnitState,
    pub update: OrderUpdate,
}

pub(super) fn resolve(
    u: &UnitState,
    h: HqId,
    at: HexId,
    kind: ActionKind,
    phase: PhaseKind,
    data: &OrderInputs,
    orders: &Orders,
) -> Result<ResolvedOrder, Error> {
    use ActionKind::*;
    let id = u.id;
    let missing = || Error::MissingActionInputs(kind);
    let mut next = u.clone();
    let supplied = u.fully_supplied();
    let (update, exhaust) = match kind {
        MotorPool
            if !u.has_equipment && u.motor_pool.is_none() && !matches!(u.action_points, 0 | 2) =>
        {
            next.motor_pool = Some(if u.action_points == 1 {
                let bonus = data.motor_pool_mp.ok_or_else(missing)?;
                next.move_points = u
                    .move_points
                    .checked_add(i32::from(bonus))
                    .ok_or(Error::InvalidPatch("motor pool MP overflow"))?;
                MotorPoolState::Used
            } else {
                MotorPoolState::Available
            });
            (OrderUpdate::MotorPool, false)
        }
        SupplyDump if supplied && !orders.dumps.contains(&id) => {
            (OrderUpdate::SupplyDump, !data.oversupply.contains(&h))
        }
        Entrench
            if supplied
                && u.has_active_steps()
                && u.entrenchment < i32::from(uoc_domain::MAX_ENTRENCHMENT)
                && !orders.entrenched.contains(&id) =>
        {
            if phase != PhaseKind::Deployment
                && (u.action_points != 3
                    || u.move_points < i32::from(*data.movement.get(&id).ok_or_else(missing)?))
            {
                return Err(Reject::UnitIneligible.into());
            }
            next.entrenchment += 1;
            (OrderUpdate::Entrench, false)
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
            (OrderUpdate::Defense(kind), true)
        }
        _ => return Err(Reject::UnitIneligible.into()),
    };
    if exhaust {
        next.action_points = 0;
        next.move_points = 0;
    }
    Ok(ResolvedOrder { unit: next, update })
}
