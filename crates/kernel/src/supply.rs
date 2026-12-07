//! Bounded arithmetic shared by supply-route labels and the Verus target.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct LabelValues {
    pub remaining: u32,
    pub disruption: u32,
    pub distance: u32,
    pub route_length: u32,
}

/// Numeric outcome of attempting one supply step.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum AdvanceOutcome {
    InsufficientMovement,
    Overflow,
    Advanced(LabelValues),
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn field_dominates(preferred: LabelValues, other: LabelValues) -> bool {
        preferred.remaining >= other.remaining
            && preferred.disruption <= other.disruption
            && preferred.distance >= other.distance
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    result == field_dominates(preferred, other),
))]
pub fn dominates_for_field(preferred: LabelValues, other: LabelValues) -> bool {
    preferred.remaining >= other.remaining
        && preferred.disruption <= other.disruption
        && preferred.distance >= other.distance
}

#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    result as int == if current as int + added as int <= 100 {
        current as int + added as int
    } else {
        100
    },
))]
pub(super) fn capped_disruption(current: u32, added: u32) -> u32 {
    let total = current as u64 + added as u64;
    if total <= 100 { total as u32 } else { 100 }
}

/// A missing point cost represents either terminal edge code.
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures ({
    let (minimum, spent) = match point_cost {
        Some(points) => (points, points),
        None => (3, input.remaining),
    };
    let distance = input.distance as int + spent as int;
    let route_length = input.route_length as int + 1;
    let disruption = input.disruption as int + added_disruption as int;
    match result {
        AdvanceOutcome::InsufficientMovement => input.remaining < minimum,
        AdvanceOutcome::Overflow => input.remaining >= minimum
            && (distance > u32::MAX || route_length > u32::MAX),
        AdvanceOutcome::Advanced(output) => input.remaining >= minimum
            && output.remaining as int == input.remaining as int - spent as int
            && output.distance as int == distance
            && output.route_length as int == route_length
            && output.disruption as int == if disruption <= 100 { disruption } else { 100 },
    }
}),))]
pub fn advance(
    input: LabelValues,
    point_cost: Option<u32>,
    added_disruption: u32,
) -> AdvanceOutcome {
    let spent = match point_cost {
        Some(points) if points <= input.remaining => points,
        None if input.remaining >= 3 => input.remaining,
        _ => return AdvanceOutcome::InsufficientMovement,
    };
    let Some(distance) = input.distance.checked_add(spent) else {
        return AdvanceOutcome::Overflow;
    };
    let Some(route_length) = input.route_length.checked_add(1) else {
        return AdvanceOutcome::Overflow;
    };
    AdvanceOutcome::Advanced(LabelValues {
        remaining: input.remaining - spent,
        disruption: capped_disruption(input.disruption, added_disruption),
        distance,
        route_length,
    })
}
