//! Deployment counter refresh for the routed battle model.
use crate::supply_search::{BattleEdgePolicy, StateInfrastructure};
use crate::transition::{Change, StatePatch};
use crate::{GameState, HqState, SimulationError};
use uoc_domain::{DomainEvent, FactionId, HexId, PhaseKind, SupplyLevel};

// Game.set_hqs_data (game.py:1549-1566) applies supply before assigning CP.
// HQ.apply_supply and current_max_cp (entities/hq.py:93-108,234-263).
fn refreshed(
    hq: &HqState,
    incoming: FactionId,
    supplied: impl FnOnce(HexId) -> bool,
) -> Result<Option<HqState>, SimulationError> {
    let mut next = hq.clone();
    if hq.faction != incoming {
        next.command_points = 0;
    } else if let Some(at) = hq.at {
        next.supply = if supplied(at) {
            SupplyLevel::Full.get()
        } else {
            hq.supply
                .checked_sub(1)
                .ok_or(SimulationError::InvalidPatch(
                    "unresolved deployment HQ outage",
                ))?
        };
        next.command_points = match SupplyLevel::checked(next.supply) {
            Some(SupplyLevel::Full) => hq.max_cp,
            Some(SupplyLevel::Partial) if hq.max_cp >= 2 => hq.max_cp - 2,
            Some(SupplyLevel::Partial) => {
                return Err(SimulationError::NotImplemented(
                    "deployment HQ capacity below suppression",
                ));
            }
            _ => 0,
        };
    }
    Ok((next != *hq).then_some(next))
}

/// The caller supplies a state already scoped to the incoming phase, including
/// the phase used by ship landings. Return hub changes from the same search.
struct Updates {
    rng: crate::DeterministicRandomState,
    counters: Vec<HqState>,
    hubs: Vec<StatePatch>,
    order_changes: Vec<uoc_domain::HqId>,
    resources: crate::BattleResources,
}

fn updates(state: &GameState) -> Result<Updates, SimulationError> {
    let routes = state
        .hub_routes
        .as_ref()
        .ok_or(SimulationError::InvalidPatch(
            "missing deployment supply network",
        ))?;
    let policy = BattleEdgePolicy {
        state,
        terrain: &routes.terrain,
        vectors: &routes.vectors,
        table: &routes.table,
        config: &routes.config,
        infrastructure: &StateInfrastructure(state),
    };
    let (field, hubs) =
        super::super::lifecycle::prepare_start_turn_supply(&policy, &routes.topology, 1_000_000)?;
    resolve(state, hubs, |at| field.cells.contains_key(&at))
}

fn resolve(
    state: &GameState,
    hubs: Vec<StatePatch>,
    in_range: impl Fn(HexId) -> bool,
) -> Result<Updates, SimulationError> {
    let mut rng = state.rng.clone();
    let mut resources = state.battle_resources().clone();
    let mut order_changes = Vec::new();
    let mut changed = Vec::new();
    for hq in state.hqs.values() {
        let supplied = hq.at.is_some_and(&in_range);
        if hq.faction == state.turn.active_faction
            && hq.at.is_some()
            && !supplied
            && let Some(next) =
                super::super::headquarters::outage(hq, &mut resources, state.turn.turn)?
        {
            changed.push(next);
            continue;
        }
        let mut next = hq.clone();
        if hq.faction == state.turn.active_faction
            && hq.at.is_some()
            && super::super::headquarters::refresh_orders(
                &mut resources,
                &mut next,
                state.turn.turn,
                supplied,
                &mut rng,
                state.map(),
            )?
        {
            order_changes.push(hq.id);
        }
        if let Some(updated) = refreshed(&next, state.turn.active_faction, |_| supplied)? {
            next = updated;
        }
        if next != *hq {
            changed.push(next);
        }
    }
    Ok(Updates {
        rng,
        counters: changed,
        hubs,
        order_changes,
        resources,
    })
}

