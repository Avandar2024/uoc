//! Internal adapter from authoritative control state to typed supply search.
//!
//! `state/game/decompiled_route_positions.py:8-11` filters to the routing
//! faction's owned, positionable neighbors. `state/gamelike/decompiled_gamelike.py:900-907`
//! defines positionability as playable and not sea. This adapter applies the
//! first two predicates; the provided complete edge policy MUST handle sea,
//! terrain, dynamic weather, bridges, cities and stragglers. No such complete
//! production policy is available yet.
use crate::{GameState, SimulationError};
use std::collections::BTreeMap;
use uoc_domain::{FactionId, HexEdge, HexId};
use uoc_logistics::{
    LogisticsError,
    supply_label::{SupplyLabel, SupplyStep},
    supply_search::{SupplyFieldValue, SupplyStepPolicy, search_supply_field},
};
use uoc_scenario::terrain_supply::TerrainSupplyTable;
use uoc_spatial::legacy_grid::LegacyTerrainGrid;
use uoc_spatial::topology::CsrTopology;

/// Static positionability gate; the caller's policy resolves dynamic facts.
pub(crate) struct TerrainPositionPolicy<'a> {
    pub terrain: &'a LegacyTerrainGrid,
    pub table: &'a TerrainSupplyTable,
    pub inner: &'a dyn SupplyStepPolicy,
}

impl SupplyStepPolicy for TerrainPositionPolicy<'_> {
    fn step(
        &self,
        from: HexId,
        to: HexId,
        edge: HexEdge,
    ) -> Result<Option<SupplyStep>, LogisticsError> {
        let code = self
            .terrain
            .code_at(to)
            .map_err(|_| LogisticsError::InvalidNetwork {
                reason: "terrain coordinate is invalid",
            })?
            .ok_or(LogisticsError::InvalidNetwork {
                reason: "terrain is undefined",
            })?;
        let properties = self
            .table
            .properties(code)
            .ok_or(LogisticsError::InvalidNetwork {
                reason: "terrain classification is unknown",
            })?;
        if properties.sea {
            return Ok(None);
        }
        self.inner.step(from, to, edge)
    }
}

struct ControlledSteps<'a> {
    state: &'a GameState,
    faction: FactionId,
    complete_policy: &'a dyn SupplyStepPolicy,
}

impl SupplyStepPolicy for ControlledSteps<'_> {
    fn step(
        &self,
        from: HexId,
        to: HexId,
        edge: HexEdge,
    ) -> Result<Option<SupplyStep>, LogisticsError> {
        if !self.state.static_map.has_hex(to) {
            return Err(LogisticsError::InvalidNetwork {
                reason: "supply topology references an unknown hex",
            });
        }
        if !self.state.playable_hexes.contains(&to) {
            return Ok(None);
        }
        let owner =
            self.state
                .ownership
                .hex_owner
                .get(&to)
                .ok_or(LogisticsError::InvalidNetwork {
                    reason: "supply ownership is unknown",
                })?;
        if *owner != Some(self.faction) {
            return Ok(None);
        }
        self.complete_policy.step(from, to, edge)
    }
}

