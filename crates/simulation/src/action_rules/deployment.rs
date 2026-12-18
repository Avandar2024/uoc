//! Deployment domain: only transitions fully readable in source are ported.
use crate::rules::{HistoryEffect, ProposedAction};
use crate::session::IssuedCommand;
use crate::state::FactionState;
use crate::transition::{Change, StateDelta, StatePatch};
use crate::{GameState, SimulationError};
use uoc_domain::*;

/// `Game.deployment_start(self)`, decompiled_game.py:848.
/// Still unported: `StartDeployment.apply` generates weather, rebuilds HQ/supply/objective
/// data, refreshes fog and sets deployment unit data. Only the scheduler wrapper is known.
pub(crate) fn deployment_start(
    _state: &GameState,
    _command: &IssuedCommand,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("deployment_start"))
}

/// `Game.deployment_end(self)`, decompiled_game.py:851; `EndDeployment.apply`:
/// mark the phasing faction deployed, clear the action list, then move to the next
/// deployment phase when one remains, otherwise back to phase 0.
pub(crate) fn deployment_end(
    state: &GameState,
    _command: &IssuedCommand,
) -> Result<ProposedAction, SimulationError> {
    let before = state.turn().clone();
    if !state.is_in_deployment_phase_at(before.phase_index) {
        return Err(SimulationError::InvalidPhase);
    }
    let faction = before.active_faction;
    let current =
        state
            .factions()
            .get(&faction)
            .cloned()
            .ok_or(SimulationError::InvariantViolation {
                reason: "phasing faction is missing",
            })?;

    let next_phase = before.phase_index + 1;
    let phase_index = if next_phase >= state.turn_sequence().len()
        || !state.is_in_deployment_phase_at(next_phase)
    {
        0
    } else {
        next_phase
    };
    let mut after = before.clone();
    after.phase_index = phase_index;
    after.active_faction =
        *state
            .turn_sequence()
            .get(phase_index)
            .ok_or(SimulationError::InvariantViolation {
                reason: "phase index outside turn sequence",
            })?;
    // `EndDeployment.apply` does not start a turn; the host must call `start_turn`.
    after.phase_kind = if phase_index == 0 {
        PhaseKind::AwaitingTurnStart
    } else {
        PhaseKind::Deployment
    };

    let after_revision = state
        .revision()
        .checked_add(1)
        .ok_or(SimulationError::RevisionOverflow)?;
    Ok(ProposedAction {
        delta: StateDelta {
            before_revision: state.revision(),
            after_revision,
            patches: vec![
                StatePatch::Faction {
                    id: faction,
                    value: Change {
                        before: Some(current),
                        after: Some(FactionState { deployed: true }),
                    },
                },
                StatePatch::Turn(Change { before, after }),
                // `EndDeployment.apply` clears `ar_list`.
                StatePatch::ActionHistory(Change {
                    before: state.action_history().to_vec(),
                    after: Vec::new(),
                }),
            ],
        },
        events: Vec::new(),
        history: HistoryEffect::Clear,
    })
}

// game.py:854–860 converts every non-specialist identifier to one step.
// The target type, never the caller's string, determines the equipment debit.
enum Purchase<'a> {
    Step,
    Specialist(&'a str),
}

fn decode(fp: &ForcePoolIdentifier) -> Option<Purchase<'_>> {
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
    let in_range = match state
        .hq_network
        .as_ref()
        .and_then(|net| net.ranges.get(&id).map(|&range| (net, range)))
    {
        Some((net, range)) => net.area(state, hq, range)?.contains(&at),
        None => state
            .emergency_hqs
            .get(&id)
            .filter(|_| state.revision() == 0)
            .ok_or(SimulationError::MissingActionInputs(
                ActionKind::EliteStoreDeployUnit,
            ))?
            .area
            .contains(&at),
    };
    if !in_range {
        return Err(UnitIneligible.into());
    }
    Ok(())
}

/// `Game.deployment_store_deploy_to_unit(self, unit_id, fp_identifier)`, decompiled_game.py:854.
pub(crate) fn deployment_store_deploy_to_unit(
    state: &GameState,
    _command: &IssuedCommand,
    unit_id: &UnitId,
    fp_identifier: &ForcePoolIdentifier,
) -> Result<ProposedAction, SimulationError> {
    purchase(state, *unit_id, fp_identifier, false, || {
        SimulationError::MissingActionInputs(ActionKind::StoreDeployUnit)
    })
}

/// `Game.action_elite_store_deploy_to_unit(self, unit_id, fp_identifier)`, decompiled_game.py:858.
pub(crate) fn action_elite_store_deploy_to_unit(
    state: &GameState,
    _command: &IssuedCommand,
    unit_id: &UnitId,
    fp_identifier: &ForcePoolIdentifier,
) -> Result<ProposedAction, SimulationError> {
    purchase(state, *unit_id, fp_identifier, true, || {
        SimulationError::MissingActionInputs(ActionKind::EliteStoreDeployUnit)
    })
}

// force_pool.py:193–196, 298–318, 402–467. Price lookup prefers the
// unit's nationality. Physical removal consumes cheapest eligible rows first.
fn take_stock(
    rows: &mut Vec<crate::StoreOffer>,
    terms: &crate::StoreUnitTerms,
    item: crate::StoreItem,
    count: u32,
) -> Result<u64, SimulationError> {
    use crate::{RuleRejection::InsufficientResources, StoreItem};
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

fn purchase(
    state: &GameState,
    id: UnitId,
    fp: &ForcePoolIdentifier,
    elite: bool,
    missing: impl Fn() -> SimulationError,
) -> Result<ProposedAction, SimulationError> {
    use crate::{
        BattleConferenceStores,
        RuleRejection::{InsufficientResources, UnitIneligible},
        StoreItem,
    };
    let request = decode(fp).ok_or(crate::RuleRejection::InvalidForcePoolIdentifier)?;
    if let Purchase::Specialist(tag) = &request {
        let catalog = state.store_catalog.as_ref().ok_or_else(&missing)?;
        if !catalog.specialists.contains_key(*tag) {
            return Err(crate::RuleRejection::InvalidForcePoolIdentifier.into());
        }
    }
    let unit = super::living_unit(state, id)?;
    if unit.supply_level != 3 {
        return Err(UnitIneligible.into());
    }
    if elite {
        check_elite_range(state, unit)?;
    }
    let catalog = state.store_catalog.as_ref().ok_or_else(&missing)?;
    let terms = catalog.units.get(&id).ok_or_else(&missing)?;
    let before = state
        .battle_resources()
        .cards
        .as_ref()
        .ok_or_else(&missing)?;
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
    let active = !elite || state.turn().phase_kind == PhaseKind::Deployment;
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
    super::unit_supply::rebuild_losses(&mut next, suppressed, tow);
    super::propose_patches(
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
