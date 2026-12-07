//! Numerical sufficiency of a dominance-closed supply certificate.
use crate::supply::{
    self, LabelValues, certified_field_precedes, field_dominates, step_label_matches,
};
use vstd::prelude::*;

verus! {

type Record = (u32, LabelValues);
type Arc = (u32, u32, Option<u32>, u32);

spec fn affordable(before: LabelValues, cost: Option<u32>) -> bool {
    before.remaining > 0 && before.remaining >= cost.unwrap_or(3)
}

spec fn legal_step(before: LabelValues, arc: Arc, after: LabelValues) -> bool {
    affordable(before, arc.2)
        && step_label_matches(before, arc.2.unwrap_or(before.remaining), arc.3, after)
}

spec fn covers(retained: Set<Record>, candidate: Record) -> bool {
    exists |representative: Record| #[trigger] retained.contains(representative)
        && representative.0 == candidate.0
        && field_dominates(representative.1, candidate.1)
}

// Closure requires every affordable arc from each representative to have a
// representable successor and a cover. An overflow cannot certify closure.
spec fn closed(retained: Set<Record>, graph: Set<Arc>) -> bool {
    forall |record: Record, arc: Arc|
        #![trigger retained.contains(record), graph.contains(arc)]
        retained.contains(record) && graph.contains(arc)
            && record.0 == arc.0 && affordable(record.1, arc.2)
        ==> exists |next: LabelValues| #[trigger] legal_step(record.1, arc, next)
            && covers(retained, (arc.1, next))
}

proof fn transfer_dominance(
    representative: LabelValues,
    candidate: LabelValues,
    canonical_next: LabelValues,
    candidate_next: LabelValues,
    arc: Arc,
)
    requires
        field_dominates(representative, candidate),
        legal_step(representative, arc, canonical_next),
        legal_step(candidate, arc, candidate_next),
    ensures
        field_dominates(canonical_next, candidate_next),
{
    if arc.2.is_none() {
        assert(canonical_next.remaining == 0 && candidate_next.remaining == 0);
    }
}

proof fn transitive_dominance(a: LabelValues, b: LabelValues, c: LabelValues)
    requires field_dominates(a, b), field_dominates(b, c),
    ensures field_dominates(a, c),
{
}

proof fn close_one_step(
    retained: Set<Record>,
    graph: Set<Arc>,
    candidate: Record,
    next: Record,
    arc: Arc,
)
    requires
        closed(retained, graph),
        covers(retained, candidate),
        graph.contains(arc),
        candidate.0 == arc.0,
        next.0 == arc.1,
        legal_step(candidate.1, arc, next.1),
    ensures covers(retained, next),
{
    let representative = choose |representative: Record|
        #[trigger] retained.contains(representative) && representative.0 == candidate.0
            && field_dominates(representative.1, candidate.1);
    assert(affordable(representative.1, arc.2));
    assert(exists |label: LabelValues| #[trigger] legal_step(representative.1, arc, label)
        && covers(retained, (arc.1, label)));
    let after = choose |label: LabelValues| #[trigger] legal_step(representative.1, arc, label)
        && covers(retained, (arc.1, label));
    transfer_dominance(representative.1, candidate.1, after, next.1, arc);

    let successor = choose |successor: Record|
        #[trigger] retained.contains(successor) && successor.0 == arc.1
            && field_dominates(successor.1, after);
    transitive_dominance(successor.1, after, next.1);
    assert(retained.contains(successor) && successor.0 == next.0
        && field_dominates(successor.1, next.1));
    assert(covers(retained, next));
}

spec fn legal_hop(before: Record, arc: Arc, after: Record, graph: Set<Arc>) -> bool {
    graph.contains(arc) && before.0 == arc.0 && after.0 == arc.1
        && legal_step(before.1, arc, after.1)
}

spec fn walk_to(
    path: Seq<Record>,
    hops: Seq<Arc>,
    goal: Record,
    graph: Set<Arc>,
    seeds: Set<Record>,
) -> bool {
    path.len() == hops.len() + 1 && seeds.contains(path[0]) && path.last() == goal
        && forall |i: int| 0 <= i < hops.len()
            ==> #[trigger] legal_hop(path[i], hops[i], path[i + 1], graph)
}

spec fn reachable(goal: Record, graph: Set<Arc>, seeds: Set<Record>) -> bool {
    exists |path: Seq<Record>, hops: Seq<Arc>| #[trigger] walk_to(path, hops, goal, graph, seeds)
}

spec fn valid_origin(
    records: Seq<Record>,
    origins: Seq<Option<(int, Arc)>>,
    graph: Set<Arc>,
    seeds: Set<Record>,
    i: int,
) -> bool {
    match origins[i] {
        None => seeds.contains(records[i]),
        Some((parent, arc)) => 0 <= parent < i
            && legal_hop(records[parent], arc, records[i], graph),
    }
}

/// Strictly earlier origins establish reachability of every retained label.
proof fn checked_provenance_is_reachable(
    records: Seq<Record>,
    origins: Seq<Option<(int, Arc)>>,
    graph: Set<Arc>,
    seeds: Set<Record>,
    i: int,
)
    requires
        records.len() == origins.len(),
        0 <= i < records.len(),
        forall |n: int| 0 <= n < records.len()
            ==> #[trigger] valid_origin(records, origins, graph, seeds, n),
    ensures reachable(records[i], graph, seeds),
    decreases i,
{
    let goal = records[i];
    assert(valid_origin(records, origins, graph, seeds, i));
    match origins[i] {
        None => {
            let root = seq![goal];
            assert(walk_to(root, Seq::<Arc>::empty(), goal, graph, seeds));
        },
        Some((parent, arc)) => {
            checked_provenance_is_reachable(records, origins, graph, seeds, parent);
            let (prefix, prior_hops) = choose |path: Seq<Record>, hops: Seq<Arc>|
                #[trigger] walk_to(path, hops, records[parent], graph, seeds);
            let path = prefix.push(goal);
            let hops = prior_hops.push(arc);
            assert forall |n: int| 0 <= n < hops.len() implies
                #[trigger] legal_hop(path[n], hops[n], path[n + 1], graph)
            by {
                if n < prior_hops.len() {
                    assert(legal_hop(prefix[n], prior_hops[n], prefix[n + 1], graph));
                } else {
                    assert(path[n] == records[parent]);
                    assert(hops[n] == arc && path[n + 1] == goal);
                }
            };
            assert(walk_to(path, hops, goal, graph, seeds));
        },
    }
}

/// Coverage extends from a covered seed to every finite, representable walk.
proof fn global_result_covers_path(
    retained: Set<Record>,
    graph: Set<Arc>,
    path: Seq<Record>,
    hops: Seq<Arc>,
    end: int,
)
    requires
        closed(retained, graph),
        path.len() == hops.len() + 1,
        0 <= end < path.len(),
        covers(retained, path[0]),
        forall |i: int| 0 <= i < hops.len()
            ==> #[trigger] legal_hop(path[i], hops[i], path[i + 1], graph),
    ensures covers(retained, path[end]),
    decreases end,
{
    if end > 0 {
        let previous = end - 1;
        assert(0 <= previous < hops.len());
        global_result_covers_path(retained, graph, path, hops, previous);
        assert(legal_hop(path[previous], hops[previous], path[previous + 1], graph));
        close_one_step(retained, graph, path[previous], path[end], hops[previous]);
    }
}

spec fn retained_at(retained: Set<Record>, hex: u32) -> bool {
    exists |label: LabelValues| #[trigger] retained.contains((hex, label))
}

spec fn reachable_at(graph: Set<Arc>, seeds: Set<Record>, hex: u32) -> bool {
    exists |label: LabelValues| #[trigger] reachable((hex, label), graph, seeds)
}

/// Join the two halves of a certificate: provenance prevents ghost positions,
/// and seed coverage plus closure prevent missing reachable positions.
proof fn certificate_characterizes_reachable_hexes(
    records: Seq<Record>,
    origins: Seq<Option<(int, Arc)>>,
    retained: Set<Record>,
    graph: Set<Arc>,
    seeds: Set<Record>,
    hex: u32,
)
    requires
        records.len() == origins.len(),
        forall |n: int| 0 <= n < records.len()
            ==> #[trigger] valid_origin(records, origins, graph, seeds, n),
        forall |record: Record| #[trigger] retained.contains(record)
            ==> exists |n: int| 0 <= n < records.len() && #[trigger] records[n] == record,
        forall |seed: Record| #[trigger] seeds.contains(seed) ==> covers(retained, seed),
        closed(retained, graph),
    ensures retained_at(retained, hex) == reachable_at(graph, seeds, hex),
{
    if retained_at(retained, hex) {
        let label = choose |label: LabelValues| #[trigger] retained.contains((hex, label));
        let record = (hex, label);
        assert(retained.contains(record));
        let n = choose |n: int| 0 <= n < records.len() && #[trigger] records[n] == record;
        checked_provenance_is_reachable(records, origins, graph, seeds, n);
        assert(reachable(record, graph, seeds));
        assert(reachable_at(graph, seeds, hex));
    }
    if reachable_at(graph, seeds, hex) {
        let label = choose |label: LabelValues| #[trigger] reachable((hex, label), graph, seeds);
        let record = (hex, label);
        let (path, hops) = choose |path: Seq<Record>, hops: Seq<Arc>|
            #[trigger] walk_to(path, hops, record, graph, seeds);
        assert(seeds.contains(path[0]));
        assert(covers(retained, path[0]));
        global_result_covers_path(retained, graph, path, hops, path.len() - 1);
        let representative = choose |representative: Record|
            #[trigger] retained.contains(representative) && representative.0 == hex
                && field_dominates(representative.1, label);
        assert(retained.contains((hex, representative.1)));
        assert(retained_at(retained, hex));
    }
}

/// A dominating cover transfers the rank bound from a retained field winner.
proof fn covered_label_cannot_outrank_winner(
    candidate: LabelValues,
    cover: LabelValues,
    winner: LabelValues,
)
    requires
        field_dominates(cover, candidate),
        !certified_field_precedes(cover, winner),
    ensures !certified_field_precedes(candidate, winner),
{
}

fn choose_best_retained_label(labels: &[LabelValues]) -> (best: usize)
    requires labels.len() > 0,
    ensures
        best < labels.len(),
        forall |i: int| 0 <= i < labels.len()
            ==> !certified_field_precedes(#[trigger] labels@[i], labels@[best as int]),
{
    let mut best = 0;
    let mut next = 1;
    while next < labels.len()
        invariant
            best < next <= labels.len(),
            forall |i: int| 0 <= i < next
                ==> !certified_field_precedes(#[trigger] labels@[i], labels@[best as int]),
        decreases labels.len() - next,
    {
        if supply::certified_field_prefers(labels[next], labels[best]) {
            assert forall |i: int| 0 <= i < next implies
                !certified_field_precedes(#[trigger] labels@[i], labels@[next as int]) by {
                assert(!certified_field_precedes(labels@[i], labels@[best as int]));
            };
            best = next;
        }
        next += 1;
    }
    best
}

fn resolved_step_connects_to_closure(before: LabelValues, arc: Arc) {
    match supply::advance(before, arc.2, arc.3) {
        supply::AdvanceOutcome::Advanced(after) => {
            if before.remaining > 0 {
                assert(legal_step(before, arc, after));
            }
        },
        supply::AdvanceOutcome::InsufficientMovement => {
            assert(!affordable(before, arc.2));
        },
        supply::AdvanceOutcome::Overflow => {},
    }
}

}
