//! Ordered StartTurn preparation. Only the final proposal leaves this module.
use super::super::{combat, headquarters, propose_patches};
use super::{
    Change, GameState, ProposedAction, SimulationError, StatePatch, prepare_start_turn_supply,
};
use crate::{
    BattleResources, CombatMap, OrderInputs,
    supply_search::{BattleEdgePolicy, StateInfrastructure},
};
use std::collections::{BTreeMap, BTreeSet};
use uoc_domain::*;
use uoc_logistics::supply_search::SupplyFieldValue;

type SupplyCells = BTreeMap<HexId, SupplyFieldValue>;

fn missing() -> SimulationError {
    SimulationError::MissingActionInputs(ActionKind::StartTurn)
}

pub(super) struct TurnStart<'a> {
    state: &'a GameState,
    // Supply and sight queries need a map with earlier changes applied.
    staged: GameState,
    resources: BattleResources,
    patches: Vec<StatePatch>,
    events: Vec<DomainEvent>,
}

impl<'a> TurnStart<'a> {
    pub(super) fn new(state: &'a GameState) -> Self {
        Self {
            state,
            staged: state.clone(),
            resources: state.battle_resources.clone(),
            patches: Vec::new(),
            events: vec![DomainEvent::TurnBoundary, DomainEvent::SupplyInvalidated],
        }
    }

    pub(super) fn finish_construction(&mut self) {
        let Self {
            staged,
            resources,
            patches,
            ..
        } = self;
        for edge in std::mem::take(&mut resources.orders.repairing) {
            if staged.infrastructure.destroyed_bridges.remove(&edge) {
                patches.push(StatePatch::DestroyedBridge {
                    edge,
                    value: Change {
                        before: true,
                        after: false,
                    },
                });
            }
        }
        for (&edge, building) in &mut staged.infrastructure.pontoon_bridges {
            if *building {
                *building = false;
                patches.push(StatePatch::PontoonBridge {
                    edge,
                    value: Change {
                        before: Some(true),
                        after: Some(false),
                    },
                });
            }
        }
    }

    pub(super) fn remove_overrun_stragglers(&mut self) {
        let Self {
            state,
            staged,
            patches,
            ..
        } = self;
        let faction = state.turn().active_faction;
        // Remove overrun stragglers before computing the field. A stale three-step
        // group must not continue to obstruct the new owner's supply route.
        for (&hex, group) in &state.stragglers {
            if group.faction == faction
                && state.ownership.hex_owner.get(&hex) != Some(&Some(faction))
            {
                staged.stragglers.remove(&hex);
                patches.push(StatePatch::Stragglers {
                    hex,
                    value: Change {
                        before: Some(group.clone()),
                        after: None,
                    },
                });
            }
        }
    }

    pub(super) fn route_supply(&mut self) -> Result<Option<SupplyCells>, SimulationError> {
        let staged = &self.staged;
        let supply = if let Some(routes) = &staged.hub_routes {
            let infrastructure = StateInfrastructure(staged);
            let policy = BattleEdgePolicy {
                state: staged,
                terrain: &routes.terrain,
                vectors: &routes.vectors,
                table: &routes.table,
                config: &routes.config,
                infrastructure: &infrastructure,
            };
            let (field, hubs) = prepare_start_turn_supply(&policy, &routes.topology, 1_000_000)?;
            self.patches.extend(hubs);
            Some(field.cells)
        } else {
            // Explicit lightweight fixtures retain the supplied counters.
            None
        };

        Ok(supply)
    }

