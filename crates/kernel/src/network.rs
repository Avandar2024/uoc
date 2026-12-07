//! Checked arithmetic for the supply network before field propagation.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

use crate::supply::sum_edge_charges;

/// The disruption contribution of a validated supply value in 0..=100.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct SupplyDeficit(u32);

#[cfg(verus_keep_ghost)]
verus! {
    impl SupplyDeficit {
        pub closed spec fn amount(self) -> int {
            self.0 as int
        }
    }

    pub open spec fn road_min(a: (u32, u32), b: (u32, u32)) -> (u32, u32) {
        (
            if a.0 <= b.0 { a.0 } else { b.0 },
            if a.1 <= b.1 { a.1 } else { b.1 },
        )
    }
}

/// Convert a raw signed supply value before evaluating any other inputs.
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    match result {
        Some(deficit) => 0 <= value <= 100 && deficit.amount() == 100 - value as int,
        None => value < 0 || value > 100,
    },
))]
pub fn supply_deficit(value: i32) -> Option<SupplyDeficit> {
    if value >= 0 && value <= 100 {
        Some(SupplyDeficit((100 - value) as u32))
    } else {
        None
    }
}

/// Combine phase, source, and ruins contributions without a disruption cap.
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures ({
    let sum = phase.amount() + source.amount() + ruins as int;
    match result {
        Some(disruption) => disruption as int == sum,
        None => sum > u32::MAX,
    }
}),))]
pub fn source_seed_disruption(
    phase: SupplyDeficit,
    source: SupplyDeficit,
    ruins: u32,
) -> Option<u32> {
    sum_edge_charges(phase.0, source.0, ruins)
}

/// Apply a hub contribution to the already resolved upstream disruption.
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures ({
    let sum = upstream as int + hub.amount();
    match result {
        Some(disruption) => disruption as int == sum,
        None => sum > u32::MAX,
    }
}),))]
pub fn hub_seed_disruption(upstream: u32, hub: SupplyDeficit) -> Option<u32> {
    add_traffic_disruption(upstream, hub.0)
}

/// Read the configured range by one-based truck count.
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    match result {
        Some(range) => 1 <= trucks <= 5 && range == ranges@[trucks as int - 1],
        None => trucks == 0 || trucks > 5,
    },
))]
pub fn hub_range(trucks: u32, ranges: &[u32; 5]) -> Option<u32> {
    if trucks == 0 || trucks > 5 {
        return None;
    }
    Some(ranges[(trucks - 1) as usize])
}

/// Add an upstream truck penalty or the two rail-edge contributions.
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    match result {
        Some(disruption) => disruption as int == base as int + contribution as int,
        None => base as int + contribution as int > u32::MAX,
    },
))]
pub fn add_traffic_disruption(base: u32, contribution: u32) -> Option<u32> {
    base.checked_add(contribution)
}

/// Count one additional road hop, including when starting at a rail distance.
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    match result {
        Some(next) => next as int == distance as int + 1,
        None => distance == u32::MAX,
    },
))]
pub fn next_road_distance(distance: u32) -> Option<u32> {
    distance.checked_add(1)
}

/// Advance a bounded distance, leaving labels at the limit terminal.
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    match result {
        Some(next) => distance < limit && next as int == distance as int + 1 && next <= limit,
        None => distance >= limit,
    },
))]
pub fn next_bounded_distance(distance: u32, limit: u32) -> Option<u32> {
    if distance < limit {
        Some(distance + 1)
    } else {
        None
    }
}

/// Merge contributions coordinatewise. Each component can come from a different route.
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    result == road_min(current, incoming),
))]
pub fn merge_road_metrics(current: (u32, u32), incoming: (u32, u32)) -> (u32, u32) {
    let (disruption, distance) = current;
    let (new_disruption, new_distance) = incoming;
    (
        if disruption <= new_disruption {
            disruption
        } else {
            new_disruption
        },
        if distance <= new_distance {
            distance
        } else {
            new_distance
        },
    )
}
