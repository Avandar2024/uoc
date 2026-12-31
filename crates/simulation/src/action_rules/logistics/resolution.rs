//! Ordered hub and inventory settlement. No access to live battle state.
use super::{TruckChange, TruckFacts};
use crate::balance::TRUCKS;
use crate::{RuleRejection, SimulationError, SupplyHubState};
use std::{borrow::Cow, collections::BTreeMap};
use uoc_domain::{ActionKind, FactionId, HexId, PhaseKind, SupplyHubId};
use uoc_logistics::trucks::TruckQueue;

pub(super) enum HubOutcome {
    Insert(SupplyHubState),
    Replace {
        before: SupplyHubState,
        after: SupplyHubState,
    },
    Delete(SupplyHubState),
}

impl HubOutcome {
    fn after(&self) -> Option<&SupplyHubState> {
        match self {
            Self::Insert(h) | Self::Replace { after: h, .. } => Some(h),
            Self::Delete(_) => None,
        }
    }

    pub(super) fn into_patch(self) -> super::StatePatch {
        let (id, before, after) = match self {
            Self::Insert(h) => (h.id, None, Some(h)),
            Self::Delete(h) => (h.id, Some(h), None),
            Self::Replace { before, after } => (before.id, Some(before), Some(after)),
        };
        super::StatePatch::SupplyHub {
            id,
            value: super::Change { before, after },
        }
    }
}

// The index names the last write, including tombstones. The log keeps every
// intermediate value for forward patch application and reverse undo.
struct HubStage<'a> {
    base: &'a BTreeMap<SupplyHubId, SupplyHubState>,
    latest: BTreeMap<SupplyHubId, usize>,
    log: Vec<HubOutcome>,
}

impl<'a> HubStage<'a> {
    fn new(base: &'a BTreeMap<SupplyHubId, SupplyHubState>) -> Self {
        Self {
            base,
            latest: BTreeMap::new(),
            log: Vec::new(),
        }
    }

    fn staged(&self, id: SupplyHubId) -> Option<&SupplyHubState> {
        match self.latest.get(&id) {
            Some(&index) => self.log[index].after(),
            None => self.base.get(&id),
        }
    }

    // Merge in descending order so allocation only reads through the highest live key.
    fn live_ids(&self) -> impl Iterator<Item = SupplyHubId> + '_ {
        let mut base = self.base.keys().rev().copied().peekable();
        let mut writes = self.latest.keys().rev().copied().peekable();
        std::iter::from_fn(move || {
            loop {
                let id = base.peek().max(writes.peek()).copied()?;
                base.next_if_eq(&id);
                writes.next_if_eq(&id);
                if self.staged(id).is_some() {
                    return Some(id);
                }
            }
        })
    }

    fn write(
        &mut self,
        id: SupplyHubId,
        after: Option<SupplyHubState>,
    ) -> Result<(), SimulationError> {
        let change = match (self.staged(id), after) {
            (None, Some(h)) => HubOutcome::Insert(h),
            (Some(h), None) => HubOutcome::Delete(h.clone()),
            (Some(h), Some(after)) => HubOutcome::Replace {
                before: h.clone(),
                after,
            },
            (None, None) => return Err(SimulationError::InvalidPatch("missing truck hub")),
        };
        self.latest.insert(id, self.log.len());
        self.log.push(change);
        Ok(())
    }
}

pub(super) struct TruckResolution<'a> {
    pub hubs: Vec<HubOutcome>,
    pub queue: Cow<'a, TruckQueue>,
    pub refund: Option<(usize, u32)>,
}

fn withdrawal_delay(
    phase: PhaseKind,
    hub: &crate::SupplyHubState,
    action: ActionKind,
) -> Result<usize, SimulationError> {
    match phase {
        PhaseKind::Deployment => Ok(0),
        PhaseKind::Playing => hub
            .in_supply
            .map(|supplied| {
                usize::from(if supplied {
                    TRUCKS.supplied_delay
                } else {
                    TRUCKS.isolated_delay
                })
            })
            .ok_or(SimulationError::MissingActionInputs(action)),
        _ => Err(SimulationError::InvalidPhase),
    }
}