    pub(super) fn refresh_units(
        &mut self,
        inputs: &OrderInputs,
        supply: Option<&SupplyCells>,
    ) -> Result<(), SimulationError> {
        let Self {
            state,
            staged,
            resources,
            patches,
            ..
        } = self;
        let faction = state.turn().active_faction;
        for u in state.units.values().filter(|u| u.faction == faction) {
            resources.orders.defenses.remove(&u.id);
            resources.orders.entrenched.remove(&u.id);
            let dump = resources.orders.dumps.remove(&u.id);
            let Some(at) = u.at else { continue };
            let mut next = u.clone();
            if let Some(field) = supply {
                next.supply_level = if dump || field.contains_key(&at) {
                    i32::from(uoc_domain::SupplyLevel::Full.get())
                } else {
                    (u.supply_level - 1).max(0)
                };
            }
            next.supplied_by = 0;
            next.has_defense_flag = false;
            next.hidden_defense = true;
            next.retreated = 0;
            next.motor_pool = None;
            recover_one(&mut next)?;
            if next.active_steps > 0
                && next.fully_supplied()
                && inputs
                    .specialist_limits
                    .get(&u.id)
                    .is_some_and(|limit| next.specialists.len() < usize::from(*limit))
                && let Some(reserve) = resources.specialist_reserves.get_mut(&faction)
                && !reserve.is_empty()
            {
                next.specialists.push(crate::SpecialistState {
                    type_tag: reserve.remove(0),
                    active: true,
                    captured: false,
                });
            }
            next.ap_start_turn = next.active_steps > 0;
            next.action_points = if next.ap_start_turn { 3 } else { 0 };
            next.move_points = if next.ap_start_turn {
                let base = i32::from(*inputs.movement.get(&u.id).ok_or_else(missing)?);
                if next.supply_level == 0 {
                    base / 2
                } else {
                    base
                }
            } else {
                0
            };
            if let Some(row) = staged.units.get_mut(&u.id) {
                row.clone_from(&next);
            }
            if next != *u {
                patches.push(StatePatch::Unit {
                    id: u.id,
                    value: Change {
                        before: Some(u.clone()),
                        after: Some(next),
                    },
                });
            }
        }
        Ok(())
    }

    pub(super) fn refresh_headquarters(
        &mut self,
        supply: Option<&SupplyCells>,
    ) -> Result<(), SimulationError> {
        let Self {
            state,
            staged,
            resources,
            patches,
            events,
        } = self;
        let faction = state.turn().active_faction;
        for h in state.hqs.values().filter(|h| h.faction == faction) {
            let Some(at) = h.at else { continue };
            let mut next = h.clone();
            let mut orders_changed = false;
            if let Some(field) = supply {
                let supplied = field.contains_key(&at);
                orders_changed = headquarters::refresh_orders(
                    resources,
                    &mut next,
                    state.turn.turn,
                    supplied,
                    &mut staged.rng,
                    state.map(),
                )?;
                if supplied {
                    next.supply = uoc_domain::SupplyLevel::Full.get();
                } else if let Some(reorganized) =
                    headquarters::outage(h, resources, state.turn.turn)?
                {
                    // Sight below must see the removal before committing the delta.
                    staged.hqs.insert(h.id, reorganized.clone());
                    patches.push(StatePatch::Hq {
                        id: h.id,
                        value: Change {
                            before: Some(h.clone()),
                            after: Some(reorganized),
                        },
                    });
                    events.push(DomainEvent::HqChanged { hq: h.id });
                    continue;
                } else {
                    next.supply = h.supply.saturating_sub(1);
                }
            }
            let bonus = resources.command_bonus.get(&faction).copied().unwrap_or(0);
            let capacity = h
                .max_cp
                .checked_add(bonus)
                .ok_or(SimulationError::InvalidPatch("HQ capacity overflow"))?;
            next.command_points = if next.supply == 0 {
                capacity / 2
            } else {
                capacity
            };
            next.max_cp = capacity;
            next.motor_pool_flag = false;
            let counters_changed = next != *h;
            if counters_changed {
                patches.push(StatePatch::Hq {
                    id: h.id,
                    value: Change {
                        before: Some(h.clone()),
                        after: Some(next),
                    },
                });
            }
            if orders_changed || counters_changed {
                events.push(DomainEvent::HqChanged { hq: h.id });
            }
        }
        if state
            .hqs
            .values()
            .any(|h| h.faction == faction && h.at.is_some())
        {
            resources.command_bonus.remove(&faction);
        }
        Ok(())
    }

    pub(super) fn replenish_resources(&mut self) -> Result<(), SimulationError> {
        let Self {
            state,
            resources,
            events,
            ..
        } = self;
        let faction = state.turn().active_faction;
        if let Some(queue) = resources.truck_queues.get_mut(&faction) {
            queue.advance()?;
            events.push(DomainEvent::TrucksChanged { faction });
        }
        // A pre-existing deck is phase-zero only.
        if state.turn().phase_index == 0 {
            if let Some(cards) = resources.cards.as_mut() {
                for card in cards.deck.values_mut().filter(|card| card.persistent) {
                    card.used = false;
                }
                events.push(DomainEvent::CardDeckChanged);
            }
        }
        resources.arty_prep = false;
        let stock = match (state.turn().phase_index, resources.cards.as_mut()) {
            (0, Some(cards)) => Some(&mut cards.player_assets),
            _ => resources.theater_assets.get_mut(&faction),
        };
        if let Some(stock) = stock {
            for asset in stock {
                asset.to_use = asset
                    .uses_total
                    .map_or(asset.uses_turn, |n| n.min(asset.uses_turn));
                asset.to_use_not_used = None;
            }
        }
        Ok(())
    }

