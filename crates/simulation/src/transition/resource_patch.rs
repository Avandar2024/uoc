//! Typed, reversible edits to a single resource. No access to GameState here.
//! A failed primitive leaves its target unchanged: the transaction can therefore
//! roll back completed edits without compensating a partially applied one.
use crate::SimulationError;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Change<T> {
    pub before: T,
    pub after: T,
}

impl<T> Change<T> {
    fn sides(&self, forward: bool) -> (&T, &T) {
        if forward {
            (&self.before, &self.after)
        } else {
            (&self.after, &self.before)
        }
    }
}
impl<T: PartialEq + Clone> Change<T> {
    pub(super) fn replace(
        &self,
        target: &mut T,
        forward: bool,
        mismatch: &'static str,
    ) -> Result<(), SimulationError> {
        let (expected, next) = self.sides(forward);
        if target != expected {
            return Err(SimulationError::InvalidPatch(mismatch));
        }
        target.clone_from(next);
        Ok(())
    }
}
impl<V: PartialEq + Clone> Change<Option<V>> {
    pub(super) fn entry<K: Ord + Copy>(
        &self,
        map: &mut BTreeMap<K, V>,
        key: K,
        forward: bool,
    ) -> Result<(), SimulationError> {
        let (expected, next) = self.sides(forward);
        if map.get(&key) != expected.as_ref() {
            return Err(SimulationError::InvalidPatch("old value mismatch"));
        }
        match next {
            Some(v) => {
                map.insert(key, v.clone());
            }
            None => {
                map.remove(&key);
            }
        }
        Ok(())
    }
}
impl Change<bool> {
    pub(super) fn membership<K: Ord + Copy>(
        &self,
        set: &mut BTreeSet<K>,
        key: K,
        forward: bool,
    ) -> Result<(), SimulationError> {
        let (expected, next) = self.sides(forward);
        // For a flip, insert/remove returns true exactly when the precondition
        // held. On mismatch the key was already in the requested state, so the
        // operation did not mutate the set. A no-op patch must still validate.
        let matched = match (*expected, *next) {
            (false, true) => set.insert(key),
            (true, false) => set.remove(&key),
            (was, _) => set.contains(&key) == was,
        };
        if matched {
            Ok(())
        } else {
            Err(SimulationError::InvalidPatch("set membership mismatch"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn membership_validates_flips_and_noops_in_both_directions() {
        for before in [false, true] {
            for after in [false, true] {
                for forward in [false, true] {
                    for present in [false, true] {
                        let mut set = BTreeSet::from([2]);
                        if present {
                            set.insert(1);
                        }
                        let (expected, next) = if forward {
                            (before, after)
                        } else {
                            (after, before)
                        };
                        let result = Change { before, after }.membership(&mut set, 1, forward);
                        assert_eq!(
                            result,
                            if present == expected {
                                Ok(())
                            } else {
                                Err(SimulationError::InvalidPatch("set membership mismatch"))
                            }
                        );
                        assert_eq!(
                            set.contains(&1),
                            if present == expected { next } else { present }
                        );
                        assert!(set.contains(&2));
                    }
                }
            }
        }
    }
}