// gamelike.py:259–261,652–663 and entities/supply.py:117–125.
// The ID set follows request order, including reuse after removing the maximum.
fn resolve_hub(
    stage: &mut HubStage<'_>,
    actor: FactionId,
    at: HexId,
    hub: Option<&crate::SupplyHubState>,
    change: i32,
) -> Result<(), SimulationError> {
    let hub = hub.and_then(|h| stage.staged(h.id));
    let mut next = match hub {
        Some(h) if (1..=i32::from(TRUCKS.capacity)).contains(&h.trucks) => h.clone(),
        Some(_) => {
            return Err(SimulationError::InvariantViolation {
                reason: "invalid supply hub truck count",
            });
        }
        None => {
            let id = SupplyHubId(
                stage
                    .live_ids()
                    .next()
                    .map_or(0, |id| id.0)
                    .checked_add(1)
                    .ok_or(SimulationError::InvariantViolation {
                        reason: "supply hub id overflow",
                    })?,
            );
            crate::SupplyHubState {
                id,
                at,
                faction: actor,
                trucks: 0,
                value: i32::from(TRUCKS.initial_value),
                in_supply: Some(true),
            }
        }
    };
    let id = next.id;
    // The Python checker only tests the original count. Reject malformed bulk
    // requests outside the entity schema (supply.py:129–138) before patching.
    let count = i64::from(next.trucks) + i64::from(change);
    if count < 0 {
        return Err(RuleRejection::InsufficientResources.into());
    }
    if count > i64::from(TRUCKS.capacity) {
        return Err(RuleRejection::SupplyHubFull.into());
    }
    next.trucks = count as i32;
    stage.write(id, (count != 0).then_some(next))
}

