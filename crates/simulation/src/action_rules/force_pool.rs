//! HQ force pools: delay zero is spendable in both phases.
use super::deployment::{Purchase, decode, take_stock};
use crate::{
    GameState, RecoveryLoss, RecoveryQueue, RuleRejection as Reject, SimulationError as Error,
    StoreItem, StoreOffer,
    rules::ProposedAction,
    session::IssuedCommand,
    transition::{Change, StatePatch as Patch},
};
use std::{num::NonZeroU32, sync::Arc};
use uoc_domain::*;

/// HQ.apply_supply calls ForcePool.move(-1) only in supply range
/// (entities/hq.py:238-242, force_pool.py:472-474). Preserve row order
/// when the delay-one stock joins rows already available at delay zero.
pub(super) fn advance_supplied(resources: &mut crate::BattleResources, id: HqId) -> bool {
    let Some(inputs) = resources.orders.inputs.as_mut() else {
        return false;
    };
    if !inputs
        .pools
        .get(&id)
        .is_some_and(|pool| pool.keys().any(|&delay| delay > 0))
    {
        return false;
    }
    let Some(pool) = Arc::make_mut(inputs).pools.get_mut(&id) else {
        return false;
    };
    for (delay, rows) in std::mem::take(pool) {
        pool.entry(delay.saturating_sub(1))
            .or_default()
            .extend(rows);
    }
    true
}

pub(super) fn exchange(
    s: &GameState,
    c: &IssuedCommand,
    h: HqId,
    id: UnitId,
    fp: &ForcePoolIdentifier,
) -> Result<ProposedAction, Error> {
    let missing = || Error::MissingActionInputs(c.action().kind());
    let request = decode(fp).ok_or(Reject::InvalidForcePoolIdentifier)?;
    let u = super::living_unit(s, id)?;
    let debit = super::orders::authorize(s, c, h, &[u.at.ok_or(Reject::UnitIneligible)?])?;
    if u.hq != Some(h) || u.faction != s.turn().active_faction || !u.fully_supplied() {
        return Err(Reject::UnitIneligible.into());
    }
    let catalog = s.store_catalog.as_ref().ok_or_else(missing)?;
    let terms = catalog.units.get(&id).ok_or_else(missing)?;
    let deployment = s.turn().phase_kind == PhaseKind::Deployment;
    let deploy = c.action().kind() == ActionKind::Deploy;
    let mut resources = s.battle_resources().clone();
    let data = Arc::make_mut(resources.orders.inputs.as_mut().ok_or_else(missing)?);
    let delay = if deploy || deployment {
        0
    } else if !matches!(u.action_points, 2 | 3)
        || u.move_points < i32::from(*data.movement.get(&id).ok_or_else(missing)?)
    {
        2
    } else {
        1
    };
    let rows = data
        .pools
        .get_mut(&h)
        .ok_or_else(missing)?
        .entry(delay)
        .or_default();
    let mut next = u.clone();
    let mut queue = match &u.recovery_queue {
        Some(q) => q.clone(),
        None if u.specialists.iter().any(|sp| !sp.active) => return Err(missing()),
        None => RecoveryQueue {
            inactive: vec![
                RecoveryLoss::Step;
                usize::try_from(u.suppressed_steps)
                    .map_err(|_| Error::InvalidPatch("negative strength"))?
            ],
            tow_blocked: Default::default(),
        },
    };
    let mut exchange =
        |item: StoreItem, nation: &NationalityCode, quantity: NonZeroU32| -> Result<(), Error> {
            if deploy {
                take_stock(rows, terms, item, quantity.get())?;
            } else {
                rows.push(StoreOffer {
                    item,
                    nationality: nation.clone(),
                    quantity,
                    price: 0,
                });
            }
            Ok(())
        };
    if deploy && u.supplied_by != 0 {
        return Err(Reject::UnitIneligible.into());
    }
    match request {
        Purchase::Step => {
            if deploy {
                if i64::from(u.active_steps) + i64::from(u.suppressed_steps)
                    >= i64::from(terms.max_steps.get())
                {
                    return Err(Reject::UnitIneligible.into());
                }
                let count = if deployment {
                    &mut next.active_steps
                } else {
                    queue.inactive.push(RecoveryLoss::Step);
                    &mut next.suppressed_steps
                };
                *count = count
                    .checked_add(1)
                    .ok_or(Error::InvalidPatch("strength overflow"))?;
                if next.experience >= 100 {
                    next.experience =
                        (next.experience - i32::from(catalog.standard_xp_loss)).max(100);
                }
            } else {
                if u.active_steps <= 0
                    || u.experience < 100
                    || (u.active_steps == 1 && u.suppressed_steps == 0 && !u.specialists.is_empty())
                {
                    return Err(Reject::UnitIneligible.into());
                }
                next.active_steps -= 1;
            }
            exchange(StoreItem::Step, &terms.nationality, NonZeroU32::MIN)?;
            if let Some((tag, q)) = &terms.equipment {
                exchange(StoreItem::Equipment(tag.clone()), &terms.nationality, *q)?;
            }
        }
        Purchase::Specialist(tag) => {
            let (faction, nation) = catalog
                .specialists
                .get(tag)
                .ok_or(Reject::InvalidForcePoolIdentifier)?;
            if deploy {
                if *faction != u.faction
                    || (*nation != terms.nationality && Some(nation) != terms.parent.as_ref())
                    || u.specialists.len() >= terms.max_specialists as usize
                {
                    return Err(Reject::UnitIneligible.into());
                }
                if !deployment {
                    queue
                        .inactive
                        .push(RecoveryLoss::Specialist(next.specialists.len()));
                }
                next.specialists.push(crate::SpecialistState {
                    type_tag: tag.into(),
                    active: deployment,
                    captured: false,
                });
            } else {
                let slot = next
                    .specialists
                    .iter()
                    .position(|sp| sp.active && sp.type_tag == tag)
                    .ok_or(Reject::UnitIneligible)?;
                next.specialists.remove(slot);
                for loss in &mut queue.inactive {
                    if let RecoveryLoss::Specialist(i) = loss
                        && *i > slot
                    {
                        *i -= 1;
                    }
                }
                queue.tow_blocked = queue
                    .tow_blocked
                    .into_iter()
                    .filter(|i| *i != slot)
                    .map(|i| if i > slot { i - 1 } else { i })
                    .collect();
            }
            exchange(StoreItem::Specialist(tag.into()), nation, NonZeroU32::MIN)?;
        }
    }
    if deployment {
        let suppressed = usize::try_from(next.suppressed_steps)
            .map_err(|_| Error::InvalidPatch("negative strength"))?;
        super::unit_supply::rebuild_losses(&mut next, suppressed, queue.tow_blocked);
    } else {
        next.recovery_queue = Some(queue);
    }
    let mut events = vec![DomainEvent::HqChanged { hq: h }];
    let removed = next.active_steps == 0 && next.suppressed_steps == 0;
    if removed {
        if let Some(deck) = resources.cards.as_mut()
            && let Some(slot) = deck
                .deck
                .iter()
                .find_map(|(slot, card)| (card.unit == Some(id)).then_some(*slot))
        {
            deck.deck.remove(&slot);
            events.push(DomainEvent::CardDeckChanged);
        }
        resources.orders.defenses.remove(&id);
        resources.orders.entrenched.remove(&id);
        resources.orders.dumps.remove(&id);
    }
    let mut patches: Vec<_> = debit.into_iter().collect();
    patches.push(Patch::Unit {
        id,
        value: Change {
            before: Some(u.clone()),
            after: (!removed).then_some(next),
        },
    });
    patches.push(Patch::BattleResources(Change {
        before: s.battle_resources().clone(),
        after: resources,
    }));
    super::propose_patches(s, patches, events)
}

