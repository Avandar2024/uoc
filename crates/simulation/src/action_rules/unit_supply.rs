//! Unit effects only: neither targeting nor paying for delivery belongs here.
use crate::state::UnitState;

pub(super) enum SupplySource {
    Hq,
    Air,
}
pub(super) enum EffectError {
    MissingInputs,
    Invariant(&'static str),
}

/// Resolve recovery only when every possible terrain penalty gives the same result.
/// Ordered losses and tow eligibility are still needed for inactive specialists.
fn recovery_count(
    unit: &UnitState,
    eligible: usize,
    relief: Option<uoc_scenario::terrain_supply::TerrainRelief>,
) -> Result<usize, EffectError> {
    use uoc_scenario::{RecoveryMovement, terrain_supply::TerrainRelief};
    if eligible == 0 {
        return Ok(0);
    }
    let base = match unit.experience {
        0..=99 => 1,
        100..=199 => 2,
        200..=399 => 3,
        _ => return Err(EffectError::MissingInputs),
    };
    let penalty = match (relief, unit.recovery_movement.as_ref()) {
        (Some(TerrainRelief::Other | TerrainRelief::Alpine), _)
        | (_, Some(RecoveryMovement::Mountain)) => Some(0),
        (Some(TerrainRelief::Mountain), Some(RecoveryMovement::Other)) => Some(1),
        _ => None,
    };
    // unit.pyc::_fully_supply_unit, offsets 610–636: stop on equality
    // *after* decrement. Starting at zero therefore exhausts the queue.
    let recover = |budget| super::recovery::count(budget, eligible);
    match penalty {
        Some(p) => Ok(recover(base - p)),
        None if recover(base) == recover(base - 1) => Ok(recover(base)),
        None => Err(EffectError::MissingInputs),
    }
}

pub(super) fn emergency_resupply(
    unit: &UnitState,
    source: SupplySource,
    relief: Option<uoc_scenario::terrain_supply::TerrainRelief>,
) -> Result<UnitState, EffectError> {
    if unit.at.is_none() || !(0..=2).contains(&unit.supply_level) {
        return Err(EffectError::MissingInputs);
    }
    use crate::state::RecoveryLoss;
    let steps = usize::try_from(unit.suppressed_steps)
        .map_err(|_| EffectError::Invariant("negative suppressed steps"))?;
    let mut next = unit.clone();
    let recovered = if let Some(queue) = &unit.recovery_queue {
        if !queue.matches(steps, &unit.specialists) {
            return Err(EffectError::Invariant("invalid recovery queue"));
        }
        let eligible = super::recovery::eligible(&queue.inactive, &queue.tow_blocked);
        let n = recovery_count(unit, eligible.clone().count(), relief)?;
        let mut ordinary = 0;
        for loss in eligible.take(n) {
            match loss {
                RecoveryLoss::Step => ordinary += 1,
                RecoveryLoss::Specialist(i) => next.specialists[i].active = true,
            }
        }
        rebuild_losses(&mut next, steps - ordinary, queue.tow_blocked.clone());
        ordinary
    } else {
        if unit.specialists.iter().any(|s| !s.active) {
            return Err(EffectError::MissingInputs);
        }
        recovery_count(unit, steps, relief)?
    } as i32;
    next.active_steps = unit
        .active_steps
        .checked_add(recovered)
        .ok_or(EffectError::Invariant("emergency recovery overflow"))?;
    next.suppressed_steps -= recovered;
    if unit.supply_level == 0 {
        next.move_points = unit
            .move_points
            .checked_add(1)
            .ok_or(EffectError::Invariant("emergency movement overflow"))?;
    }
    if unit.supply_level <= 1 {
        next.action_points = 3;
    }
    next.supply_level = 3;
    next.supplied_by = match source {
        SupplySource::Hq => 1,
        SupplySource::Air => 2,
    };
    Ok(next)
}

// unit.py:433–469. Only the inactive subsequence belongs to recovery.
pub(super) fn rebuild_losses(
    unit: &mut UnitState,
    steps: usize,
    tow_blocked: std::collections::BTreeSet<usize>,
) {
    use crate::RecoveryLoss;
    let mut specs: Vec<_> = unit
        .specialists
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.active)
        .collect();
    specs.sort_by(|(_, a), (_, b)| b.type_tag.cmp(&a.type_tag));
    unit.recovery_queue = Some(crate::RecoveryQueue {
        inactive: std::iter::repeat_n(RecoveryLoss::Step, steps)
            .chain(specs.into_iter().map(|(i, _)| RecoveryLoss::Specialist(i)))
            .collect(),
        tow_blocked,
    });
}
