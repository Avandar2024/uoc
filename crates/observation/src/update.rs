//! Differences between two already filtered views. No simulation events or authority IDs.
use crate::*;
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObservationUpdate {
    pub viewer: FactionId,
    pub base_revision: u64,
    pub revision: u64,
    pub upserts: VisibleParts,
    pub retired_own: Vec<UnitId>,
    pub retired_contacts: Vec<UnitId>,
    pub retired_hqs: Vec<HqId>,
    pub retired_objectives: Vec<ObjectiveId>,
    pub concealed_hexes: BTreeSet<HexId>,
    pub retired_intel: BTreeSet<HexId>,
}

// Canonical order lets the common single-change case use a linear merge.
fn ordered<T, K: Ord>(
    rows: &mut [T],
    key: impl Fn(&T) -> K,
    kind: &'static str,
) -> ObservationResult<()> {
    rows.sort_unstable_by_key(&key);
    if rows.windows(2).any(|w| key(&w[0]) == key(&w[1])) {
        return Err(ObservationDataError::DuplicateObject { kind });
    }
    Ok(())
}

fn changes<T: Clone + Eq, K: Ord>(old: &[T], new: &[T], key: impl Fn(&T) -> K) -> (Vec<T>, Vec<K>) {
    let mut upserts = Vec::new();
    let mut retired = Vec::new();
    let mut prior = old.iter().peekable();
    for item in new {
        while let Some(gone) = prior.next_if(|p| key(p) < key(item)) {
            retired.push(key(gone));
        }
        if prior.next_if(|p| key(p) == key(item)) != Some(item) {
            upserts.push(item.clone());
        }
    }
    retired.extend(prior.map(key));
    (upserts, retired)
}

/// Validated, canonical presentation input. The AI's original ordering is untouched.
#[derive(Debug, PartialEq, Eq)]
pub struct OrderedObservation(PlayerObservation);
impl OrderedObservation {
    pub fn new(mut view: PlayerObservation) -> ObservationResult<Self> {
        ordered(&mut view.own_units, |u| u.id, "own unit")?;
        ordered(&mut view.enemy_contacts, |u| u.id, "enemy contact")?;
        ordered(&mut view.visible_hqs, |h| h.id, "headquarters")?;
        ordered(&mut view.visible_objectives, |o| o.id, "objective")?;
        let mut own = view.own_units.iter().peekable();
        for contact in &view.enemy_contacts {
            while own.next_if(|u| u.id < contact.id).is_some() {}
            if own.peek().is_some_and(|u| u.id == contact.id) {
                return Err(ObservationDataError::DuplicateObject { kind: "unit" });
            }
        }
        Ok(Self(view))
    }
    pub fn view(&self) -> &PlayerObservation {
        &self.0
    }
    pub fn update_to(&self, next: &Self) -> ObservationResult<ObservationUpdate> {
        let (a, b) = (&self.0, &next.0);
        if a.viewer != b.viewer || a.state_revision.checked_add(1) != Some(b.state_revision) {
            return Err(ObservationDataError::InvalidVisibleData {
                reason: "nonconsecutive observation scope",
            });
        }
        let (own_units, retired_own) = changes(&a.own_units, &b.own_units, |u| u.id);
        let (enemy_contacts, retired_contacts) =
            changes(&a.enemy_contacts, &b.enemy_contacts, |u| u.id);
        let (visible_hqs, retired_hqs) = changes(&a.visible_hqs, &b.visible_hqs, |h| h.id);
        let (visible_objectives, retired_objectives) =
            changes(&a.visible_objectives, &b.visible_objectives, |o| o.id);
        Ok(ObservationUpdate {
            viewer: a.viewer,
            base_revision: a.state_revision,
            revision: b.state_revision,
            upserts: VisibleParts {
                own_units,
                enemy_contacts,
                visible_hqs,
                visible_objectives,
                visible_hexes: &b.visible_hexes - &a.visible_hexes,
                intel_markers: &b.intel_markers - &a.intel_markers,
            },
            retired_own,
            retired_contacts,
            retired_hqs,
            retired_objectives,
            concealed_hexes: &a.visible_hexes - &b.visible_hexes,
            retired_intel: &a.intel_markers - &b.intel_markers,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn view(f: u32, r: u64, p: VisibleParts) -> OrderedObservation {
        OrderedObservation::new(PlayerObservation::from_filtered_parts(FactionId(f), r, p)).unwrap()
    }
    #[test]
    fn filtered_changes_include_mask_intel_and_retirements_without_destinations() {
        let contact = |id| EnemyContact {
            id: UnitId(id),
            last_seen_at: HexId(id),
        };
        let parts = VisibleParts {
            visible_hexes: [HexId(1), HexId(3)].into(),
            intel_markers: [HexId(2)].into(),
            enemy_contacts: vec![contact(3), contact(1)],
            visible_objectives: vec![VisibleObjective {
                id: ObjectiveId(5),
                at: Some(HexId(1)),
            }],
            ..Default::default()
        };
        let next = VisibleParts {
            visible_hexes: [HexId(2), HexId(3)].into(),
            intel_markers: [HexId(4)].into(),
            enemy_contacts: vec![contact(2), contact(3)],
            visible_hqs: vec![VisibleHq {
                id: HqId(6),
                at: Some(HexId(3)),
            }],
            ..Default::default()
        };
        let a = view(1, 5, parts);
        let b = view(1, 6, next.clone());
        let u = a.update_to(&b).unwrap();
        assert_eq!(u.retired_contacts, [UnitId(1)]);
        assert_eq!(u.retired_objectives, [ObjectiveId(5)]);
        assert_eq!(u.upserts.visible_hqs, next.visible_hqs);
        assert_eq!(u.upserts.enemy_contacts, [contact(2)]);
        assert_eq!(u.concealed_hexes, [HexId(1)].into());
        assert_eq!(u.retired_intel, [HexId(2)].into());
        assert_eq!(u.upserts.visible_hexes, [HexId(2)].into());
        assert_eq!(u.upserts.intel_markers, [HexId(4)].into());
        assert!(a.update_to(&view(2, 6, next.clone())).is_err());
        assert!(a.update_to(&view(1, 7, next.clone())).is_err());
        assert!(b.update_to(&a).is_err());
        let unchanged = b.update_to(&view(1, 7, next)).unwrap();
        assert_eq!(unchanged.upserts, VisibleParts::default());
        assert!(unchanged.retired_contacts.is_empty());
    }
}
