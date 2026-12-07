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

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum PathStepCheck {
    Accepted,
    Rejected,
    Overflow,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn movement_disruption_dominates(preferred: LabelValues, other: LabelValues) -> bool {
        preferred.remaining >= other.remaining
            && preferred.disruption <= other.disruption
    }

    pub open spec fn field_dominates(preferred: LabelValues, other: LabelValues) -> bool {
        movement_disruption_dominates(preferred, other) && preferred.distance >= other.distance
    }

    pub open spec fn field_rank_precedes(candidate: (u32, u32), current: (u32, u32)) -> bool {
        candidate.0 < current.0 || (candidate.0 == current.0 && candidate.1 > current.1)
    }

    pub open spec fn certified_field_precedes(candidate: LabelValues, current: LabelValues) -> bool {
        let candidate_rank = (candidate.disruption, candidate.distance);
        let current_rank = (current.disruption, current.distance);
        field_rank_precedes(candidate_rank, current_rank)
            || (candidate_rank == current_rank && candidate.remaining > current.remaining)
    }

    pub open spec fn disruption_after(current: u32, added: u32) -> int {
        let total = current as int + added as int;
        if total <= 100 { total } else { 100 }
    }

    pub open spec fn step_label_matches(
        input: LabelValues, spent: u32, added_disruption: u32, output: LabelValues,
    ) -> bool {
        output.remaining as int == input.remaining as int - spent as int
            && output.distance as int == input.distance as int + spent as int
            && output.route_length as int == input.route_length as int + 1
            && output.disruption as int == disruption_after(input.disruption, added_disruption)
    }
}

/// Rank keys contain disruption followed by distance. Equal keys keep the first label.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    result == field_rank_precedes(candidate, current),
))]
pub fn field_rank_prefers(candidate: (u32, u32), current: (u32, u32)) -> bool {
    candidate.0 < current.0 || (candidate.0 == current.0 && candidate.1 > current.1)
}

/// Resolve equal field ranks by remaining movement, independent of witness ordering.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    result == certified_field_precedes(candidate, current),
))]
pub fn certified_field_prefers(candidate: LabelValues, current: LabelValues) -> bool {
    let candidate_rank = (candidate.disruption, candidate.distance);
    let current_rank = (current.disruption, current.distance);
    field_rank_prefers(candidate_rank, current_rank)
        || (candidate_rank == current_rank && candidate.remaining > current.remaining)
}

#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    match result {
        Some(reach) => reach as int == remaining as int + 1,
        None => remaining == u32::MAX,
    },
))]
pub fn field_reach(remaining: u32) -> Option<u32> {
    remaining.checked_add(1)
}

/// Combine already selected charges before the per-label disruption cap is applied.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures ({
    let sum = first as int + second as int + third as int;
    match result {
        Some(total) => total as int == sum,
        None => sum > u32::MAX,
    }
}),))]
pub fn sum_edge_charges(first: u32, second: u32, third: u32) -> Option<u32> {
    let sum = first as u64 + second as u64 + third as u64;
    if sum <= u32::MAX as u64 {
        Some(sum as u32)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    result == field_dominates(preferred, other),
))]
pub fn dominates_for_field(preferred: LabelValues, other: LabelValues) -> bool {
    dominates_movement_and_disruption(preferred, other) && preferred.distance >= other.distance
}

#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    result == movement_disruption_dominates(preferred, other),
))]
pub fn dominates_movement_and_disruption(preferred: LabelValues, other: LabelValues) -> bool {
    preferred.remaining >= other.remaining && preferred.disruption <= other.disruption
}

#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    result as int == disruption_after(current, added),
))]
pub(super) fn capped_disruption(current: u32, added: u32) -> u32 {
    let total = current as u64 + added as u64;
    if total <= 100 { total as u32 } else { 100 }
}

/// Advance the numeric part of one traversable railway edge.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    match result {
        Some((disruption, steps)) => disruption as int == disruption_after(current, edge_cost)
            && steps as int == distance as int + 1,
        None => distance == u32::MAX,
    },
))]
pub fn advance_rail(current: u32, distance: u32, edge_cost: u32) -> Option<(u32, u32)> {
    let steps = distance.checked_add(1)?;
    Some((capped_disruption(current, edge_cost), steps))
}

/// A missing point cost represents either terminal edge code.
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures ({
    let (minimum, spent) = match point_cost {
        Some(points) => (points, points),
        None => (3, input.remaining),
    };
    let distance = input.distance as int + spent as int;
    let route_length = input.route_length as int + 1;
    match result {
        AdvanceOutcome::InsufficientMovement => input.remaining < minimum,
        AdvanceOutcome::Overflow => input.remaining >= minimum
            && (distance > u32::MAX || route_length > u32::MAX),
        AdvanceOutcome::Advanced(output) => input.remaining >= minimum
            && step_label_matches(input, spent, added_disruption, output),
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

/// Check one claimed transition on an edge already resolved by the caller.
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures ({
    let (minimum, spent) = match point_cost {
        Some(points) => (points, points),
        None => (3, input.remaining),
    };
    let eligible = input.remaining > 0 && input.remaining >= minimum;
    let overflows = eligible && (input.distance as int + spent as int > u32::MAX
        || input.route_length == u32::MAX);
    let valid = eligible && step_label_matches(input, spent, added_disruption, claimed);
    match result {
        PathStepCheck::Accepted => valid,
        PathStepCheck::Rejected => !valid && !overflows,
        PathStepCheck::Overflow => overflows,
    }
}),))]
pub fn check_path_step(
    input: LabelValues,
    point_cost: Option<u32>,
    added_disruption: u32,
    claimed: LabelValues,
) -> PathStepCheck {
    if input.remaining == 0 {
        return PathStepCheck::Rejected;
    }
    match advance(input, point_cost, added_disruption) {
        AdvanceOutcome::Advanced(actual)
            if actual.remaining == claimed.remaining
                && actual.disruption == claimed.disruption
                && actual.distance == claimed.distance
                && actual.route_length == claimed.route_length =>
        {
            PathStepCheck::Accepted
        }
        AdvanceOutcome::Overflow => PathStepCheck::Overflow,
        _ => PathStepCheck::Rejected,
    }
}