    pub(super) fn refresh_objectives(&mut self) -> Result<(), SimulationError> {
        let Self { state, patches, .. } = self;
        for obj in state.objectives.values() {
            let Some(at) = obj.at else { continue };
            let owner = *state.ownership.hex_owner.get(&at).ok_or_else(missing)?;
            if owner != obj.controlling_faction {
                let mut next = obj.clone();
                next.controlling_faction = owner;
                patches.push(StatePatch::Objective {
                    id: obj.id,
                    value: Change {
                        before: Some(obj.clone()),
                        after: Some(next),
                    },
                });
            }
        }
        Ok(())
    }

    pub(super) fn refresh_visibility(&mut self, map: &CombatMap) -> Result<(), SimulationError> {
        let Self {
            state,
            staged,
            patches,
            ..
        } = self;
        let faction = state.turn().active_faction;
        for (&side, hidden) in &state.visibility.hidden_hexes {
            let seen = combat::refresh::sight(staged, map, side)?;
            let mask: BTreeSet<_> = state
                .map()
                .cells()
                .keys()
                .copied()
                .filter(|h| !seen.contains(h))
                .collect();
            if &mask != hidden {
                patches.push(StatePatch::HiddenHexes {
                    faction: side,
                    value: Change {
                        before: Some(hidden.clone()),
                        after: Some(mask),
                    },
                });
            }
        }
        if let Some(old) = state.visibility.intel_positions.get(&faction) {
            patches.push(StatePatch::IntelPositions {
                faction,
                value: Change {
                    before: Some(old.clone()),
                    after: Some(BTreeSet::new()),
                },
            });
        }
        if let Some(old) = state.visibility.intel_markers.get(&faction) {
            patches.push(StatePatch::IntelMarkers {
                faction,
                value: Change {
                    before: Some(old.clone()),
                    after: Some(BTreeSet::new()),
                },
            });
        }
        Ok(())
    }

    pub(super) fn propose(self) -> Result<ProposedAction, SimulationError> {
        let Self {
            state,
            staged,
            resources,
            mut patches,
            mut events,
        } = self;
        if staged.rng != state.rng {
            patches.push(StatePatch::Rng(Change {
                before: state.rng.clone(),
                after: staged.rng,
            }));
        }
        events.push(DomainEvent::VisibilityInvalidated);
        if resources != state.battle_resources {
            patches.push(StatePatch::BattleResources(Change {
                before: state.battle_resources.clone(),
                after: resources,
            }));
        }
        let mut after = state.turn().clone();
        after.phase_kind = PhaseKind::Playing;
        patches.push(StatePatch::Turn(Change {
            before: state.turn().clone(),
            after,
        }));
        propose_patches(state, patches, events)
    }
}

/// Recover at most one eligible loss, in queue order, before allocating reserves.
fn recover_one(next: &mut crate::UnitState) -> Result<(), SimulationError> {
    if next.fully_supplied()
        && (next.suppressed_steps > 0 || next.specialists.iter().any(|x| !x.active))
    {
        let queue = next.recovery_queue.as_mut().ok_or_else(missing)?;
        if !queue.matches(next.suppressed_steps as usize, &next.specialists) {
            return Err(SimulationError::InvalidPatch("turn recovery queue"));
        }
        let slot = queue.inactive.iter().position(|loss| match loss {
            crate::RecoveryLoss::Step => true,
            crate::RecoveryLoss::Specialist(i) => {
                !queue.tow_blocked.contains(i) && !next.specialists[*i].captured
            }
        });
        if let Some(slot) = slot {
            match queue.inactive.remove(slot) {
                crate::RecoveryLoss::Step => {
                    next.suppressed_steps -= 1;
                    next.active_steps = next
                        .active_steps
                        .checked_add(1)
                        .ok_or(SimulationError::InvalidPatch("turn strength overflow"))?;
                }
                crate::RecoveryLoss::Specialist(i) => next.specialists[i].active = true,
            }
        }
    }
    Ok(())
}