/// Only called on a fresh battle document after weather and stragglers are attached.
/// Bootstrap has already resolved hub connectivity for this same phase.
pub(crate) fn initialize(state: &mut GameState) -> Result<(), SimulationError> {
    if state.turn.phase_kind == PhaseKind::Deployment && !state.hqs.is_empty() {
        let changes = updates(state)?;
        state.rng = changes.rng;
        state.battle_resources = changes.resources;
        for next in changes.counters {
            state.hqs.insert(next.id, next);
        }
    }
    Ok(())
}

pub(super) fn prepare(
    state: &GameState,
    patches: &mut Vec<StatePatch>,
    events: &mut Vec<DomainEvent>,
) -> Result<(), SimulationError> {
    append_updates(state, updates(state)?, patches, events)
}

fn append_updates(
    state: &GameState,
    changes: Updates,
    patches: &mut Vec<StatePatch>,
    events: &mut Vec<DomainEvent>,
) -> Result<(), SimulationError> {
    patches.extend(changes.hubs);
    if changes.rng != state.rng {
        patches.push(StatePatch::Rng(Change {
            before: state.rng.clone(),
            after: changes.rng,
        }));
    }
    if changes.resources != *state.battle_resources() {
        patches.push(StatePatch::BattleResources(Change {
            before: state.battle_resources().clone(),
            after: changes.resources,
        }));
        for id in changes.order_changes {
            if !changes.counters.iter().any(|h| h.id == id) {
                events.push(DomainEvent::HqChanged { hq: id });
            }
        }
    }
    for next in changes.counters {
        let id = next.id;
        let before = state
            .hqs
            .get(&id)
            .ok_or(SimulationError::InvalidPatch("unknown deployment HQ"))?;
        patches.push(StatePatch::Hq {
            id,
            value: Change {
                before: Some(before.clone()),
                after: Some(next),
            },
        });
        events.push(DomainEvent::HqChanged { hq: id });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use uoc_domain::HqId;

    fn headquarters(supply: u8) -> HqState {
        HqState {
            id: HqId(1),
            faction: FactionId(2),
            at: Some(HexId(3)),
            supply,
            max_cp: 5,
            command_points: 1,
            motor_pool_branch: None,
            motor_pool_flag: true,
            force_pool: Vec::new(),
        }
    }

    #[test]
    fn supply_is_resolved_before_command_capacity() {
        for (before, connected, supply, cp) in [
            (0, true, 3, 5),
            (3, false, 2, 3),
            (2, false, 1, 0),
            (1, false, 0, 0),
        ] {
            let hq = headquarters(before);
            let next = refreshed(&hq, hq.faction, |at| {
                assert_eq!(at, HexId(3));
                connected
            })
            .unwrap()
            .unwrap();
            assert_eq!(
                next,
                HqState {
                    supply,
                    command_points: cp,
                    ..hq
                }
            );
        }
    }

    #[test]
    fn outgoing_and_unplaced_hqs_do_not_query_incoming_supply() {
        let mut hq = headquarters(2);
        let next = refreshed(&hq, FactionId(1), |_| unreachable!())
            .unwrap()
            .unwrap();
        assert_eq!(next.command_points, 0);
        assert_eq!(next.supply, 2);
        hq.at = None;
        assert_eq!(refreshed(&hq, hq.faction, |_| unreachable!()), Ok(None));
    }

    #[test]
    fn unsupported_capacity_does_not_change_input() {
        let mut hq = headquarters(3);
        hq.max_cp = 1;
        let before = hq.clone();
        assert!(matches!(
            refreshed(&hq, hq.faction, |_| false),
            Err(SimulationError::NotImplemented(_))
        ));
        assert_eq!(hq, before);
    }

    fn outage_fixture(supply: u8, item: crate::StoreItem) -> GameState {
        use uoc_domain::{ActionKind, NationalityCode};
        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        scenario.turn_sequence.reverse();
        scenario.deployment_enabled.insert(FactionId(2), true);
        let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        let hq = headquarters(supply);
        let mut input = crate::OrderInputs::default();
        input.pools.insert(
            hq.id,
            [(
                1,
                vec![crate::StoreOffer {
                    item,
                    nationality: NationalityCode("fixture".into()),
                    quantity: std::num::NonZeroU32::MIN,
                    price: 0,
                }],
            )]
            .into(),
        );
        input.terms.insert(
            (hq.id, ActionKind::Entrench),
            crate::HqActionTerms {
                level: 2,
                required_level: 1,
                cost: 1,
            },
        );
        input
            .upgrades
            .insert(hq.id, [crate::UpgradeOffer::default()].into());
        state.battle_resources.orders.inputs = Some(std::sync::Arc::new(input));
        state.hqs.insert(hq.id, hq);
        state
    }

    #[test]
    fn recovery_uses_prior_supply_and_movement_and_round_trips() {
        use crate::transition::{StateDelta, apply_delta, undo_delta};
        use uoc_domain::ActionKind::Entrench;
        let mut state = outage_fixture(3, crate::StoreItem::Step);
        let id = HqId(1);
        let orders = &mut state.battle_resources.orders;
        orders.recovery_levels.insert(id, [(Entrench, 3)].into());
        let inputs = std::sync::Arc::make_mut(orders.inputs.as_mut().unwrap());
        inputs.pools.clear();
        inputs.mobility.insert(id, crate::HqMobility::default());
        let level = |r: &crate::BattleResources| {
            r.orders.inputs.as_ref().unwrap().terms[&(id, Entrench)].level
        };
        let first = resolve(&state, vec![], |_| true).unwrap();
        assert_eq!(level(&first.resources), 2);
        state.turn.turn = 2;
        state.hqs.get_mut(&id).unwrap().supply = 2;
        let resupplied = resolve(&state, vec![], |_| true).unwrap();
        assert_eq!(level(&resupplied.resources), 2);
        state.hqs.get_mut(&id).unwrap().supply = 3;
        let inputs =
            std::sync::Arc::make_mut(state.battle_resources.orders.inputs.as_mut().unwrap());
        inputs.mobility.get_mut(&id).unwrap().moved = true;
        let moved = resolve(&state, vec![], |_| true).unwrap();
        assert_eq!(level(&moved.resources), 2);
        assert!(!moved.resources.orders.inputs.as_ref().unwrap().mobility[&id].moved);
        state.battle_resources = moved.resources;
        state.turn.turn = 3;
        state.hqs.get_mut(&id).unwrap().command_points = 5;
        let original = state.clone();
        let changes = resolve(&state, vec![], |_| true).unwrap();
        let mut patches = Vec::new();
        let mut events = Vec::new();
        append_updates(&state, changes, &mut patches, &mut events).unwrap();
        let delta = StateDelta {
            before_revision: 0,
            after_revision: 1,
            patches,
        };
        apply_delta(&mut state, &delta).unwrap();
        assert_eq!(level(&state.battle_resources), 3);
        assert!(state.battle_resources.orders.recovery_levels.is_empty());
        assert_eq!(events, vec![DomainEvent::HqChanged { hq: id }]);
        undo_delta(&mut state, &delta).unwrap();
        assert_eq!(state, original);
    }

    #[test]
    fn weighted_recovery_groups_actions_and_replays_the_same_draw() {
        use crate::state::{COMBAT_STREAM, HqBranchState};
        use crate::transition::{StateDelta, apply_delta, undo_delta};
        use uoc_domain::ActionKind::{Entrench, MotorPool};
        use uoc_scenario::scenario_rasters::battle::HqBranch::{Engineering, Operations};

        let mut state = outage_fixture(2, crate::StoreItem::Step);
        state.rng.algorithm_tag = COMBAT_STREAM.into();
        state.rng.state_bytes = 0u64.to_le_bytes().to_vec();
        let id = HqId(1);
        let orders = &mut state.battle_resources.orders;
        let input = std::sync::Arc::make_mut(orders.inputs.as_mut().unwrap());
        input.pools.clear();
        for kind in [Entrench, MotorPool] {
            input.terms.insert(
                (id, kind),
                crate::HqActionTerms {
                    level: 0,
                    required_level: 1,
                    cost: 2,
                },
            );
        }
        orders.branches.insert(
            id,
            [
                (
                    Operations,
                    HqBranchState {
                        level: 0,
                        full: 2,
                        actions: [Entrench, MotorPool].into(),
                    },
                ),
                (
                    Engineering,
                    HqBranchState {
                        level: 2,
                        full: 3,
                        actions: Default::default(),
                    },
                ),
            ]
            .into(),
        );
        let first = resolve(&state, vec![], |_| true).unwrap();
        assert_eq!(first.rng, state.rng);
        assert_eq!(
            first.resources.orders.branches,
            state.battle_resources.orders.branches
        );
        state.turn.turn = 2;
        let before = state.clone();
        let proposal = |state: &GameState| {
            let changes = resolve(state, vec![], |_| true).unwrap();
            let mut patches = Vec::new();
            append_updates(state, changes, &mut patches, &mut Vec::new()).unwrap();
            StateDelta {
                before_revision: 0,
                after_revision: 1,
                patches,
            }
        };
        let delta = proposal(&state);
        assert_eq!(state, before);
        apply_delta(&mut state, &delta).unwrap();
        // The first high word for seed zero is 0xe220a839. Ticket 1 of 4
        // selects Operations, and both terms progress by exactly one.
        let orders = &state.battle_resources.orders;
        assert_eq!(orders.branches[&id][&Operations].level, 1);
        assert_eq!(orders.branches[&id][&Engineering].level, 2);
        for kind in [Entrench, MotorPool] {
            assert_eq!(orders.inputs.as_ref().unwrap().terms[&(id, kind)].level, 1);
        }
        assert_ne!(state.rng, before.rng);
        undo_delta(&mut state, &delta).unwrap();
        assert_eq!(state, before);
        assert_eq!(proposal(&state), delta);
    }

    #[test]
    fn outage_suppresses_logistics_and_one_branch_and_reuses_battle_salt() {
        use crate::state::{COMBAT_STREAM, HqBranchState};
        use crate::transition::{StateDelta, apply_delta, undo_delta};
        use uoc_domain::ActionKind::Entrench;
        use uoc_scenario::scenario_rasters::battle::HqBranch::{
            Engineering, Logistics, Operations,
        };

        let mut state = outage_fixture(3, crate::StoreItem::Step);
        state.rng.algorithm_tag = COMBAT_STREAM.into();
        state.rng.state_bytes = 0u64.to_le_bytes().to_vec();
        let id = HqId(1);
        state.battle_resources.orders.branches.insert(
            id,
            [
                (
                    Logistics,
                    HqBranchState {
                        level: 1,
                        full: 1,
                        actions: Default::default(),
                    },
                ),
                (
                    Operations,
                    HqBranchState {
                        level: 2,
                        full: 2,
                        actions: [Entrench].into(),
                    },
                ),
                (
                    Engineering,
                    HqBranchState {
                        level: 1,
                        full: 1,
                        actions: Default::default(),
                    },
                ),
            ]
            .into(),
        );
        let before = state.clone();
        let proposal = |state: &GameState| {
            let changes = resolve(state, vec![], |_| false).unwrap();
            let mut patches = Vec::new();
            append_updates(state, changes, &mut patches, &mut Vec::new()).unwrap();
            StateDelta {
                before_revision: 0,
                after_revision: 1,
                patches,
            }
        };
        let delta = proposal(&state);
        assert_eq!(state, before);
        apply_delta(&mut state, &delta).unwrap();
        let orders = &state.battle_resources.orders;
        // (794827 + HQ 1 + u 0 + v 1) % 3 = 0. Using the linear
        // HexId 3 instead of UV would select Engineering.
        assert_eq!(orders.hq_salt, Some(794827));
        assert_eq!(orders.branches[&id][&Logistics].level, 0);
        assert_eq!(orders.branches[&id][&Operations].level, 1);
        assert_eq!(orders.branches[&id][&Engineering].level, 1);
        assert_eq!(
            orders.inputs.as_ref().unwrap().terms[&(id, Entrench)].level,
            1
        );
        let second = resolve(&state, vec![], |_| false).unwrap();
        assert_eq!(second.rng, state.rng);
        assert_eq!(second.resources.orders.hq_salt, orders.hq_salt);
        assert_eq!(second.resources.orders.branches[&id][&Logistics].level, 0);
        assert_eq!(second.resources.orders.branches[&id][&Engineering].level, 0);
        undo_delta(&mut state, &delta).unwrap();
        assert_eq!(state, before);
        assert_eq!(proposal(&state), delta);
    }

    #[test]
    fn logistics_only_outage_never_draws_or_forgets_a_recovered_branch() {
        use crate::state::HqBranchState;
        use uoc_scenario::scenario_rasters::battle::HqBranch::Logistics;
        let mut state = outage_fixture(3, crate::StoreItem::Step);
        let id = HqId(1);
        state.turn.turn = 2;
        state.battle_resources.orders.branches.insert(
            id,
            [(
                Logistics,
                HqBranchState {
                    level: 0,
                    full: 1,
                    actions: Default::default(),
                },
            )]
            .into(),
        );
        let restored = resolve(&state, vec![], |_| true).unwrap();
        assert_eq!(restored.resources.orders.branches[&id][&Logistics].level, 1);
        state.battle_resources = restored.resources;
        let outage = resolve(&state, vec![], |_| false).unwrap();
        assert_eq!(outage.resources.orders.branches[&id][&Logistics].level, 0);
        assert_eq!(outage.resources.orders.hq_salt, None);
        assert_eq!(outage.rng, state.rng);
    }

    #[test]
    fn repeated_outage_reorganizes_before_shedding_and_undo_restores_orders() {
        use crate::transition::{StateDelta, apply_delta, undo_delta};
        let mut state = outage_fixture(0, crate::StoreItem::Step);
        state
            .battle_resources
            .orders
            .recovery_levels
            .insert(HqId(1), [(uoc_domain::ActionKind::Entrench, 3)].into());
        let before = state.clone();
        let changes = resolve(&state, vec![], |_| false).unwrap();
        let mut patches = Vec::new();
        let mut events = Vec::new();
        append_updates(&state, changes, &mut patches, &mut events).unwrap();
        let delta = StateDelta {
            before_revision: 0,
            after_revision: 1,
            patches,
        };
        apply_delta(&mut state, &delta).unwrap();
        let id = HqId(1);
        let hq = &state.hqs[&id];
        assert_eq!((hq.at, hq.supply, hq.command_points), (None, 3, 5));
        assert_eq!(state.battle_resources.orders.disbanded[&id], 0);
        assert!(
            !state
                .battle_resources
                .orders
                .recovery_levels
                .contains_key(&id)
        );
        let input = state.battle_resources.orders.inputs.as_ref().unwrap();
        assert!(input.pools[&id].is_empty());
        assert!(!input.upgrades.contains_key(&id));
        assert_eq!(
            input.terms[&(id, uoc_domain::ActionKind::Entrench)].level,
            0
        );
        assert_eq!(events, vec![DomainEvent::HqChanged { hq: id }]);
        assert_eq!(state.stragglers, before.stragglers);
        undo_delta(&mut state, &delta).unwrap();
        assert_eq!(state, before);
    }

    #[test]
    fn first_outage_to_zero_distinguishes_equipment_from_ordinary_steps() {
        let state = outage_fixture(1, crate::StoreItem::Equipment("fixture".into()));
        let changes = resolve(&state, vec![], |_| false).unwrap();
        assert_eq!(changes.counters[0].supply, 0);
        assert_eq!(changes.counters[0].at, Some(HexId(3)));
        assert!(changes.resources.orders.inputs.unwrap().pools[&HqId(1)].is_empty());

        let state = outage_fixture(1, crate::StoreItem::Step);
        let before = state.clone();
        assert!(matches!(
            resolve(&state, vec![], |_| false),
            Err(SimulationError::NotImplemented("HQ straggler distribution"))
        ));
        assert_eq!(state, before);
    }
}
