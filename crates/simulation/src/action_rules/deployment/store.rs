//! Store eligibility, inventory settlement and reversible purchase effects.
use super::super::{living_unit, orders, propose_patches, unit_supply};
use crate::{
    BattleCardBudget, BattleConferenceStores, GameState,
    RuleRejection::{InsufficientResources, UnitIneligible},
    SimulationError, StoreCatalog, StoreItem, StoreUnitTerms, UnitState,
    rules::ProposedAction,
    transition::{Change, StatePatch},
};
use uoc_domain::*;

pub(super) enum Store {
    Standard,
    Elite,
}

impl Store {
    fn missing(&self) -> SimulationError {
        SimulationError::MissingActionInputs(match self {
            Self::Standard => ActionKind::StoreDeployUnit,
            Self::Elite => ActionKind::EliteStoreDeployUnit,
        })
    }
}

// game.py:854–860 converts every non-specialist identifier to one step.
// The target type, never the caller's string, determines the equipment debit.
pub(in crate::rules::action_rules) enum Purchase<'a> {
    Step,
    Specialist(&'a str),
}

pub(in crate::rules::action_rules) fn decode(fp: &ForcePoolIdentifier) -> Option<Purchase<'_>> {
    let fields: Vec<_> = fp.0.split("__").collect();
    let delay = *fields.get(1)?;
    if delay != "x" && delay.parse::<i32>().is_err() {
        return None;
    }
    match fields.as_slice() {
        ["step", _, n] if !n.is_empty() => Some(Purchase::Step),
        ["eq", _, n, eq] if !n.is_empty() && !eq.is_empty() => Some(Purchase::Step),
        ["step", _, n, eq, q] if !n.is_empty() && !eq.is_empty() && q.parse::<i32>().is_ok() => {
            Some(Purchase::Step)
        }
        ["spec", _, tag] if !tag.is_empty() => Some(Purchase::Specialist(tag)),
        _ => None,
    }
}

// unit.py:107–109, hq.py:466–471. No HQ action level or CP is required.
fn check_elite_range(state: &GameState, unit: &crate::UnitState) -> Result<(), SimulationError> {
    use crate::RuleRejection::UnitIneligible;
    let id = unit.hq.ok_or(UnitIneligible)?;
    let hq = state
        .hqs
        .get(&id)
        .filter(|hq| hq.at.is_some())
        .ok_or(UnitIneligible)?;
    let at = unit.at.ok_or(UnitIneligible)?;
    let in_range = orders::in_area(state, hq, &[at], || {
        SimulationError::MissingActionInputs(ActionKind::EliteStoreDeployUnit)
    })?;
    if !in_range {
        return Err(UnitIneligible.into());
    }
    Ok(())
}

// force_pool.py:193–196, 298–318, 402–467. Price lookup prefers the
// unit's nationality. Physical removal consumes cheapest eligible rows first.
pub(in crate::rules::action_rules) fn take_stock(
    rows: &mut Vec<crate::StoreOffer>,
    terms: &crate::StoreUnitTerms,
    item: crate::StoreItem,
    count: u32,
) -> Result<u64, SimulationError> {
    let mut candidates = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let same = row.item == item
            || (item == StoreItem::Step
                && matches!(&row.item,StoreItem::Equipment(tag) if tag=="infantry"));
        let parent = row.nationality != terms.nationality;
        if same
            && (!parent
                || (item != StoreItem::Step && terms.parent.as_ref() == Some(&row.nationality)))
        {
            candidates.push((row.price, i, parent));
        }
    }
    let price = candidates
        .iter()
        .map(|&(price, _, parent)| (parent, price))
        .min()
        .ok_or(InsufficientResources)?
        .1;
    candidates.sort_unstable();
    let mut remaining = count;
    let mut exhausted = Vec::new();
    for (_, i, _) in candidates {
        let available = rows[i].quantity.get();
        let used = available.min(remaining);
        remaining -= used;
        match std::num::NonZeroU32::new(available - used) {
            Some(q) => rows[i].quantity = q,
            None => exhausted.push(i),
        }
        if remaining == 0 {
            break;
        }
    }
    if remaining != 0 {
        return Err(InsufficientResources.into());
    }
    exhausted.sort_unstable();
    for i in exhausted.into_iter().rev() {
        rows.remove(i);
    }
    price
        .checked_mul(u64::from(count))
        .ok_or(SimulationError::InvariantViolation {
            reason: "store price overflow",
        })
}

struct Settlement {
    cards: BattleCardBudget,
    unit: UnitState,
    debit: i64,
}

