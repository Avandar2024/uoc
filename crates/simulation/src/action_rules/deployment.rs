//! Deployment domain: only transitions fully readable in source are ported.
pub(crate) mod hq;
use crate::rules::{HistoryEffect, ProposedAction};
use crate::session::IssuedCommand;
use crate::state::FactionState;
use crate::transition::{Change, StateDelta, StatePatch};
use crate::{GameState, SimulationError};
use uoc_domain::*;

/// `Game.deployment_start(self)`, decompiled_game.py:848.
/// Still unported: `StartDeployment.apply` generates weather, rebuilds HQ/supply/objective
/// data and refreshes fog. The scheduler stages the verified handoff effects below.
pub(crate) fn deployment_start(
    _state: &GameState,
    _command: &IssuedCommand,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("deployment_start"))
}

/// Both phase boundaries use the incoming phase, while the live state still
/// belongs to the outgoing seat. Game.set_supply_hubs_data / set_initial_fow
/// (decompiled_game.py:1567-1575). Preserve faction-specific fog masks.
pub(super) fn prepare_handoff(
    state: &GameState,
    incoming: &crate::TurnState,
    patches: &mut Vec<StatePatch>,
    events: &mut Vec<DomainEvent>,
) -> Result<(), SimulationError> {
    if incoming.phase_kind != PhaseKind::Deployment {
        return Ok(());
    }
    let faction = incoming.active_faction;
    let routed_hqs = state.hub_routes.is_some()
        && state.rng.algorithm_tag == crate::state::COMBAT_STREAM
        && !state.hqs.is_empty();
    let has_hubs = state.supply_hubs().values().any(|h| h.faction == faction);
    if routed_hqs || has_hubs {
        // Ship landings consult the active turn as well as the routing phase.
        let mut staged;
        let snapshot = if state.hub_routes.is_some() {
            staged = state.clone();
            staged.turn = incoming.clone();
            // Outgoing objective rewards may already have changed resources.
            // Use that exact result as the baseline for incoming pool edits.
            if let Some(resources) = patches.iter().rev().find_map(|patch| match patch {
                StatePatch::BattleResources(change) => Some(&change.after),
                _ => None,
            }) {
                staged.battle_resources.clone_from(resources);
            }
            &staged
        } else {
            state
        };
        if routed_hqs {
            hq::prepare(snapshot, patches, events)?;
        } else {
            prepare_hubs(snapshot, faction, patches)?;
        }
    }
    prepare_units(state, patches);
    let mut changed = false;
    for (markers, layer) in [
        (true, &state.visibility.intel_markers),
        (false, &state.visibility.intel_positions),
    ] {
        if let Some(old) = layer.get(&faction).filter(|set| !set.is_empty()) {
            let value = Change {
                before: Some(old.clone()),
                after: Some(Default::default()),
            };
            patches.push(if markers {
                StatePatch::IntelMarkers { faction, value }
            } else {
                StatePatch::IntelPositions { faction, value }
            });
            changed = true;
        }
    }
    if changed {
        events.push(DomainEvent::VisibilityChanged { faction });
    }
    Ok(())
}

fn prepare_hubs(
    state: &GameState,
    faction: FactionId,
    patches: &mut Vec<StatePatch>,
) -> Result<(), SimulationError> {
    let mut hubs = state
        .supply_hubs()
        .values()
        .filter(|h| h.faction == faction)
        .peekable();
    if hubs.peek().is_some() {
        let sites = state
            .hub_routes
            .as_ref()
            .map(|routes| routes.sites(state))
            .transpose()?;
        use uoc_scenario::supply_sources::SourceKind::{Port, Rail, Truck};
        let no_roots = state.supply_sources_complete()
            && !state
                .supply_sources()
                .values()
                .any(|s| s.faction == faction && matches!(s.source_kind, Truck | Rail | Port));
        for hub in hubs {
            let supplied = if let Some(sites) = &sites {
                Some(sites.connected.contains(&hub.id))
            } else {
                // Without a network, never carry a stale positive flag across
                // the boundary or infer disconnection from missing route data.
                match state.ownership().hex_owner.get(&hub.at) {
                    _ if no_roots => Some(false),
                    Some(owner) if *owner != Some(faction) => Some(false),
                    Some(_) if super::logistics::hub_has_direct_source(state, hub) => Some(true),
                    _ => None,
                }
            };
            if supplied != hub.in_supply {
                let mut after = hub.clone();
                after.in_supply = supplied;
                patches.push(StatePatch::SupplyHub {
                    id: hub.id,
                    value: Change {
                        before: Some(hub.clone()),
                        after: Some(after),
                    },
                });
            }
        }
    }
    Ok(())
}

/// Stage the verified unit portion of StartDeployment on handoff. The
/// simulation retains eliminated records, unlike the source living roster.
fn prepare_units(state: &GameState, patches: &mut Vec<StatePatch>) {
    for unit in state.units().values() {
        if (unit.active_steps == 0 && unit.suppressed_steps == 0)
            || (unit.action_points == 0 && unit.move_points == 0 && unit.hidden_defense)
        {
            continue;
        }
        let mut after = unit.clone();
        after.enter_deployment();
        patches.push(StatePatch::Unit {
            id: unit.id,
            value: Change {
                before: Some(unit.clone()),
                after: Some(after),
            },
        });
    }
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
    let mut events = Vec::new();
    let mut patches = vec![StatePatch::Faction {
        id: faction,
        value: Change {
            before: Some(current),
            after: Some(FactionState { deployed: true }),
        },
    }];
    prepare_handoff(state, &after, &mut patches, &mut events)?;
    patches.push(StatePatch::Turn(Change { before, after }));
    Ok(ProposedAction {
        delta: StateDelta {
            before_revision: state.revision(),
            after_revision,
            patches,
        },
        events,
        history: HistoryEffect::Clear,
    })
}

// game.py:854–860 converts every non-specialist identifier to one step.
// The target type, never the caller's string, determines the equipment debit.
pub(super) enum Purchase<'a> {
    Step,
    Specialist(&'a str),
}

pub(super) fn decode(fp: &ForcePoolIdentifier) -> Option<Purchase<'_>> {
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
    let in_range = super::orders::in_area(state, hq, &[at], || {
        SimulationError::MissingActionInputs(ActionKind::EliteStoreDeployUnit)
    })?;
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
pub(super) fn take_stock(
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
