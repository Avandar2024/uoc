#![cfg(feature = "incremental-dataflow")]

use differential_dataflow::input::Input;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Clone, Copy)]
enum Update {
    Insert(u64),
    Remove(u64),
}

fn run_history(history: &[(u64, &[Update])]) -> Vec<BTreeMap<u64, isize>> {
    let history: Vec<_> = history
        .iter()
        .map(|(revision, updates)| (*revision, updates.to_vec()))
        .collect();
    timely::execute_directly(move |worker| {
        let changes = Rc::new(RefCell::new(Vec::new()));
        let output = Rc::clone(&changes);
        let (mut input, probe) = worker.dataflow(|scope| {
            let (input, records) = scope.new_collection::<u64, isize>();
            let (probe, _) = records
                .count()
                .inspect(move |change| output.borrow_mut().push(*change))
                .probe();
            (input, probe)
        });

        let mut observed = BTreeMap::<(u64, isize), isize>::new();
        let mut snapshots = Vec::new();
        for (revision, updates) in history {
            for update in updates {
                match update {
                    Update::Insert(key) => input.insert(key),
                    Update::Remove(key) => input.remove(key),
                }
            }
            // The frontier is the barrier: no result is read before all updates
            // at the prior logical time have reached the output.
            input.advance_to(revision);
            input.flush();
            while probe.less_than(input.time()) {
                worker.step();
            }
            for ((key, count), _, diff) in changes.borrow_mut().drain(..) {
                *observed.entry((key, count)).or_default() += diff;
            }
            observed.retain(|_, diff| *diff != 0);
            let mut snapshot = BTreeMap::new();
            for (&(key, count), &multiplicity) in &observed {
                assert_eq!(multiplicity, 1);
                assert!(snapshot.insert(key, count).is_none());
            }
            snapshots.push(snapshot);
        }
        snapshots
    })
}

#[test]
fn incremental_snapshots_match_full_recomputation_and_rebuild() {
    use Update::{Insert, Remove};
    let history: &[(u64, &[Update])] = &[
        (1, &[Insert(7), Insert(7), Insert(9)]),
        (2, &[Remove(7), Insert(4)]),
        (5, &[Remove(7), Remove(9), Insert(4)]),
        (6, &[Remove(4), Remove(4)]),
        (7, &[Insert(9)]),
    ];
    let mut full = BTreeMap::<u64, isize>::new();
    let mut expected = Vec::new();
    for &(_, updates) in history {
        for update in updates {
            match *update {
                Insert(key) => *full.entry(key).or_default() += 1,
                Remove(key) => {
                    let count = full.get_mut(&key).expect("valid synthetic retraction");
                    *count -= 1;
                }
            }
        }
        full.retain(|_, count| *count != 0);
        expected.push(full.clone());
    }
    assert_eq!(run_history(history), expected);
    // Dropping the whole dataflow and replaying inputs must recreate the cache.
    assert_eq!(run_history(history), expected);
}

// Exercise real insertions and retractions across completed logical times.
// These numbers are synthetic and have no game-rule interpretation.
#[test]
fn incremental_counts_track_insertions_and_retractions() {
    timely::execute_directly(|worker| {
        let changes = Rc::new(RefCell::new(Vec::new()));
        let output = Rc::clone(&changes);
        let (mut input, probe) = worker.dataflow(|scope| {
            let (input, records) = scope.new_collection::<u64, isize>();
            let (probe, _) = records
                .count()
                .inspect(move |change| {
                    output.borrow_mut().push(*change);
                })
                .probe();
            (input, probe)
        });

        input.insert(7);
        input.insert(7);
        input.insert(9);
        input.advance_to(1);
        input.flush();
        while probe.less_than(input.time()) {
            worker.step();
        }
        input.remove(7);
        input.advance_to(2);
        input.flush();
        while probe.less_than(input.time()) {
            worker.step();
        }

        let mut counts = BTreeMap::new();
        for &((key, count), _time, diff) in changes.borrow().iter() {
            *counts.entry((key, count)).or_insert(0isize) += diff;
        }
        counts.retain(|_, diff| *diff != 0);
        assert_eq!(counts, BTreeMap::from([((7, 1), 1), ((9, 1), 1)]));
    });
}
