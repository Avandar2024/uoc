//! Recovery consumes a prefix of *eligible* losses, not a prefix of all losses.
//! The caller supplies only inactive entries, in authoritative queue order.
use std::collections::BTreeSet;

use crate::state::{RecoveryLoss as Loss, RecoveryQueue, SpecialistState};
use uoc_scenario::{RecoveryMovement, terrain_supply::TerrainRelief};

/// Number selected from the ordered eligible list. The legacy equality check
/// follows decrement, so starting with zero exhausts the list (unit.pyc 610–636).
fn count(budget: usize, eligible: usize) -> usize {
    if budget == 0 {
        eligible
    } else {
        budget.min(eligible)
    }
}

fn eligible<'a>(
    losses: &'a [Loss],
    tow_blocked: &'a BTreeSet<usize>,
) -> impl Iterator<Item = Loss> + Clone + 'a {
    losses.iter().copied().filter(|loss| match loss {
        Loss::Step => true,
        Loss::Specialist(slot) => !tow_blocked.contains(slot),
    })
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum EffectError {
    MissingInputs,
    Invariant(&'static str),
}

/// Resolve recovery only when every possible terrain penalty gives the same result.
/// Ordered losses and tow eligibility are still needed for inactive specialists.
fn recovery_count(
    experience: i32,
    movement: Option<&RecoveryMovement>,
    eligible: usize,
    relief: Option<TerrainRelief>,
) -> Result<usize, EffectError> {
    if eligible == 0 {
        return Ok(0);
    }
    let experience =
        uoc_domain::UnitExperience::checked(experience).ok_or(EffectError::MissingInputs)?;
    let base = match experience.get() {
        0..=99 => 1,
        100..=199 => 2,
        _ => 3,
    };
    let penalty = match (relief, movement) {
        (Some(TerrainRelief::Other | TerrainRelief::Alpine), _)
        | (_, Some(RecoveryMovement::Mountain)) => Some(0),
        (Some(TerrainRelief::Mountain), Some(RecoveryMovement::Other)) => Some(1),
        _ => None,
    };
    // unit.pyc::_fully_supply_unit, offsets 610–636: stop on equality
    // *after* decrement. Starting at zero therefore exhausts the queue.
    let recover = |budget| count(budget, eligible);
    match penalty {
        Some(p) => Ok(recover(base - p)),
        None if recover(base) == recover(base - 1) => Ok(recover(base)),
        None => Err(EffectError::MissingInputs),
    }
}

/// Roster indices remain valid because recovery never removes a specialist.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct RecoveryPlan {
    pub steps: i32,
    pub specialists: Vec<usize>,
}

pub(super) fn emergency_plan(
    suppressed: i32,
    specialists: &[SpecialistState],
    queue: Option<&RecoveryQueue>,
    experience: i32,
    movement: Option<&RecoveryMovement>,
    relief: Option<TerrainRelief>,
) -> Result<RecoveryPlan, EffectError> {
    let steps = usize::try_from(suppressed)
        .map_err(|_| EffectError::Invariant("negative suppressed steps"))?;
    let budget = |eligible| recovery_count(experience, movement, eligible, relief);
    let Some(queue) = queue else {
        // No ordering information is necessary when all losses are ordinary.
        if specialists.iter().any(|s| !s.active) {
            return Err(EffectError::MissingInputs);
        }
        return Ok(RecoveryPlan {
            steps: budget(steps)? as i32,
            specialists: Vec::new(),
        });
    };
    if !queue.matches(steps, specialists) {
        return Err(EffectError::Invariant("invalid recovery queue"));
    }
    let eligible = eligible(&queue.inactive, &queue.tow_blocked);
    let n = budget(eligible.clone().count())?;
    let mut plan = RecoveryPlan {
        steps: 0,
        specialists: Vec::new(),
    };
    for loss in eligible.take(n) {
        match loss {
            Loss::Step => plan.steps += 1,
            Loss::Specialist(i) => plan.specialists.push(i),
        }
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_relief_is_acceptable_only_when_the_recovered_prefix_is_certain() {
        for (xp, eligible, expected) in [
            (0, 1, Ok(1)),
            (99, 2, Err(EffectError::MissingInputs)),
            (100, 2, Err(EffectError::MissingInputs)),
            (199, 1, Ok(1)),
            (200, 2, Ok(2)),
            (399, 3, Err(EffectError::MissingInputs)),
            (400, 0, Ok(0)),
            (400, 1, Err(EffectError::MissingInputs)),
            (-1, 1, Err(EffectError::MissingInputs)),
        ] {
            assert_eq!(recovery_count(xp, None, eligible, None), expected);
        }
    }

    #[test]
    fn zero_budget_exhausts_only_eligible_losses() {
        let specialists = ["blocked", "free"].map(|tag| SpecialistState {
            type_tag: tag.into(),
            active: false,
            captured: false,
        });
        let queue = RecoveryQueue {
            inactive: vec![
                Loss::Specialist(0),
                Loss::Step,
                Loss::Specialist(1),
                Loss::Step,
            ],
            tow_blocked: [0].into(),
        };
        let plan = emergency_plan(
            2,
            &specialists,
            Some(&queue),
            0,
            Some(&RecoveryMovement::Other),
            Some(TerrainRelief::Mountain),
        )
        .unwrap();
        assert_eq!(
            plan,
            RecoveryPlan {
                steps: 2,
                specialists: vec![1]
            }
        );
    }

    #[test]
    fn missing_loss_order_and_corrupt_loss_order_are_distinct() {
        let specialists = [SpecialistState {
            type_tag: "medic".into(),
            active: false,
            captured: false,
        }];
        let queue = RecoveryQueue {
            inactive: vec![Loss::Specialist(0), Loss::Specialist(0)],
            tow_blocked: BTreeSet::new(),
        };
        assert_eq!(
            emergency_plan(0, &specialists, None, 0, None, None),
            Err(EffectError::MissingInputs)
        );
        assert_eq!(
            emergency_plan(0, &specialists, Some(&queue), 0, None, None),
            Err(EffectError::Invariant("invalid recovery queue"))
        );
    }
}
