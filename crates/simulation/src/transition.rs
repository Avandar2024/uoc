//! Reversible, transactional patches. No gameplay rules are implemented here.
use crate::SimulationError;
use crate::state::*;
use std::collections::{BTreeSet, btree_map::Entry};
use uoc_domain::{
    AssetId, DomainEvent, FactionId, HexEdge, HexId, HqId, ObjectiveId, SupplyHubId,
    SupplySourceId, UnitId,
};

mod resource_patch;
pub(crate) use resource_patch::Change;
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AssetInventory {
    PlayerCards,
    Faction(FactionId),
}

/// Some scenario fields have reversible edits but no live command producer yet.
/// Expect dead code only on those variants outside tests. A new producer makes
/// its expectation stale, and tests must still exercise each edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StatePatch {
    TheaterAsset {
        inventory: AssetInventory,
        index: usize,
        value: Change<TheaterAssetState>,
    },
    Unit {
        id: UnitId,
        value: Change<Option<UnitState>>,
    },
    Hq {
        id: HqId,
        value: Change<Option<HqState>>,
    },
    Objective {
        id: ObjectiveId,
        value: Change<Option<ObjectiveState>>,
    },
    SupplyHub {
        id: SupplyHubId,
        value: Change<Option<SupplyHubState>>,
    },
    #[cfg_attr(not(test), expect(dead_code))]
    SupplySource {
        id: SupplySourceId,
        value: Change<Option<SupplySourceState>>,
    },
    Stragglers {
        hex: HexId,
        value: Change<Option<StragglersState>>,
    },
    #[cfg_attr(not(test), expect(dead_code))]
    PrepositionedAsset {
        id: AssetId,
        value: Change<Option<PrepositionedAssetState>>,
    },
    HiddenHexes {
        faction: FactionId,
        value: Change<Option<BTreeSet<HexId>>>,
    },
    IntelPositions {
        faction: FactionId,
        value: Change<Option<BTreeSet<HexId>>>,
    },
    IntelMarkers {
        faction: FactionId,
        value: Change<Option<BTreeSet<HexId>>>,
    },
    DestroyedBridge {
        edge: HexEdge,
        value: Change<bool>,
    },
    #[cfg_attr(not(test), expect(dead_code))]
    DestroyedHex {
        hex: HexId,
        value: Change<bool>,
    },
    PontoonBridge {
        edge: HexEdge,
        value: Change<Option<bool>>,
    },
    #[cfg_attr(not(test), expect(dead_code))]
    RuinedCity {
        hex: HexId,
        value: Change<bool>,
    },
    Owner {
        hex: HexId,
        value: Change<Option<Option<uoc_domain::FactionId>>>,
    },
    Faction {
        id: FactionId,
        value: Change<Option<FactionState>>,
    },
    /// An append owns only its new slot, not the unchanged history prefix.
    AppendRecord {
        index: usize,
        record: ActionRecord,
    },
    ActionHistory(Change<Vec<ActionRecord>>),
    #[cfg_attr(not(test), expect(dead_code))]
    Weather(Change<WeatherState>),
    MoveCard {
        from: uoc_domain::CardPosition,
        to: uoc_domain::CardPosition,
        card: BattleDeckCard,
    },
    RemoveCard {
        position: uoc_domain::CardPosition,
        card: BattleDeckCard,
    },
    Prestige(Change<i64>),
    CardBudget(Change<BattleCardBudget>),
    HqCommandPoints {
        id: HqId,
        value: Change<i32>,
    },
    HqMotorPoolFlag {
        id: HqId,
        value: Change<bool>,
    },
    UnitMotorPool {
        id: UnitId,
        value: Change<Option<MotorPoolState>>,
    },
    HiddenDefense {
        id: UnitId,
        value: Change<bool>,
    },
    TruckQueue {
        faction: FactionId,
        value: Change<uoc_logistics::trucks::TruckQueue>,
    },
    SupplyDump {
        id: UnitId,
        value: Change<bool>,
    },
    Entrenched {
        id: UnitId,
        value: Change<bool>,
    },
    DefenseOrder {
        id: UnitId,
        value: Change<Option<uoc_domain::ActionKind>>,
    },
    PendingRepair {
        edge: HexEdge,
        value: Change<bool>,
    },
    BattleResources(Box<Change<BattleResources>>),
    Turn(Change<TurnState>),
    Rng(Change<DeterministicRandomState>),
    // Immutable per-battle fields (static map, turn sequence, deployment flags, num_turns,
    // initial hub-data completeness)
    // are intentionally not patchable; they are validated once at bootstrap.
}

