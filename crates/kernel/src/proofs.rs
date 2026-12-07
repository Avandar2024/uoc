//! Composition properties of the verified numerical operations.
use crate::supply::{AdvanceOutcome, LabelValues, PathStepCheck};
use crate::{endpoints, index, neighbor, network, raster_edge, supply as supply_arithmetic};
use vstd::prelude::*;

use vstd::arithmetic::div_mod::{lemma_fundamental_div_mod, lemma_fundamental_div_mod_converse};

verus! {
fn higher_source_value_preserves_representability(
    phase: network::SupplyDeficit,
    low_value: i32,
    high_value: i32,
    ruins: u32,
)
    requires 0 <= low_value <= high_value <= 100,
{
    let Some(lower) = network::supply_deficit(low_value) else {
        assert(false);
        return;
    };
    let Some(higher) = network::supply_deficit(high_value) else {
        assert(false);
        return;
    };
    if let Some(low_seed) = network::source_seed_disruption(phase, lower, ruins) {
        if let Some(high_seed) = network::source_seed_disruption(phase, higher, ruins) {
            assert(high_seed as int + high_value as int == low_seed as int + low_value as int);
            assert(high_seed <= low_seed);
        } else {
            assert(false);
        }
    }
}

fn road_hub_penalty_is_exact(base: u32, truck: u32, hub_value: i32)
    requires 0 <= hub_value <= 100,
{
    let Some(hub) = network::supply_deficit(hub_value) else {
        assert(false);
        return;
    };
    let direct = network::hub_seed_disruption(base, hub);
    let road = match network::add_traffic_disruption(base, truck) {
        Some(upstream) => network::hub_seed_disruption(upstream, hub),
        None => None,
    };
    match road {
        Some(road_seed) => match direct {
            Some(direct_seed) => {
                assert(road_seed as int == direct_seed as int + truck as int);
            },
            None => { assert(false); },
        },
        None => {
            assert(base as int + truck as int + hub.amount() > u32::MAX);
        },
    }
}

fn road_metric_merge_properties(a: (u32, u32), b: (u32, u32), c: (u32, u32)) {
    let ab = network::merge_road_metrics(a, b);
    let ba = network::merge_road_metrics(b, a);
    let aa = network::merge_road_metrics(a, a);
    let bc = network::merge_road_metrics(b, c);
    let left = network::merge_road_metrics(ab, c);
    let right = network::merge_road_metrics(a, bc);
    assert(ab == ba);
    assert(aa == a);
    assert(left == right);
    assert(ab.0 <= a.0 && ab.0 <= b.0 && (ab.0 == a.0 || ab.0 == b.0));
    assert(ab.1 <= a.1 && ab.1 <= b.1 && (ab.1 == a.1 || ab.1 == b.1));
}

fn extending_road_metrics_preserves_the_merge(a: (u32, u32), b: (u32, u32))
    requires a.1 < u32::MAX, b.1 < u32::MAX,
{
    let Some(a_next) = network::next_road_distance(a.1) else {
        assert(false);
        return;
    };
    let Some(b_next) = network::next_road_distance(b.1) else {
        assert(false);
        return;
    };
    let merged = network::merge_road_metrics(a, b);
    let Some(merged_next) = network::next_road_distance(merged.1) else {
        assert(false);
        return;
    };
    let merged_after_step = network::merge_road_metrics((a.0, a_next), (b.0, b_next));
    assert(merged_after_step == (merged.0, merged_next));
}

fn bounded_road_layer_has_a_next_distance(distance: u32, limit: u32)
    requires distance < limit,
{
    let next = network::next_road_distance(distance);
    assert(next matches Some(d) && distance < d <= limit);
}

fn grouped_edge_charges_match_sequential_addition(first: u32, second: u32, third: u32) {
    let grouped = supply_arithmetic::sum_edge_charges(first, second, third);
    let sequential = match first.checked_add(second) {
        Some(prefix) => prefix.checked_add(third),
        None => None,
    };
    assert(grouped == sequential);
}

fn numeric_witness_preserves_path_totals(
    seed: LabelValues,
    hops: &[(Option<u32>, u32, LabelValues)],
) -> (accepted: bool)
    ensures
        accepted && hops.len() > 0 ==> ({
            let last = hops@[hops.len() as int - 1].2;
            last.remaining as int + last.distance as int == seed.remaining as int + seed.distance as int
                && last.route_length as int == seed.route_length as int + hops.len() as int
        }),
{
    let mut before = seed;
    let mut i = 0;
    while i < hops.len()
        invariant
            i <= hops.len(),
            i > 0 ==> before == hops@[i as int - 1].2,
            before.remaining as int + before.distance as int == seed.remaining as int + seed.distance as int,
            before.route_length as int == seed.route_length as int + i as int,
        decreases hops.len() - i,
    {
        let (cost, disruption, claimed) = hops[i];
        match supply_arithmetic::check_path_step(before, cost, disruption, claimed) {
            PathStepCheck::Accepted => {
                before = claimed;
                i += 1;
            },
            _ => return false,
        }
    }
    true
}

fn select_first_best_field_rank(ranks: &[(u32, u32)]) -> (best: usize)
    requires ranks.len() > 0,
    ensures
        best < ranks.len(),
        forall |i: int| 0 <= i < ranks.len() ==> !supply_arithmetic::field_rank_precedes(
            #[trigger] ranks@[i], ranks@[best as int],
        ),
        forall |i: int| 0 <= i < best ==> supply_arithmetic::field_rank_precedes(
            ranks@[best as int], #[trigger] ranks@[i],
        ),
{
    let mut best = 0;
    let mut next = 1;
    while next < ranks.len()
        invariant
            best < next <= ranks.len(),
            forall |i: int| 0 <= i < next ==> !supply_arithmetic::field_rank_precedes(
                #[trigger] ranks@[i], ranks@[best as int],
            ),
            forall |i: int| 0 <= i < best ==> supply_arithmetic::field_rank_precedes(
                ranks@[best as int], #[trigger] ranks@[i],
            ),
        decreases ranks.len() - next,
    {
        if supply_arithmetic::field_rank_prefers(ranks[next], ranks[best]) {
            assert forall |i: int| 0 <= i < next implies supply_arithmetic::field_rank_precedes(
                ranks@[next as int], #[trigger] ranks@[i],
            ) by {
                assert(!supply_arithmetic::field_rank_precedes(ranks@[i], ranks@[best as int]));
            };
            best = next;
        }
        next += 1;
    }
    best
}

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

fn neighbor_column_decode_preserves_direction(from: usize, to: usize, height: usize)
    requires height > 0,
{
    let Some((u, v)) = index::decode(from, height) else {
        assert(false);
        return;
    };
    let Some((x, y)) = index::decode(to, height) else {
        assert(false);
        return;
    };
    let expected = neighbor::direction(u, v, x, y);
    match index::decode_neighbor_columns(from, to, height) {
        Some(pair) => assert(pair == ((u, v), (x, y))),
        None => {
            if let Some(side) = expected {
                assert(neighbor::target(u as int, v as int, side) == (x as int, y as int));
                assert(false);
            }
        },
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

fn batch_matches_neighbor_step(u: usize, v: usize, w: usize, h: usize, side: usize)
    requires u < w, v < h, side < 6,
{
    let batch = neighbor::all_ids(u, v, w, h);
    let single = neighbor::step(u, v, w, h, side);
    match single {
        Some((x, y)) => {
            let expected = index::encode(x, y, h);
            match expected {
                Some(id) if id <= u32::MAX as usize => assert(batch@[side as int] == Some(id as u32)),
                _ => assert(batch@[side as int] == None),
            }
        },
        None => assert(batch@[side as int] == None),
    }
}

fn direction_matches_neighbor_step(u: usize, v: usize, x: usize, y: usize, w: usize, h: usize, s: usize)
    requires u < w, x < w, v < h, y < h, s < 6,
{
    let side = neighbor::direction(u, v, x, y);
    let destination = neighbor::step(u, v, w, h, s);
    assert(neighbor::target(u as int, v as int, s) == (x as int, y as int)
        <==> destination == Some((x, y)));
    assert((side == Some(s)) <==> (destination == Some((x, y))));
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

fn successive_rail_steps(current: u32, distance: u32, first: u32, second: u32)
    requires distance as int + 2 <= u32::MAX,
{
    if let Some((middle, middle_distance)) = supply_arithmetic::advance_rail(current, distance, first) {
        if let Some((result, final_distance)) =
            supply_arithmetic::advance_rail(middle, middle_distance, second)
        {
            let ghost total = current as int + first as int + second as int;
            assert(result as int == if total <= 100 { total } else { 100 });
            assert(final_distance as int == distance as int + 2);
        } else {
            assert(false);
        }
    } else {
        assert(false);
    }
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
    assert(!supply_arithmetic::field_rank_precedes(
        (other.disruption, other.distance), (preferred.disruption, preferred.distance),
    ));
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
