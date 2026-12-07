//! Nondominated supply labels keyed by typed hex identity.
//!
//! Source: `route_positions_backtrack.py:37-53` and
//! `router_supply.py:96-123`. This is not a faithful legacy route solver:
//! field-aware dominance also preserves distance for the final tie-break.

use crate::supply_label::SupplyLabel;
use std::collections::BTreeMap;
use uoc_domain::HexId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertOutcome {
    Dominated,
    Inserted { removed: usize },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SupplyFrontier {
    labels: BTreeMap<HexId, Vec<SupplyLabel>>,
}

/// Keep the same stable dominance policy for ordinary and witnessed search.
pub(super) fn prune_for_candidate<T>(
    entries: &mut Vec<T>,
    candidate: SupplyLabel,
    label_of: impl Fn(&T) -> SupplyLabel,
) -> Option<usize> {
    if entries
        .iter()
        .any(|entry| label_of(entry).dominates_for_field(candidate))
    {
        return None;
    }
    let before = entries.len();
    entries.retain(|entry| !candidate.dominates_for_field(label_of(entry)));
    Some(before - entries.len())
}

impl SupplyFrontier {
    pub fn at(&self, hex: HexId) -> &[SupplyLabel] {
        self.labels.get(&hex).map_or(&[], Vec::as_slice)
    }

    /// Retains all incomparable candidates and removes all dominated candidates.
    /// A candidate is discarded only if an existing label has at least as much
    /// remaining movement, no more disruption, and at least as much distance.
    /// Equal labels under these criteria retain the first route length.
    pub fn insert(&mut self, hex: HexId, candidate: SupplyLabel) -> InsertOutcome {
        let entries = self.labels.entry(hex).or_default();
        let Some(removed) = prune_for_candidate(entries, candidate, |entry| *entry) else {
            return InsertOutcome::Dominated;
        };
        entries.push(candidate);
        InsertOutcome::Inserted { removed }
    }

    pub fn positions(&self) -> impl Iterator<Item = (HexId, &[SupplyLabel])> {
        self.labels
            .iter()
            .map(|(&hex, labels)| (hex, labels.as_slice()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uoc_numerics::scalar::{Disruption, MovementPoints};

    fn label(remaining: u32, disruption: u32, distance: u32) -> SupplyLabel {
        SupplyLabel {
            remaining: MovementPoints(remaining),
            disruption: Disruption(disruption),
            distance,
            route_length: 1,
        }
    }

    #[test]
    fn keeps_incomparable_labels_and_prunes_dominated_ones() {
        let mut frontier = SupplyFrontier::default();
        let hex = HexId(9);
        assert_eq!(
            frontier.insert(hex, label(5, 6, 1)),
            InsertOutcome::Inserted { removed: 0 }
        );
        assert_eq!(
            frontier.insert(hex, label(3, 2, 2)),
            InsertOutcome::Inserted { removed: 0 }
        );
        assert_eq!(
            frontier.insert(hex, label(2, 7, 0)),
            InsertOutcome::Dominated
        );
        assert_eq!(frontier.at(hex).len(), 2);
        assert_eq!(
            frontier.insert(hex, label(6, 1, 4)),
            InsertOutcome::Inserted { removed: 2 }
        );
        assert_eq!(frontier.at(hex), &[label(6, 1, 4)]);
    }

    #[test]
    fn equal_dominance_keeps_first_and_positions_iterate_in_id_order() {
        let mut frontier = SupplyFrontier::default();
        frontier.insert(HexId(9), label(4, 1, 8));
        assert_eq!(
            frontier.insert(HexId(9), label(4, 1, 2)),
            InsertOutcome::Dominated
        );
        frontier.insert(HexId(2), label(1, 0, 0));
        assert_eq!(frontier.at(HexId(9))[0].distance, 8);
        assert!(frontier.at(HexId(8)).is_empty());
        assert_eq!(
            frontier.positions().map(|(hex, _)| hex).collect::<Vec<_>>(),
            vec![HexId(2), HexId(9)]
        );
    }

    #[test]
    fn distance_tie_break_candidates_are_not_pruned() {
        let mut frontier = SupplyFrontier::default();
        let hex = HexId(1);
        frontier.insert(hex, label(5, 0, 1));
        assert_eq!(
            frontier.insert(hex, label(4, 0, 9)),
            InsertOutcome::Inserted { removed: 0 }
        );
        assert_eq!(frontier.at(hex).len(), 2);
        // A lower disruption can later become equal after capping at 100, so
        // distance must also be preserved when current disruption differs.
        assert_eq!(
            frontier.insert(hex, label(3, 1, 12)),
            InsertOutcome::Inserted { removed: 0 }
        );
    }
}