impl StatePatch {
    /// Keep the two full resource snapshots out of every inline patch slot.
    pub(crate) fn battle_resources(change: Change<BattleResources>) -> Self {
        Self::BattleResources(Box::new(change))
    }
}

/// Ordered edits for one revision. Only Simulation can construct a delta.
///
/// ```compile_fail
/// use uoc_simulation::StateDelta;
/// let illegal = StateDelta { before_revision: 0, after_revision: 1, patches: vec![] };
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateDelta {
    pub(crate) before_revision: u64,
    pub(crate) after_revision: u64,
    pub(crate) patches: Vec<StatePatch>,
}
impl StateDelta {
    pub fn before_revision(&self) -> u64 {
        self.before_revision
    }
    pub fn after_revision(&self) -> u64 {
        self.after_revision
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transition {
    pub(crate) command: crate::session::IssuedCommand,
    pub(crate) delta: StateDelta,
    pub(crate) events: Vec<DomainEvent>,
}
impl Transition {
    /// Ordered stream changes for trusted journal verification only.
    pub fn rng_changes(
        &self,
    ) -> impl Iterator<Item = (&DeterministicRandomState, &DeterministicRandomState)> {
        self.delta.patches.iter().filter_map(|patch| match patch {
            StatePatch::Rng(change) => Some((&change.before, &change.after)),
            _ => None,
        })
    }

    pub fn command(&self) -> &crate::session::IssuedCommand {
        &self.command
    }
    pub fn delta(&self) -> &StateDelta {
        &self.delta
    }
    pub fn events(&self) -> &[DomainEvent] {
        &self.events
    }
}

fn change_one(
    state: &mut GameState,
    change: &StatePatch,
    forward: bool,
) -> Result<(), SimulationError> {
    match change {
        StatePatch::Unit { id, value } => value.entry(&mut state.units, *id, forward),
        StatePatch::Hq { id, value } => value.entry(&mut state.hqs, *id, forward),
        StatePatch::Objective { id, value } => value.entry(&mut state.objectives, *id, forward),
        StatePatch::SupplyHub { id, value } => value.entry(&mut state.supply_hubs, *id, forward),
        StatePatch::SupplySource { id, value } => {
            value.entry(&mut state.supply_sources, *id, forward)
        }
        StatePatch::Stragglers { hex, value } => value.entry(&mut state.stragglers, *hex, forward),
        StatePatch::PrepositionedAsset { id, value } => {
            value.entry(&mut state.prepositioned_assets, *id, forward)
        }
        StatePatch::HiddenHexes { faction, value } => {
            value.entry(&mut state.visibility.hidden_hexes, *faction, forward)
        }
        StatePatch::IntelPositions { faction, value } => {
            value.entry(&mut state.visibility.intel_positions, *faction, forward)
        }
        StatePatch::IntelMarkers { faction, value } => {
            value.entry(&mut state.visibility.intel_markers, *faction, forward)
        }
        StatePatch::DestroyedBridge { edge, value } => {
            value.membership(&mut state.infrastructure.destroyed_bridges, *edge, forward)
        }
        StatePatch::DestroyedHex { hex, value } => {
            value.membership(&mut state.infrastructure.destroyed_hexes, *hex, forward)
        }
        StatePatch::PontoonBridge { edge, value } => {
            value.entry(&mut state.infrastructure.pontoon_bridges, *edge, forward)
        }
        StatePatch::RuinedCity { hex, value } => {
            value.membership(&mut state.infrastructure.ruined_cities, *hex, forward)
        }
        StatePatch::Owner { hex, value } => {
            value.entry(&mut state.ownership.hex_owner, *hex, forward)
        }
        StatePatch::Faction { id, value } => value.entry(&mut state.factions, *id, forward),
        StatePatch::AppendRecord { index, record } => {
            let history = &mut state.action_history;
            if forward {
                if history.len() != *index {
                    return Err(SimulationError::InvalidPatch(
                        "action history length mismatch",
                    ));
                }
                history.push(record.clone());
            } else {
                if history.len().checked_sub(1) != Some(*index) || history.last() != Some(record) {
                    return Err(SimulationError::InvalidPatch(
                        "action history tail mismatch",
                    ));
                }
                history.pop();
            }
            Ok(())
        }
        StatePatch::ActionHistory(value) => value.replace(
            &mut state.action_history,
            forward,
            "action history mismatch",
        ),
        StatePatch::Weather(value) => {
            value.replace(&mut state.weather, forward, "weather mismatch")
        }
        StatePatch::MoveCard { from, to, card } => {
            let deck = &mut state
                .battle_resources
                .cards
                .as_mut()
                .ok_or(SimulationError::InvalidPatch("missing deck"))?
                .deck;
            let (src, dst) = if forward { (from, to) } else { (to, from) };
            // A vacant destination and an occupied source also prove the keys differ.
            if deck.contains_key(dst) {
                return Err(SimulationError::InvalidPatch("move card slot mismatch"));
            }
            let moved = match deck.entry(*src) {
                Entry::Occupied(slot) if slot.get() == card => slot.remove(),
                _ => return Err(SimulationError::InvalidPatch("move card slot mismatch")),
            };
            deck.insert(*dst, moved);
            Ok(())
        }
        StatePatch::RemoveCard { position, card } => {
            let deck = &mut state
                .battle_resources
                .cards
                .as_mut()
                .ok_or(SimulationError::InvalidPatch("missing deck"))?
                .deck;
            match (forward, deck.entry(*position)) {
                (true, Entry::Occupied(slot)) if slot.get() == card => {
                    slot.remove();
                }
                (true, _) => return Err(SimulationError::InvalidPatch("removed card mismatch")),
                (false, Entry::Vacant(slot)) => {
                    slot.insert(card.clone());
                }
                (false, Entry::Occupied(_)) => {
                    return Err(SimulationError::InvalidPatch("removed card slot occupied"));
                }
            }
            Ok(())
        }
        StatePatch::Prestige(value) => {
            let prestige = &mut state
                .battle_resources
                .cards
                .as_mut()
                .ok_or(SimulationError::InvalidPatch("missing deck"))?
                .prestige;
            value.replace(prestige, forward, "prestige mismatch")
        }
        StatePatch::TheaterAsset {
            inventory,
            index,
            value,
        } => {
            let resources = &mut state.battle_resources;
            let slot = match inventory {
                AssetInventory::PlayerCards => resources
                    .cards
                    .as_mut()
                    .map(|cards| &mut cards.player_assets),
                AssetInventory::Faction(faction) => resources.theater_assets.get_mut(faction),
            }
            .and_then(|entries| entries.get_mut(*index))
            .ok_or(SimulationError::InvalidPatch("missing asset slot"))?;
            value.replace(slot, forward, "theater asset mismatch")
        }
        StatePatch::CardBudget(value) => value.replace(
            state
                .battle_resources
                .cards
                .as_mut()
                .ok_or(SimulationError::InvalidPatch("missing deck"))?,
            forward,
            "card budget mismatch",
        ),
        StatePatch::HqCommandPoints { id, value } => value.replace(
            &mut state
                .hqs
                .get_mut(id)
                .ok_or(SimulationError::InvalidPatch("missing HQ"))?
                .command_points,
            forward,
            "HQ command points mismatch",
        ),
        StatePatch::HqMotorPoolFlag { id, value } => value.replace(
            &mut state
                .hqs
                .get_mut(id)
                .ok_or(SimulationError::InvalidPatch("missing HQ"))?
                .motor_pool_flag,
            forward,
            "HQ motor pool mismatch",
        ),
        StatePatch::UnitMotorPool { id, value } => value.replace(
            &mut state
                .units
                .get_mut(id)
                .ok_or(SimulationError::InvalidPatch("missing unit"))?
                .motor_pool,
            forward,
            "unit motor pool mismatch",
        ),
        StatePatch::HiddenDefense { id, value } => value.replace(
            &mut state
                .units
                .get_mut(id)
                .ok_or(SimulationError::InvalidPatch("missing unit"))?
                .hidden_defense,
            forward,
            "hidden defense mismatch",
        ),
        StatePatch::TruckQueue { faction, value } => value.replace(
            state
                .battle_resources
                .truck_queues
                .get_mut(faction)
                .ok_or(SimulationError::InvalidPatch("missing truck queue"))?,
            forward,
            "truck queue mismatch",
        ),
        StatePatch::SupplyDump { id, value } => {
            value.membership(&mut state.battle_resources.orders.dumps, *id, forward)
        }
        StatePatch::Entrenched { id, value } => {
            value.membership(&mut state.battle_resources.orders.entrenched, *id, forward)
        }
        StatePatch::DefenseOrder { id, value } => {
            value.entry(&mut state.battle_resources.orders.defenses, *id, forward)
        }
        StatePatch::PendingRepair { edge, value } => {
            value.membership(&mut state.battle_resources.orders.repairing, *edge, forward)
        }
        StatePatch::BattleResources(value) => {
            value.replace(&mut state.battle_resources, forward, "resources mismatch")
        }
        StatePatch::Turn(value) => value.replace(&mut state.turn, forward, "turn mismatch"),
        StatePatch::Rng(value) => value.replace(&mut state.rng, forward, "rng mismatch"),
    }
}

/// `change_one` must check its precondition before mutating and change only the
/// recorded field. The delta is therefore its own rollback log, including when
/// several patches target the same field. Publish the revision only on success.
pub(crate) fn apply_delta(
    state: &mut GameState,
    delta: &StateDelta,
) -> Result<(), SimulationError> {
    if state.revision != delta.before_revision {
        return Err(SimulationError::StaleCommand {
            expected: delta.before_revision,
            actual: state.revision,
        });
    }
    if delta.before_revision.checked_add(1) != Some(delta.after_revision) {
        return Err(SimulationError::InvalidPatch("revision increment"));
    }
    for (i, patch) in delta.patches.iter().enumerate() {
        if let Err(err) = change_one(state, patch, true) {
            for applied in delta.patches[..i].iter().rev() {
                change_one(state, applied, false).expect("just-applied patch is reversible");
            }
            return Err(err);
        }
    }
    state.revision = delta.after_revision;
    Ok(())
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Only simulation fixtures undo a committed delta.")
)]
pub(crate) fn undo_delta(state: &mut GameState, delta: &StateDelta) -> Result<(), SimulationError> {
    if state.revision != delta.after_revision {
        return Err(SimulationError::StaleCommand {
            expected: delta.after_revision,
            actual: state.revision,
        });
    }
    if delta.before_revision.checked_add(1) != Some(delta.after_revision) {
        return Err(SimulationError::InvalidPatch("revision increment"));
    }
    for (i, patch) in delta.patches.iter().enumerate().rev() {
        if let Err(err) = change_one(state, patch, false) {
            for undone in &delta.patches[i + 1..] {
                change_one(state, undone, true).expect("just-undone patch is replayable");
            }
            return Err(err);
        }
    }
    state.revision = delta.before_revision;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use uoc_domain::{FactionId, PhaseKind};
    use uoc_spatial::HexMap;
    fn sample() -> GameState {
        GameState::empty_for_tests(
            Arc::new(HexMap::empty_for_tests()),
            TurnState {
                turn: 1,
                phase_index: 0,
                active_faction: FactionId(1),
                phase_kind: PhaseKind::Playing,
                action_ordinal: 0,
            },
        )
    }

    #[test]
    fn scenario_edits_restore_absent_entries_and_unknown_weather() {
        let hex = HexId(2);
        let source = SupplySourceState {
            declaration_order: 0,
            id: SupplySourceId(7),
            at: hex,
            faction: FactionId(1),
            source_kind: uoc_scenario::supply_sources::SourceKind::Truck,
            value: 80,
        };
        let asset = PrepositionedAssetState {
            id: AssetId(3),
            at: Some(hex),
            kind: "fixture".into(),
        };
        let snow = WeatherState {
            per_hex: [(hex, WeatherKind::Snow)].into(),
        };
        crate::test_support::round_trip_patches(
            &mut sample(),
            |state| {
                vec![
                    StatePatch::SupplySource {
                        id: source.id,
                        value: Change {
                            before: None,
                            after: Some(source.clone()),
                        },
                    },
                    StatePatch::PrepositionedAsset {
                        id: asset.id,
                        value: Change {
                            before: None,
                            after: Some(asset.clone()),
                        },
                    },
                    StatePatch::DestroyedHex {
                        hex,
                        value: Change {
                            before: false,
                            after: true,
                        },
                    },
                    StatePatch::Weather(Change {
                        before: state.weather.clone(),
                        after: snow.clone(),
                    }),
                ]
            },
            |state, _| {
                assert_eq!(state.supply_sources.get(&source.id), Some(&source));
                assert_eq!(state.prepositioned_assets.get(&asset.id), Some(&asset));
                assert!(state.infrastructure.destroyed_hexes.contains(&hex));
                assert_eq!(state.weather, snow);
            },
        );
    }

    #[test]
    fn aggregate_and_queue_edits_roll_back_in_both_directions() {
        use uoc_logistics::trucks::TruckQueue;
        let mut state = sample();
        let original = state.clone();
        let faction = FactionId(1);
        let queue = |count| TruckQueue::from_slots(vec![count]);
        let mut staged = state.battle_resources.clone();
        staged.truck_queues.insert(faction, queue(2));
        let delta = |expected| StateDelta {
            before_revision: 0,
            after_revision: 1,
            patches: vec![
                StatePatch::battle_resources(Change {
                    before: original.battle_resources.clone(),
                    after: staged.clone(),
                }),
                StatePatch::TruckQueue {
                    faction,
                    value: Change {
                        before: queue(expected),
                        after: queue(1),
                    },
                },
            ],
        };

        // A stale queue edit must roll back the preceding resource replacement.
        assert_eq!(
            apply_delta(&mut state, &delta(3)),
            Err(SimulationError::InvalidPatch("truck queue mismatch"))
        );
        assert_eq!(state, original);

        let valid = delta(2);
        apply_delta(&mut state, &valid).unwrap();
        assert_eq!(state.battle_resources.truck_queues[&faction], queue(1));
        // A stale resource snapshot must replay the queue edit it just undid.
        state.battle_resources.arty_prep = true;
        let inconsistent = state.clone();
        assert_eq!(
            undo_delta(&mut state, &valid),
            Err(SimulationError::InvalidPatch("resources mismatch"))
        );
        assert_eq!(state, inconsistent);
        state.battle_resources.arty_prep = false;
        undo_delta(&mut state, &valid).unwrap();
        assert_eq!(state, original);
    }

    #[test]
    fn queue_mismatch_rolls_back_prior_order_edits_even_when_queue_is_absent() {
        use uoc_logistics::trucks::TruckQueue;
        let faction = FactionId(1);
        let id = UnitId(3);
        let delta = StateDelta {
            before_revision: 0,
            after_revision: 1,
            patches: vec![
                StatePatch::SupplyDump {
                    id,
                    value: Change {
                        before: false,
                        after: true,
                    },
                },
                StatePatch::TruckQueue {
                    faction,
                    value: Change {
                        before: TruckQueue::from_slots(vec![2]),
                        after: TruckQueue::from_slots(vec![1]),
                    },
                },
            ],
        };
        for slots in [None, Some(vec![3])] {
            let mut state = sample();
            state.battle_resources.truck_queues.clear();
            if let Some(slots) = slots {
                state
                    .battle_resources
                    .truck_queues
                    .insert(faction, TruckQueue::from_slots(slots));
            }
            let before = state.clone();
            assert!(matches!(
                apply_delta(&mut state, &delta),
                Err(SimulationError::InvalidPatch(_))
            ));
            assert_eq!(state, before);
        }
    }

    #[test]
    fn failed_undo_replays_queue_and_order_changes_in_forward_order() {
        use uoc_domain::ActionKind::{NoRetreat, Rearguard};
        use uoc_logistics::trucks::TruckQueue;
        let mut state = sample();
        let faction = FactionId(1);
        let id = UnitId(3);
        let edge = HexEdge::new(HexId(1), HexId(2)).unwrap();
        let queue = TruckQueue::from_slots(vec![2]);
        state
            .battle_resources
            .truck_queues
            .insert(faction, queue.clone());
        state.battle_resources.orders.defenses.insert(id, NoRetreat);
        let before = state.clone();
        let delta = StateDelta {
            before_revision: 0,
            after_revision: 1,
            patches: vec![
                StatePatch::DefenseOrder {
                    id,
                    value: Change {
                        before: Some(NoRetreat),
                        after: Some(Rearguard),
                    },
                },
                StatePatch::PendingRepair {
                    edge,
                    value: Change {
                        before: false,
                        after: true,
                    },
                },
                StatePatch::Entrenched {
                    id,
                    value: Change {
                        before: false,
                        after: true,
                    },
                },
                StatePatch::TruckQueue {
                    faction,
                    value: Change {
                        before: queue,
                        after: TruckQueue::from_slots(vec![1]),
                    },
                },
            ],
        };
        apply_delta(&mut state, &delta).unwrap();
        state.battle_resources.orders.defenses.remove(&id);
        let inconsistent = state.clone();
        assert!(matches!(
            undo_delta(&mut state, &delta),
            Err(SimulationError::InvalidPatch(_))
        ));
        assert_eq!(state, inconsistent);
        state.battle_resources.orders.defenses.insert(id, Rearguard);
        undo_delta(&mut state, &delta).unwrap();
        assert_eq!(state, before);
    }

    #[test]
    fn bridge_and_city_patches_round_trip_with_revision() {
        let mut state = sample();
        let before = state.clone();
        let edge = HexEdge::new(HexId(1), HexId(2)).unwrap();
        let delta = StateDelta {
            before_revision: 0,
            after_revision: 1,
            patches: vec![
                StatePatch::PontoonBridge {
                    edge,
                    value: Change {
                        before: None,
                        after: Some(false),
                    },
                },
                StatePatch::RuinedCity {
                    hex: HexId(2),
                    value: Change {
                        before: false,
                        after: true,
                    },
                },
            ],
        };
        apply_delta(&mut state, &delta).unwrap();
        assert_eq!(
            state.infrastructure.pontoon_bridges.get(&edge),
            Some(&false)
        );
        assert!(state.infrastructure.ruined_cities.contains(&HexId(2)));
        undo_delta(&mut state, &delta).unwrap();
        assert_eq!(state, before);
    }
    #[test]
    fn apply_undo_roundtrip() {
        let mut state = sample();
        let original = state.clone();
        let old = state.turn().clone();
        let mut new = old.clone();
        new.action_ordinal += 1;
        let delta = StateDelta {
            before_revision: 0,
            after_revision: 1,
            patches: vec![StatePatch::Turn(Change {
                before: old,
                after: new,
            })],
        };
        apply_delta(&mut state, &delta).unwrap();
        undo_delta(&mut state, &delta).unwrap();
        assert_eq!(state, original);
    }
    #[test]
    fn owner_none_roundtrip_restores_absence() {
        let mut state = sample();
        let original = state.clone();
        let delta = StateDelta {
            before_revision: 0,
            after_revision: 1,
            patches: vec![StatePatch::Owner {
                hex: HexId(7),
                value: Change {
                    before: None,
                    after: Some(Some(FactionId(2))),
                },
            }],
        };
        apply_delta(&mut state, &delta).unwrap();
        undo_delta(&mut state, &delta).unwrap();
        assert_eq!(state, original);
    }
    #[test]
    fn failed_undo_replays_overlapping_suffix_in_order() {
        let mut state = sample();
        state.revision = 1;
        let hex = HexId(7);
        let owned = Some(Some(FactionId(1)));
        state.ownership.hex_owner.insert(hex, Some(FactionId(1)));
        let before = state.clone();
        let owner = |before, after| StatePatch::Owner {
            hex,
            value: Change { before, after },
        };
        let delta = StateDelta {
            before_revision: 0,
            after_revision: 1,
            patches: vec![
                owner(None, owned), // wrong: the suffix starts with an absent entry
                owner(None, Some(None)),
                owner(Some(None), owned),
            ],
        };
        assert_eq!(
            undo_delta(&mut state, &delta),
            Err(SimulationError::InvalidPatch("old value mismatch"))
        );
        assert_eq!(state, before);
    }
    #[test]
    fn invalid_patch_is_atomic() {
        let mut state = sample();
        let original = state.clone();
        let old = state.turn().clone();
        let mut new = old.clone();
        new.action_ordinal += 1;
        let bad_delta = StateDelta {
            before_revision: 0,
            after_revision: 1,
            patches: vec![
                StatePatch::Turn(Change {
                    before: old.clone(),
                    after: new,
                }),
                StatePatch::Turn(Change {
                    before: old.clone(),
                    after: old,
                }),
            ],
        };
        assert!(apply_delta(&mut state, &bad_delta).is_err());
        assert_eq!(state, original);
    }
}
