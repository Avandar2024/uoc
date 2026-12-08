//! Trusted bootstrap adapter for already decoded, indexed specialist records.
use super::SimulationSession;
use crate::{RecoveryLoss, RecoveryQueue, SimulationError, SpecialistState};
use std::collections::{BTreeMap, BTreeSet};
use uoc_domain::UnitId;

/// Legacy unit-local dictionary key, not a dense roster slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SpecialistIndex(pub u32);
impl SimulationSession {
    /// Resolve nullable document indices using the unit type's explicit `max_spec`.
    /// Indexed entries form the initial dictionary in declaration order; repaired
    /// entries follow them, using ascending unoccupied keys in 0..max_spec.
    pub fn with_document_unit_losses(
        self,
        unit: UnitId,
        active_steps: i32,
        max_spec: u32,
        roster: Vec<(Option<SpecialistIndex>, SpecialistState)>,
        inactive: &[Option<SpecialistIndex>],
        tow_sup: &[(UnitId, SpecialistIndex)],
    ) -> Result<Self, SimulationError> {
        let mut indexed = Vec::with_capacity(roster.len());
        let mut missing = Vec::new();
        let mut occupied = BTreeSet::new();
        for (key, spec) in roster {
            match key {
                Some(key) => {
                    occupied.insert(key);
                    indexed.push((key, spec));
                }
                None => missing.push(spec),
            }
        }
        let mut free = (0..max_spec)
            .map(SpecialistIndex)
            .filter(|key| !occupied.contains(key));
        for spec in missing {
            let key = free.next().ok_or_else(|| {
                SimulationError::UnsupportedAction("no free specialist index".into())
            })?;
            indexed.push((key, spec));
        }
        self.with_indexed_unit_losses(unit, active_steps, indexed, inactive, tow_sup)
    }
    /// `inactive` is the inactive queue subsequence in source order (`None` = ordinary step).
    /// `tow_sup` is the battle-wide list. Empty means known empty, never unknown.
    pub fn with_indexed_unit_losses(
        self,
        unit: UnitId,
        active_steps: i32,
        roster: Vec<(SpecialistIndex, SpecialistState)>,
        inactive: &[Option<SpecialistIndex>],
        tow_sup: &[(UnitId, SpecialistIndex)],
    ) -> Result<Self, SimulationError> {
        let mut slots = BTreeMap::new();
        let mut specialists = Vec::with_capacity(roster.len());
        for (key, spec) in roster {
            if slots.insert(key, specialists.len()).is_some() {
                return Err(SimulationError::UnsupportedAction(
                    "duplicate specialist index".into(),
                ));
            }
            specialists.push(spec);
        }
        let slot = |k: &SpecialistIndex| {
            slots.get(k).copied().ok_or_else(|| {
                SimulationError::UnsupportedAction("unresolved specialist index".into())
            })
        };
        let inactive = inactive
            .iter()
            .map(|k| match k {
                Some(k) => slot(k).map(RecoveryLoss::Specialist),
                None => Ok(RecoveryLoss::Step),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let tow_blocked = tow_sup
            .iter()
            .filter(|(id, _)| *id == unit)
            .map(|(_, k)| slot(k))
            .collect::<Result<BTreeSet<_>, _>>()?;
        self.with_unit_losses(
            unit,
            active_steps,
            specialists,
            RecoveryQueue {
                inactive,
                tow_blocked,
            },
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sparse_keys_are_unit_local_and_do_not_reorder_roster_or_queue() {
        let unit = UnitId(1);
        let make =
            || SimulationSession::from_scenario(&uoc_scenario::fixtures::synthetic_duel()).unwrap();
        let key = SpecialistIndex;
        let spec = |name: &str| SpecialistState {
            type_tag: name.into(),
            active: false,
            captured: false,
        };
        let roster = || vec![(key(9), spec("first")), (key(2), spec("second"))];
        // No vacant key below max_spec: don't silently truncate this document row.
        assert!(
            make()
                .with_document_unit_losses(
                    unit,
                    1,
                    1,
                    vec![(None, spec("missing")), (Some(key(0)), spec("reserved"))],
                    &[],
                    &[]
                )
                .is_err_and(
                    |e| e == SimulationError::UnsupportedAction("no free specialist index".into())
                )
        );
        let losses = [Some(key(2)), None, Some(key(9))];
        let tow = [(UnitId(2), key(78)), (unit, key(9)), (unit, key(9))];
        let session = make()
            .with_indexed_unit_losses(unit, 1, roster(), &losses, &tow)
            .unwrap();
        let u = &session.state_for_tests().units[&unit];
        assert_eq!(u.specialists[0].type_tag, "first");
        assert_eq!(
            u.recovery_queue.as_ref().unwrap(),
            &RecoveryQueue {
                inactive: vec![
                    RecoveryLoss::Specialist(1),
                    RecoveryLoss::Step,
                    RecoveryLoss::Specialist(0)
                ],
                tow_blocked: [0].into()
            }
        );
        assert!(
            make()
                .with_indexed_unit_losses(unit, 1, roster(), &losses, &[(unit, key(78))])
                .is_err()
        );
        assert!(
            make()
                .with_indexed_unit_losses(unit, 1, roster(), &[Some(key(78))], &[])
                .is_err()
        );
        assert!(
            make()
                .with_indexed_unit_losses(
                    unit,
                    1,
                    vec![(key(2), spec("a")), (key(2), spec("b"))],
                    &[],
                    &[]
                )
                .is_err()
        );
    }
}