pub(super) fn purchase(
    state: &GameState,
    id: UnitId,
    fp: &ForcePoolIdentifier,
    store: Store,
) -> Result<ProposedAction, SimulationError> {
    let missing = || store.missing();
    let request = decode(fp).ok_or(crate::RuleRejection::InvalidForcePoolIdentifier)?;
    if let Purchase::Specialist(tag) = &request {
        let catalog = state.store_catalog.as_ref().ok_or_else(&missing)?;
        if !catalog.specialists.contains_key(*tag) {
            return Err(crate::RuleRejection::InvalidForcePoolIdentifier.into());
        }
    }
    let unit = living_unit(state, id)?;
    if !unit.fully_supplied() {
        return Err(UnitIneligible.into());
    }
    if matches!(store, Store::Elite) {
        check_elite_range(state, unit)?;
    }
    let catalog = state.store_catalog.as_ref().ok_or_else(&missing)?;
    let terms = catalog.units.get(&id).ok_or_else(&missing)?;
    let before = state
        .battle_resources()
        .cards
        .as_ref()
        .ok_or_else(&missing)?;
    let Settlement {
        cards,
        unit: next,
        debit,
    } = settle(
        request,
        store,
        state.turn().phase_kind,
        catalog,
        terms,
        unit,
        before,
    )?;
    propose_patches(
        state,
        vec![
            StatePatch::CardBudget(Change {
                before: before.clone(),
                after: cards,
            }),
            StatePatch::Unit {
                id,
                value: Change {
                    before: Some(unit.clone()),
                    after: Some(next),
                },
            },
        ],
        if debit > 0 {
            vec![DomainEvent::PrestigeChanged]
        } else {
            vec![]
        },
    )
}

/// Resolve against private copies. Stock checks precede the prestige debit.
fn settle(
    request: Purchase<'_>,
    store: Store,
    phase: PhaseKind,
    catalog: &StoreCatalog,
    terms: &StoreUnitTerms,
    unit: &UnitState,
    before: &BattleCardBudget,
) -> Result<Settlement, SimulationError> {
    let missing = || store.missing();
    let elite = matches!(store, Store::Elite);
    let mut cards = before.clone();
    let BattleConferenceStores::Active(fronts) =
        cards.conference_stores.as_mut().ok_or_else(&missing)?
    else {
        return Err(InsufficientResources.into());
    };
    let inventory = fronts.get_mut(&catalog.front).ok_or_else(&missing)?;
    let rows = if elite {
        inventory
            .elite_store
            .as_mut()
            .ok_or(InsufficientResources)?
    } else {
        &mut inventory.store
    };
    let active = !elite || phase == PhaseKind::Deployment;
    let mut next = unit.clone();
    let overflow = || SimulationError::InvariantViolation {
        reason: "store deployment arithmetic overflow",
    };
    let price = match request {
        Purchase::Step => {
            let mut price = take_stock(rows, terms, StoreItem::Step, 1)?;
            if let Some((tag, quantity)) = &terms.equipment {
                price = price
                    .checked_add(take_stock(
                        rows,
                        terms,
                        StoreItem::Equipment(tag.clone()),
                        quantity.get(),
                    )?)
                    .ok_or_else(overflow)?;
            }
            if i64::from(unit.active_steps) + i64::from(unit.suppressed_steps)
                >= i64::from(terms.max_steps.get())
            {
                return Err(UnitIneligible.into());
            }
            let pool = if active {
                &mut next.active_steps
            } else {
                &mut next.suppressed_steps
            };
            *pool = pool.checked_add(1).ok_or_else(overflow)?;
            // unit.py:424–432. Experience below grade one is unchanged.
            if next.experience >= 100 {
                let loss = if elite {
                    catalog.elite_xp_loss
                } else {
                    catalog.standard_xp_loss
                };
                next.experience = (next.experience - i32::from(loss)).max(100);
            }
            price
        }
        Purchase::Specialist(tag) => {
            let (faction, nation) = catalog.specialists.get(tag).ok_or_else(&missing)?;
            if unit.specialists.len() >= terms.max_specialists as usize
                || *faction != unit.faction
                || (*nation != terms.nationality && Some(nation) != terms.parent.as_ref())
            {
                return Err(UnitIneligible.into());
            }
            let price = take_stock(rows, terms, StoreItem::Specialist(tag.into()), 1)?;
            next.specialists.push(crate::SpecialistState {
                type_tag: tag.into(),
                active,
                captured: false,
            });
            price
        }
    };
    let debit = i64::try_from(price).map_err(|_| InsufficientResources)?;
    if cards.prestige < debit {
        return Err(InsufficientResources.into());
    }
    cards.prestige -= debit;
    let tow = match &unit.recovery_queue {
        Some(queue) => queue.tow_blocked.clone(),
        None if unit.specialists.iter().any(|s| !s.active) => return Err(missing()),
        None => Default::default(),
    };
    let suppressed = usize::try_from(next.suppressed_steps).map_err(|_| overflow())?;
    unit_supply::rebuild_losses(&mut next, suppressed, tow);
    Ok(Settlement {
        cards,
        unit: next,
        debit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn national_price_and_cheapest_physical_stock_are_independent() {
        let national = NationalityCode("own".into());
        let parent = NationalityCode("parent".into());
        let terms = StoreUnitTerms {
            nationality: national.clone(),
            parent: Some(parent.clone()),
            equipment: None,
            max_steps: 3.try_into().unwrap(),
            max_specialists: 1,
        };
        let item = StoreItem::Specialist("medic".into());
        let row = |nationality, price| crate::StoreOffer {
            item: item.clone(),
            nationality,
            quantity: 1.try_into().unwrap(),
            price,
        };
        let mut stock = vec![row(national.clone(), 7), row(parent, 2)];
        assert_eq!(take_stock(&mut stock, &terms, item, 1).unwrap(), 7);
        assert_eq!(stock.len(), 1);
        assert_eq!(stock[0].nationality, national);
    }
}
