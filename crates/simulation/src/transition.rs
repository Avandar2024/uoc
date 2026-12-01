//! Reversible, transactional patches. No gameplay rules are implemented here.
use crate::SimulationError;
use crate::state::*;
use std::collections::BTreeSet;
use uoc_domain::{
    AssetId, DomainEvent, FactionId, HexEdge, HexId, HqId, ObjectiveId, SupplyHubId,
    SupplySourceId, UnitId,
};

/// None is absence and Some is the full value; supports create/change/remove.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Change<T> {
    pub before: T,
    pub after: T,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StatePatch {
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
    SupplySource {
        id: SupplySourceId,
        value: Change<Option<SupplySourceState>>,
    },
    Stragglers {
        hex: HexId,
        value: Change<Option<StragglersState>>,
    },
    PrepositionedAsset {
        id: AssetId,
        value: Change<Option<PrepositionedAssetState>>,
    },
    HiddenHexes {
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
    DestroyedHex {
        hex: HexId,
        value: Change<bool>,
    },
    PontoonBridge {
        edge: HexEdge,
        value: Change<Option<bool>>,
    },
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
    ActionHistory(Change<Vec<ActionRecord>>),
    Weather(Change<WeatherState>),
    BattleResources(Change<BattleResources>),
    Turn(Change<TurnState>),
    Rng(Change<DeterministicRandomState>),
    // Immutable per-battle fields (static map, turn sequence, deployment flags, num_turns,
    // initial hub-data completeness)
    // are intentionally not patchable; they are validated once at bootstrap.
}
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
/// ```compile_fail
/// use uoc_simulation::StateDelta;
/// let illegal = StateDelta { before_revision: 0, after_revision: 1, patches: vec![] };
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transition {
    pub(crate) command: crate::session::IssuedCommand,
    pub(crate) delta: StateDelta,
    pub(crate) events: Vec<DomainEvent>,
}
impl Transition {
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

fn patch_option<K: Ord + Copy, V: Clone + PartialEq>(
    map: &mut std::collections::BTreeMap<K, V>,
    id: K,
    expected: &Option<V>,
    replacement: &Option<V>,
) -> Result<(), SimulationError> {
    if map.get(&id).cloned() != *expected {
        return Err(SimulationError::InvalidPatch("old value mismatch"));
    }
    match replacement {
        Some(v) => {
            map.insert(id, v.clone());
        }
        None => {
            map.remove(&id);
        }
    }
    Ok(())
}
fn patch_set<T: Ord + Copy>(
    set: &mut BTreeSet<T>,
    id: T,
    expected: bool,
    replacement: bool,
) -> Result<(), SimulationError> {
    if set.contains(&id) != expected {
        return Err(SimulationError::InvalidPatch("set membership mismatch"));
    }
    if replacement {
        set.insert(id);
    } else {
        set.remove(&id);
    }
    Ok(())
}
fn change_one(
    state: &mut GameState,
    change: &StatePatch,
    forward: bool,
) -> Result<(), SimulationError> {
    match change {
        StatePatch::Unit { id, value } => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            patch_option(&mut state.units, *id, a, b)
        }
        StatePatch::Hq { id, value } => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            patch_option(&mut state.hqs, *id, a, b)
        }
        StatePatch::Objective { id, value } => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            patch_option(&mut state.objectives, *id, a, b)
        }
        StatePatch::SupplyHub { id, value } => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            patch_option(&mut state.supply_hubs, *id, a, b)
        }
        StatePatch::SupplySource { id, value } => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            patch_option(&mut state.supply_sources, *id, a, b)
        }
        StatePatch::Stragglers { hex, value } => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            patch_option(&mut state.stragglers, *hex, a, b)
        }
        StatePatch::PrepositionedAsset { id, value } => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            patch_option(&mut state.prepositioned_assets, *id, a, b)
        }
        StatePatch::HiddenHexes { faction, value } => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            patch_option(&mut state.visibility.hidden_hexes, *faction, a, b)
        }
        StatePatch::IntelMarkers { faction, value } => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            patch_option(&mut state.visibility.intel_markers, *faction, a, b)
        }
        StatePatch::DestroyedBridge { edge, value } => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            patch_set(&mut state.infrastructure.destroyed_bridges, *edge, *a, *b)
        }
        StatePatch::DestroyedHex { hex, value } => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            patch_set(&mut state.infrastructure.destroyed_hexes, *hex, *a, *b)
        }
        StatePatch::PontoonBridge { edge, value } => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            patch_option(&mut state.infrastructure.pontoon_bridges, *edge, a, b)
        }
        StatePatch::RuinedCity { hex, value } => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            patch_set(&mut state.infrastructure.ruined_cities, *hex, *a, *b)
        }
        StatePatch::Owner { hex, value } => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            patch_option(&mut state.ownership.hex_owner, *hex, a, b)
        }
        StatePatch::Faction { id, value } => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            patch_option(&mut state.factions, *id, a, b)
        }
        StatePatch::ActionHistory(value) => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            if state.action_history != *a {
                return Err(SimulationError::InvalidPatch("action history mismatch"));
            }
            state.action_history = b.clone();
            Ok(())
        }
        StatePatch::Weather(value) => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            if state.weather != *a {
                return Err(SimulationError::InvalidPatch("weather mismatch"));
            }
            state.weather = b.clone();
            Ok(())
        }
        StatePatch::BattleResources(value) => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            if state.battle_resources != *a {
                return Err(SimulationError::InvalidPatch("resources mismatch"));
            }
            state.battle_resources = b.clone();
            Ok(())
        }
        StatePatch::Turn(value) => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            if state.turn != *a {
                return Err(SimulationError::InvalidPatch("turn mismatch"));
            }
            state.turn = b.clone();
            Ok(())
        }
        StatePatch::Rng(value) => {
            let (a, b) = if forward {
                (&value.before, &value.after)
            } else {
                (&value.after, &value.before)
            };
            if state.rng != *a {
                return Err(SimulationError::InvalidPatch("rng mismatch"));
            }
            state.rng = b.clone();
            Ok(())
        }
    }
}

/// Atomic despite a mixed patch sequence: apply on a private clone, commit only on success.
/// This is a correctness baseline; the future journal implementation can remove the clone.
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
    let mut candidate = state.clone();
    for patch in &delta.patches {
        change_one(&mut candidate, patch, true)?;
    }
    candidate.revision = delta.after_revision;
    *state = candidate;
    Ok(())
}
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
    let mut candidate = state.clone();
    for patch in delta.patches.iter().rev() {
        change_one(&mut candidate, patch, false)?;
    }
    candidate.revision = delta.before_revision;
    *state = candidate;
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
