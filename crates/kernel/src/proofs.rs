//! Composition properties of the verified numerical operations.
use crate::supply::AdvanceOutcome;
use crate::{endpoints, index, neighbor, raster_edge, supply as supply_arithmetic};
use vstd::prelude::*;

use vstd::arithmetic::div_mod::{lemma_fundamental_div_mod, lemma_fundamental_div_mod_converse};

verus! {
fn check_symmetry(a: u32, b: u32) {
    let forward = endpoints::ordered(a, b);
    let reverse = endpoints::ordered(b, a);
    assert(forward == reverse);
}

fn index_round_trip(i: usize, h: usize)
    requires h > 0,
{
    let Some((u, v)) = index::decode(i, h) else {
        assert(false);
        return;
    };
    proof { lemma_fundamental_div_mod(i as int, h as int); }
    let back = index::encode(u, v, h);
    assert(back == Some(i));
}

fn accepted_grid_ids(w: usize, h: usize, limit: usize, u: usize, v: usize)
    requires u < w, v < h,
{
    if let Some(count) = index::cell_count(w, h, limit) {
        assert(u as int * h as int + (v as int) < w as int * h as int) by(nonlinear_arith)
            requires u < w, v < h;
        let id = index::encode(u, v, h);
        assert(id matches Some(i) && i < count && i <= u32::MAX);
    }
}

fn coordinate_round_trip(u: usize, v: usize, h: usize)
    requires v < h, u as int * h as int + v as int <= usize::MAX as int,
{
    match index::encode(u, v, h) {
        Some(i) => {
            proof { lemma_fundamental_div_mod_converse(i as int, h as int, u as int, v as int); }
            let back = index::decode(i, h);
            assert(back == Some((u, v)));
        },
        None => { assert(false); },
    }
}

fn neighbor_round_trip(u: usize, v: usize, w: usize, h: usize, s: usize)
    requires u < w, v < h, s < 6,
{
    if let Some((x, y)) = neighbor::step(u, v, w, h, s) {
        assert((x, y) != (u, v));
        let opposite = (s + 3) % 6;
        let back = neighbor::step(x, y, w, h, opposite);
        assert(back == Some((u, v)));
    }
}

fn distinct_neighbors(u: usize, v: usize, w: usize, h: usize, a: usize, b: usize)
    requires u < w, v < h, a < 6, b < 6, a != b,
{
    if let Some(first) = neighbor::step(u, v, w, h, a) {
        if let Some(second) = neighbor::step(u, v, w, h, b) {
            assert(first != second);
        }
    }
}

fn raster_edge_round_trip(u: usize, v: usize, w: usize, h: usize, side: usize)
    requires u < w, v < h, side < 6,
{
    if let Some((x, y)) = neighbor::step(u, v, w, h, side) {
        let key = raster_edge::encode(u, v, w, h, side);
        let reverse = raster_edge::encode(x, y, w, h, (side + 3) % 6);
        assert(key == reverse);
        if let Some((a, b, slot)) = key {
            let pair = raster_edge::decode(a, b, w, h, slot);
            assert(pair == Some(((u, v), (x, y))) || pair == Some(((x, y), (u, v))));
        }
    }
}

fn supply_step_conserves_movement(
    input: supply_arithmetic::LabelValues,
    cost: Option<u32>,
    disruption: u32,
) {
    if let AdvanceOutcome::Advanced(next) = supply_arithmetic::advance(input, cost, disruption) {
        assert(next.remaining as int + next.distance as int
            == input.remaining as int + input.distance as int);
        assert(next.disruption <= 100);
    }
}

fn disruption_cap_preserves_order(first: u32, second: u32, added: u32)
    requires first <= second,
{
    let lower = supply_arithmetic::capped_disruption(first, added);
    let upper = supply_arithmetic::capped_disruption(second, added);
    assert(lower <= upper);
}

fn advance_dominating_pair(
    preferred: supply_arithmetic::LabelValues,
    other: supply_arithmetic::LabelValues,
    cost: Option<u32>,
    disruption: u32,
) -> (result: Option<(supply_arithmetic::LabelValues, supply_arithmetic::LabelValues)>)
    requires
        supply_arithmetic::field_dominates(preferred, other),
        other.remaining > 0,
        preferred.distance as int + preferred.remaining as int <= u32::MAX,
        preferred.route_length < u32::MAX,
    ensures
        ({
            let (minimum, spent) = match cost {
                Some(points) => (points, points),
                None => (3, other.remaining),
            };
            match result {
                None => other.remaining < minimum
                    || other.distance as int + spent as int > u32::MAX
                    || other.route_length == u32::MAX,
                Some((preferred_next, other_next)) =>
                    supply_arithmetic::field_dominates(preferred_next, other_next)
                    && preferred_next.distance as int + preferred_next.remaining as int
                        == preferred.distance as int + preferred.remaining as int
                    && preferred_next.route_length as int == preferred.route_length as int + 1,
            }
        }),
{
    let AdvanceOutcome::Advanced(other_next) = supply_arithmetic::advance(other, cost, disruption) else {
        return None;
    };
    match supply_arithmetic::advance(preferred, cost, disruption) {
        AdvanceOutcome::Advanced(preferred_next) => Some((preferred_next, other_next)),
        _ => {
            assert(false);
            None
        },
    }
}

// The slice holds the same sequence of resolved edge costs for both labels.
fn field_dominance_survives_path(
    mut preferred: supply_arithmetic::LabelValues,
    mut other: supply_arithmetic::LabelValues,
    steps: &[(Option<u32>, u32)],
)
    requires
        supply_arithmetic::field_dominates(preferred, other),
        preferred.distance as int + preferred.remaining as int <= u32::MAX,
        preferred.route_length as int + steps.len() as int <= u32::MAX,
{
    let mut index = 0;
    while index < steps.len()
        invariant
            index <= steps.len(),
            supply_arithmetic::field_dominates(preferred, other),
            preferred.distance as int + preferred.remaining as int <= u32::MAX,
            preferred.route_length as int + (steps.len() as int - index as int) <= u32::MAX,
        decreases steps.len() - index,
    {
        if other.remaining == 0 {
            return;
        }
        let (cost, disruption) = steps[index];
        let Some((preferred_next, other_next)) = advance_dominating_pair(
            preferred, other, cost, disruption,
        ) else {
            return;
        };
        preferred = preferred_next;
        other = other_next;
        index += 1;
    }
    assert(preferred.disruption < other.disruption
        || (preferred.disruption == other.disruption && preferred.distance >= other.distance));
}

fn dropping_distance_can_change_field_ranking() {
    let nearer = supply_arithmetic::LabelValues {
        remaining: 5, disruption: 0, distance: 1, route_length: 1,
    };
    let farther = supply_arithmetic::LabelValues {
        remaining: 4, disruption: 1, distance: 9, route_length: 1,
    };
    let near_next = supply_arithmetic::advance(nearer, Some(1), 100);
    let far_next = supply_arithmetic::advance(farther, Some(1), 100);
    assert(near_next matches AdvanceOutcome::Advanced(near) && far_next matches AdvanceOutcome::Advanced(far)
        && near.disruption == far.disruption && near.distance < far.distance);
}

}