pub(super) fn resolve<'a>(
    facts: TruckFacts<'a>,
    kind: ActionKind,
    changes: &[TruckChange<'_>],
) -> Result<TruckResolution<'a>, SimulationError> {
    let TruckFacts {
        actor,
        phase,
        queue,
        hubs,
    } = facts;
    let mut queue = Cow::Borrowed(queue);
    let mut stage = HubStage::new(hubs);
    let additions: u128 = changes
        .iter()
        .filter(|change| change.amount > 0)
        .map(|change| change.amount as u128)
        .sum();
    let refunds: u128 = changes
        .iter()
        .filter(|change| change.amount < 0)
        .map(|change| u128::from(change.amount.unsigned_abs()))
        .sum();
    let immediate = if phase == PhaseKind::Deployment {
        refunds
    } else {
        0
    };
    if additions > u128::from(queue.available(0)) + immediate {
        return Err(RuleRejection::InsufficientResources.into());
    }

    let mut first_refund: Option<(usize, u32)> = None;
    for &TruckChange { at, hub, amount: n } in changes {
        resolve_hub(&mut stage, actor, at, hub, n)?;
        if n < 0 {
            let delay = withdrawal_delay(phase, hub.ok_or(RuleRejection::NoSupplyHub)?, kind)?;
            if first_refund.is_none_or(|(first, _)| delay < first) {
                first_refund = Some((delay, queue.available(delay)));
            }
            queue.to_mut().add(delay, n.unsigned_abs())?;
        }
    }
    // All refunds precede the single debit (SetTrucks.apply offsets 720–788).
    let debit = u32::try_from(additions).map_err(|_| SimulationError::InvariantViolation {
        reason: "truck debit exceeds queue representation",
    })?;
    let refund = first_refund.map(|(delay, before)| (delay, queue.available(delay) - before));
    if debit != 0 && queue.to_mut().remove(0, debit) != debit {
        return Err(SimulationError::InvariantViolation {
            reason: "validated truck debit exceeds current slot",
        });
    }
    Ok(TruckResolution {
        hubs: stage.log,
        queue,
        refund,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hub(id: u32, supplied: bool) -> SupplyHubState {
        SupplyHubState {
            id: SupplyHubId(id),
            at: HexId(id),
            faction: FactionId(1),
            trucks: 2,
            value: 100,
            in_supply: Some(supplied),
        }
    }

    fn withdraw(hub: &SupplyHubState) -> TruckChange<'_> {
        TruckChange {
            at: hub.at,
            hub: Some(hub),
            amount: -2,
        }
    }

    #[test]
    fn staged_rewrites_keep_each_predecessor_and_undo_exactly() {
        use crate::test_support::round_trip_patches;
        let mut state =
            crate::SimulationSession::from_scenario(&uoc_scenario::fixtures::synthetic_duel())
                .unwrap()
                .state_for_tests()
                .clone();
        state.supply_hubs = (1..=3).map(|i| (SupplyHubId(i), hub(i, true))).collect();
        let id = SupplyHubId(3);
        round_trip_patches(
            &mut state,
            |state| {
                let mut stage = HubStage::new(&state.supply_hubs);
                stage.write(id, None).unwrap();
                assert!(stage.staged(id).is_none());
                assert_eq!(stage.base[&id].at, HexId(3));
                let mut new = hub(3, false);
                new.at = HexId(7);
                stage.write(id, Some(new.clone())).unwrap();
                new.trucks = 4;
                stage.write(id, Some(new)).unwrap();
                stage.write(SupplyHubId(2), None).unwrap();
                stage.write(SupplyHubId(4), Some(hub(4, true))).unwrap();
                assert_eq!(
                    stage.live_ids().collect::<Vec<_>>(),
                    [SupplyHubId(4), id, SupplyHubId(1)]
                );
                stage.log.into_iter().map(HubOutcome::into_patch).collect()
            },
            |state, before| {
                let mut expected = hub(3, false);
                expected.at = HexId(7);
                expected.trucks = 4;
                assert_eq!(state.supply_hubs[&id], expected);
                assert_eq!(
                    state.supply_hubs[&SupplyHubId(1)],
                    before.supply_hubs[&SupplyHubId(1)]
                );
                assert!(!state.supply_hubs.contains_key(&SupplyHubId(2)));
                assert_eq!(state.supply_hubs[&SupplyHubId(4)], hub(4, true));
            },
        );
    }

    #[test]
    fn mixed_refunds_report_only_the_earliest_slot_increase() {
        let hubs = [hub(1, false), hub(2, true), hub(3, true)];
        let facts = TruckFacts {
            actor: FactionId(1),
            phase: PhaseKind::Playing,
            queue: &TruckQueue::from_slots(vec![0, 3, 1]),
            hubs: &hubs.iter().map(|h| (h.id, h.clone())).collect(),
        };
        let changes = hubs.each_ref().map(withdraw);
        let result = resolve(facts, ActionKind::SetTrucks, &changes).unwrap();
        assert_eq!(result.queue.slots(), &[0, 7, 3]);
        assert_eq!(result.refund, Some((1, 4)));
    }

    #[test]
    fn deployment_can_reuse_removed_maximum_id_and_refund_in_one_batch() {
        check_replacement(2, 2);
    }

    proptest::proptest! {
        #[test]
        fn replacement_uses_the_live_maximum(max_id in 2..u32::MAX, trucks in 1..=5) {
            check_replacement(max_id, trucks);
        }
    }

    fn check_replacement(max_id: u32, trucks: i32) {
        let mut old = hub(max_id, false);
        old.at = HexId(2);
        old.trucks = trucks;
        let facts = TruckFacts {
            actor: old.faction,
            phase: PhaseKind::Deployment,
            queue: &TruckQueue::from_slots(vec![0]),
            hubs: &[(SupplyHubId(1), hub(1, true)), (old.id, old.clone())].into(),
        };
        let mut changes = [
            TruckChange {
                at: old.at,
                hub: Some(&old),
                amount: -trucks,
            },
            TruckChange {
                at: HexId(3),
                hub: None,
                amount: trucks,
            },
        ];
        // Deleting first leaves only ID 1. Inserting first still sees max_id.
        for (insert, expected) in [(1, 2), (0, max_id + 1)] {
            let result = resolve(TruckFacts { ..facts }, ActionKind::SetTrucks, &changes).unwrap();
            assert_eq!(result.queue.slots(), &[0]);
            assert_eq!(result.refund, Some((0, trucks as u32)));
            assert_eq!(result.hubs.len(), 2);
            assert!(matches!(&result.hubs[1 - insert], HubOutcome::Delete(h) if h == &old));
            let HubOutcome::Insert(new) = &result.hubs[insert] else {
                panic!("expected insertion")
            };
            assert_eq!(
                (new.id, new.at, new.trucks),
                (SupplyHubId(expected), HexId(3), trucks)
            );
            changes.reverse();
        }
    }
}

#[cfg(test)]
#[test]
#[ignore = "timing only"]
fn truck_staging_benchmark() {
    use std::{hint::black_box, time::Instant};
    for count in [4, 1024] {
        let base: std::collections::BTreeMap<_, _> = (1..=count)
            .map(|i| {
                let id = SupplyHubId(i);
                (
                    id,
                    SupplyHubState {
                        id,
                        at: HexId(i),
                        faction: FactionId(1),
                        trucks: 2,
                        value: 100,
                        in_supply: Some(true),
                    },
                )
            })
            .collect();
        let queue = TruckQueue::from_slots(vec![1, 0, 0]);
        let changes = [TruckChange {
            at: HexId(count + 1),
            hub: None,
            amount: 1,
        }];
        let start = Instant::now();
        for _ in 0..10000 {
            let facts = TruckFacts {
                actor: FactionId(1),
                phase: PhaseKind::Playing,
                queue: &queue,
                hubs: black_box(&base),
            };
            black_box(resolve(facts, ActionKind::DeployTruck, &changes).unwrap());
        }
        eprintln!("staging {count} hubs: {:?}", start.elapsed());
    }
}