#[cfg(test)]
mod delay_tests {
    use super::*;
    use crate::transition::{StateDelta, apply_delta, undo_delta};

    fn row(name: &str) -> StoreOffer {
        StoreOffer {
            item: StoreItem::Step,
            nationality: NationalityCode(name.into()),
            quantity: NonZeroU32::MIN,
            price: 0,
        }
    }

    #[test]
    fn supplied_pool_advances_once_and_undo_preserves_prior_rewards() {
        let mut state =
            crate::bootstrap::state_from_scenario(&uoc_scenario::fixtures::synthetic_duel())
                .unwrap();
        let hq = HqId(1);
        let other = HqId(2);
        let mut orders = crate::OrderInputs::default();
        orders.pools.insert(
            hq,
            [
                (0, vec![row("ready")]),
                (1, vec![row("a"), row("b")]),
                (2, vec![row("later")]),
            ]
            .into(),
        );
        orders.pools.insert(other, [(1, vec![row("other")])].into());
        state.battle_resources.orders.inputs = Some(Arc::new(orders));
        let original = state.clone();
        let mut rewarded = state.battle_resources.clone();
        rewarded.command_bonus.insert(FactionId(1), 1);
        let mut advanced = rewarded.clone();
        assert!(advance_supplied(&mut advanced, hq));
        let delta = StateDelta {
            before_revision: 0,
            after_revision: 1,
            patches: vec![
                Patch::BattleResources(Change {
                    before: state.battle_resources.clone(),
                    after: rewarded.clone(),
                }),
                Patch::BattleResources(Change {
                    before: rewarded,
                    after: advanced,
                }),
            ],
        };
        apply_delta(&mut state, &delta).unwrap();
        let pools = &state.battle_resources.orders.inputs.as_ref().unwrap().pools;
        assert_eq!(pools[&hq][&0], vec![row("ready"), row("a"), row("b")]);
        assert_eq!(pools[&hq][&1], vec![row("later")]);
        assert!(!pools[&hq].contains_key(&2));
        assert_eq!(pools[&other][&1], vec![row("other")]);
        assert_eq!(state.battle_resources.command_bonus[&FactionId(1)], 1);
        undo_delta(&mut state, &delta).unwrap();
        assert_eq!(state, original);
    }

    #[test]
    fn absent_and_ready_only_pools_are_unchanged() {
        let mut resources = crate::BattleResources::default();
        let id = HqId(1);
        assert!(!advance_supplied(&mut resources, id));
        let mut orders = crate::OrderInputs::default();
        orders.pools.insert(id, [(0, vec![row("ready")])].into());
        resources.orders.inputs = Some(Arc::new(orders));
        let before = resources.clone();
        assert!(!advance_supplied(&mut resources, HqId(2)));
        assert!(!advance_supplied(&mut resources, id));
        assert_eq!(resources, before);
    }
}
