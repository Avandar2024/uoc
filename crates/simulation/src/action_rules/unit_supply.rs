//! Unit effects only: neither targeting nor paying for delivery belongs here.
pub(super) use super::recovery::EffectError;
use super::recovery::emergency_plan;
use crate::state::UnitState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SupplyLevel {
    Empty,
    Low,
    Partial,
    Full,
}

impl SupplyLevel {
    fn checked(raw: i32) -> Option<Self> {
        match raw {
            0 => Some(Self::Empty),
            1 => Some(Self::Low),
            2 => Some(Self::Partial),
            3 => Some(Self::Full),
            _ => None,
        }
    }
}

impl UnitState {
    pub(super) fn fully_supplied(&self) -> bool {
        SupplyLevel::checked(self.supply_level) == Some(SupplyLevel::Full)
    }

    pub(super) fn has_surviving_steps(&self) -> bool {
        i64::from(self.active_steps) + i64::from(self.suppressed_steps) != 0
    }

    pub(super) fn has_active_steps(&self) -> bool {
        self.active_steps > 0
    }
}

pub(super) enum SupplySource {
    Hq,
    Air,
}
pub(super) fn emergency_resupply(
    unit: &UnitState,
    source: SupplySource,
    relief: Option<uoc_scenario::terrain_supply::TerrainRelief>,
) -> Result<UnitState, EffectError> {
    let level = SupplyLevel::checked(unit.supply_level).ok_or(EffectError::MissingInputs)?;
    if unit.at.is_none() || level == SupplyLevel::Full {
        return Err(EffectError::MissingInputs);
    }
    let plan = emergency_plan(
        unit.suppressed_steps,
        &unit.specialists,
        unit.recovery_queue.as_ref(),
        unit.experience,
        unit.recovery_movement.as_ref(),
        relief,
    )?;
    let mut next = unit.clone();
    for slot in plan.specialists {
        next.specialists[slot].active = true;
    }
    next.active_steps = unit
        .active_steps
        .checked_add(plan.steps)
        .ok_or(EffectError::Invariant("emergency recovery overflow"))?;
    next.suppressed_steps -= plan.steps;
    if let Some(queue) = &unit.recovery_queue {
        let remaining = next.suppressed_steps as usize;
        rebuild_losses(&mut next, remaining, queue.tow_blocked.clone());
    }
    if level == SupplyLevel::Empty {
        next.move_points = unit
            .move_points
            .checked_add(1)
            .ok_or(EffectError::Invariant("emergency movement overflow"))?;
    }
    if matches!(level, SupplyLevel::Empty | SupplyLevel::Low) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supply_and_step_boundaries_do_not_clamp_or_overflow() {
        let session =
            crate::SimulationSession::from_scenario(&uoc_scenario::fixtures::synthetic_duel())
                .unwrap();
        let mut u = session
            .state_for_tests()
            .units()
            .values()
            .next()
            .unwrap()
            .clone();
        for raw in [i32::MIN, -1, 0, 1, 2, 3, 4, i32::MAX] {
            u.supply_level = raw;
            assert_eq!(u.fully_supplied(), raw == 3);
            assert_eq!(SupplyLevel::checked(raw).is_some(), (0..=3).contains(&raw));
            if !(0..=2).contains(&raw) {
                assert!(matches!(
                    emergency_resupply(&u, SupplySource::Air, None),
                    Err(EffectError::MissingInputs)
                ));
            }
        }
        for (active, suppressed, living, ready) in [
            (0, 0, false, false),
            (0, 2, true, false),
            (1, 0, true, true),
            (i32::MAX, i32::MAX, true, true),
        ] {
            u.active_steps = active;
            u.suppressed_steps = suppressed;
            assert_eq!(u.has_surviving_steps(), living);
            assert_eq!(u.has_active_steps(), ready);
        }
    }
}
