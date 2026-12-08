//! Retain static facts only. Ownership, HQ origin, weather and usable bridges
//! belong to the current committed battle, never to the bootstrap area.
use super::*;
use uoc_domain::HqId;
use uoc_logistics::supply_cost::Traffic;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HqNetwork {
    pub(super) topology: CsrTopology,
    pub(super) destinations: BTreeMap<HexId, (TerrainMovement, Relief)>,
    pub(super) crossings: BTreeMap<HexEdge, (Barrier, Traffic)>,
    pub(crate) ranges: BTreeMap<HqId, u32>,
}
#[cfg(test)]
impl HqNetwork {
    pub(crate) fn river_fixture(state: &GameState, id: HqId, edge: HexEdge) -> Self {
        Self {
            topology: state.map().to_topology().unwrap(),
            destinations: [(edge.high, (TerrainMovement::Points(1), Relief::Other))].into(),
            crossings: [(edge, (Barrier::MajorRiver, Traffic::None))].into(),
            ranges: [(id, 1)].into(),
        }
    }
}
impl HqNetwork {
    pub(crate) fn load(
        topology: CsrTopology,
        layers: &uoc_scenario::scenario_rasters::ScenarioRasters,
        table: &TerrainSupplyTable,
        ranges: BTreeMap<HqId, u32>,
    ) -> Result<Self, LogisticsError> {
        let mut destinations = BTreeMap::new();
        let mut crossings = BTreeMap::new();
        for &id in &layers.control.playable_hexes {
            let properties = layers
                .terrain
                .code_at(id)
                .ok()
                .flatten()
                .and_then(|code| table.properties(code))
                .ok_or(LogisticsError::InvalidNetwork {
                    reason: "missing playable HQ terrain",
                })?;
            if properties.sea || properties.movement == TerrainSupplyCost::Blocked {
                continue;
            }
            destinations.insert(
                id,
                (movement(properties.movement), relief(properties.relief)),
            );
        }
        for &id in destinations.keys() {
            for (next, edge) in topology
                .neighbors(id)
                .ok_or(LogisticsError::InvalidNetwork {
                    reason: "HQ terrain outside topology",
                })?
            {
                if let Entry::Vacant(row) = crossings.entry(edge) {
                    row.insert(static_edge_features(
                        layers.vectors.edge(id, next).map_err(|_| {
                            LogisticsError::InvalidNetwork {
                                reason: "unknown HQ crossing",
                            }
                        })?,
                    )?);
                }
            }
        }
        Ok(Self {
            topology,
            destinations,
            crossings,
            ranges,
        })
    }
    pub(crate) fn area(
        &self,
        state: &GameState,
        hq: &crate::HqState,
        range: u32,
    ) -> Result<BTreeSet<HexId>, LogisticsError> {
        let Some(origin) = hq.at else {
            return Ok(Default::default());
        };
        route_hq_area(&self.topology, origin, range, |_, to, edge| {
            let Some(&(terrain, relief)) = self.destinations.get(&to) else {
                return Ok(None);
            };
            if !controlled_destination(state, hq.faction, to)? {
                return Ok(None);
            }
            let &(barrier, traffic) =
                self.crossings
                    .get(&edge)
                    .ok_or(LogisticsError::InvalidNetwork {
                        reason: "unknown HQ crossing",
                    })?;
            let bridge = route_bridge(&StateInfrastructure(state), barrier, edge)?;
            Ok(Some(uoc_logistics::hq_area::HqAreaEdge {
                terrain,
                relief,
                barrier,
                traffic,
                bridge,
                weather: supply_weather(state, to)?,
            }))
        })
    }
}