/// This is deliberately internal: exposing a raw field would leak hidden
/// ownership. The caller owns full rule inputs and must supply a complete
/// policy and source seeds; this function neither guesses sources nor mutates
/// state or caches. An error never returns a partial field.
pub(crate) fn search_controlled_supply(
    state: &GameState,
    faction: FactionId,
    topology: &CsrTopology,
    seeds: &[(HexId, SupplyLabel)],
    complete_policy: &dyn SupplyStepPolicy,
    max_candidates: usize,
) -> Result<BTreeMap<HexId, SupplyFieldValue>, SimulationError> {
    if !state.factions.contains_key(&faction) {
        return Err(SimulationError::InvariantViolation {
            reason: "supply faction is not in the battle",
        });
    }
    let policy = ControlledSteps {
        state,
        faction,
        complete_policy,
    };
    Ok(search_supply_field(
        topology,
        seeds,
        &policy,
        max_candidates,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uoc_logistics::supply_label::SupplyMovementCost;

    struct OpenLand;
    impl SupplyStepPolicy for OpenLand {
        fn step(
            &self,
            _: HexId,
            _: HexId,
            _: HexEdge,
        ) -> Result<Option<SupplyStep>, LogisticsError> {
            Ok(Some(SupplyStep::new(SupplyMovementCost::points(1), 0)))
        }
    }
    fn state() -> GameState {
        crate::bootstrap::state_from_scenario(&uoc_scenario::fixtures::synthetic_duel()).unwrap()
    }
    #[test]
    fn authoritative_ownership_and_playable_mask_gate_search() {
        let mut state = state();
        let topology = state.static_map.to_topology().unwrap();
        let seeds = [(HexId(1), SupplyLabel::start(3, 0))];
        state
            .ownership
            .hex_owner
            .insert(HexId(2), Some(FactionId(1)));
        state
            .ownership
            .hex_owner
            .insert(HexId(4), Some(FactionId(1)));
        state.playable_hexes.remove(&HexId(4));
        let before = state.clone();
        let field =
            search_controlled_supply(&state, FactionId(1), &topology, &seeds, &OpenLand, 20)
                .unwrap();
        assert!(field.contains_key(&HexId(2)));
        assert!(!field.contains_key(&HexId(3))); // enemy
        assert!(!field.contains_key(&HexId(4))); // not playable
        assert_eq!(state, before);
        state.playable_hexes.insert(HexId(4));
        assert!(
            search_controlled_supply(&state, FactionId(1), &topology, &seeds, &OpenLand, 20)
                .unwrap()
                .contains_key(&HexId(4))
        );
    }
    #[test]
    fn unknown_ownership_and_invalid_factions_fail_without_mutation() {
        let mut state = state();
        let topology = state.static_map.to_topology().unwrap();
        let seeds = [(HexId(1), SupplyLabel::start(2, 0))];
        state.ownership.hex_owner.remove(&HexId(2));
        let before = state.clone();
        assert!(matches!(
            search_controlled_supply(&state, FactionId(1), &topology, &seeds, &OpenLand, 20),
            Err(SimulationError::Logistics(
                LogisticsError::InvalidNetwork { .. }
            ))
        ));
        assert!(matches!(
            search_controlled_supply(&state, FactionId(9), &topology, &seeds, &OpenLand, 20),
            Err(SimulationError::InvariantViolation { .. })
        ));
        assert_eq!(state, before);
    }

    #[test]
    #[ignore = "requires UOC_SCENARIO_DIR for installed tutorial_5"]
    fn installed_initial_control_drives_owned_search() {
        use std::{collections::BTreeMap, path::PathBuf};
        use uoc_logistics::supply_search::DestinationSupplyPolicy;
        use uoc_spatial::{
            HexCoord, HexMap, TerrainCell,
            legacy_grid::{LegacyGrid, LegacyUv},
        };
        let dir =
            PathBuf::from(std::env::var_os("UOC_SCENARIO_DIR").expect("set UOC_SCENARIO_DIR"));
        let grid = LegacyGrid::new(80, 69, 10_000).unwrap();
        let mut cells = BTreeMap::new();
        for u in 0..80 {
            for v in 0..69 {
                let id = grid.id(LegacyUv { u, v }).unwrap();
                cells.insert(
                    id,
                    TerrainCell {
                        id,
                        coord: HexCoord {
                            u: u as i32,
                            v: v as i32,
                        },
                        terrain_tag: "synthetic-open-land".into(),
                        elevation: 0,
                    },
                );
            }
        }
        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        scenario.map = HexMap::from_parts(cells, BTreeMap::new()).unwrap();
        scenario.initial_units.clear();
        scenario.initial_fow.clear();
        let control = uoc_scenario::initial_control::InitialControl::read_npz(
            grid,
            &scenario.turn_sequence,
            std::fs::File::open(dir.join("playable.npz")).unwrap(),
            std::fs::File::open(dir.join("own.npz")).unwrap(),
        )
        .unwrap();
        control.apply_to(&mut scenario).unwrap();
        let state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        let faction = FactionId(1);
        let owned = |id: HexId| {
            state.playable_hexes.contains(&id)
                && state.ownership.hex_owner.get(&id) == Some(&Some(faction))
        };
        let seed = state
            .playable_hexes
            .iter()
            .copied()
            .find(|id| {
                owned(*id)
                    && grid
                        .neighbors(*id)
                        .unwrap()
                        .into_iter()
                        .flatten()
                        .any(owned)
            })
            .unwrap();
        let costs = state
            .static_map
            .cells()
            .keys()
            .map(|id| (*id, Some(SupplyStep::new(SupplyMovementCost::points(1), 0))))
            .collect();
        let field = search_controlled_supply(
            &state,
            faction,
            &grid.topology().unwrap(),
            &[(seed, SupplyLabel::start(3, 0))],
            &DestinationSupplyPolicy::new(costs),
            2000,
        )
        .unwrap();
        assert!(field.len() > 1);
        assert!(field.keys().copied().all(owned));
    }
}
