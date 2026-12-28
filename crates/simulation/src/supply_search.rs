//! Internal adapter from authoritative control state to typed supply search.
//!
//! `state/game/decompiled_route_positions.py:8-11` filters to the routing
//! faction's owned, positionable neighbors. `state/gamelike/decompiled_gamelike.py:900-907`
//! defines positionability as playable and not sea. This adapter applies the
//! first two predicates; the provided complete edge policy MUST handle sea,
//! terrain, dynamic weather, bridges, cities and stragglers. No such complete
//! production policy is available yet.
mod hq_network;
use crate::{GameState, SimulationError, SupplySourceState};
pub(crate) use hq_network::HqNetwork;
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque, btree_map::Entry},
};
use uoc_domain::{FactionId, HexEdge, HexId, SupplyHubId};
use uoc_logistics::{
    LogisticsError,
    supply_certificate::search_certified_supply_field,
    supply_cost::{
        Barrier, Bridge, Relief, SupplyCostParameters, SupplyEdgeFacts, TerrainMovement, Weather,
        calculate_supply_step, static_edge_features,
    },
    supply_label::{SupplyLabel, SupplyStep, advance_rail_label},
    supply_network::{
        SupplyDeficit, hub_seed_disruption, merge_road_metrics, next_bounded_distance,
        next_road_distance, rail_edge_disruption, road_upstream_disruption, source_seed_disruption,
    },
    supply_search::{SupplyFieldValue, SupplyStepPolicy},
};
use uoc_scenario::{
    supply_config::SupplyConfig,
    supply_sources::SourceKind,
    terrain_supply::{TerrainRelief, TerrainSupplyCost, TerrainSupplyTable},
};
use uoc_spatial::legacy_grid::{LegacyTerrainGrid, LegacyVectorGrid};
use uoc_spatial::topology::CsrTopology;

/// Phase eligibility follows `decompiled_gamelike.py:514–518`.
/// Preserve source identity through filtering. Router seed construction is separate.
pub(crate) fn active_supply_sources(
    state: &GameState,
    phase: usize,
) -> Result<Vec<&SupplySourceState>, SimulationError> {
    let faction = state
        .turn_sequence
        .get(phase)
        .ok_or(SimulationError::InvariantViolation {
            reason: "supply phase is not in the battle",
        })?;
    if !state.supply_sources_complete() {
        return Err(LogisticsError::InvalidNetwork {
            reason: "supply source inventory is unknown",
        }
        .into());
    }
    let mut sources = Vec::new();
    for source in state
        .supply_sources()
        .values()
        .filter(|source| &source.faction == faction)
    {
        if source.source_kind == SourceKind::Ship {
            sources.push(source);
            continue;
        }
        let owner =
            state
                .ownership
                .hex_owner
                .get(&source.at)
                .ok_or(LogisticsError::InvalidNetwork {
                    reason: "supply source ownership is unknown",
                })?;
        if owner.is_none() || owner.as_ref() == Some(faction) {
            sources.push(source);
        }
    }
    sources.sort_unstable_by_key(|source| source.declaration_order);
    Ok(sources)
}

/// Select the last eligible declaration at each hex, visiting hexes in the
/// order of their first eligible declaration.
pub(crate) fn router_supply_sources(
    state: &GameState,
    phase: usize,
) -> Result<Vec<&SupplySourceState>, SimulationError> {
    let mut positions = BTreeMap::new();
    let mut selected = Vec::new();
    for source in active_supply_sources(state, phase)? {
        let next = selected.len();
        let position = *positions.entry(source.at).or_insert(next);
        if position == next {
            selected.push(source);
        } else {
            selected[position] = source;
        }
    }
    Ok(selected)
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SupplySourceSeed {
    pub(crate) at: HexId,
    pub(crate) label: SupplyLabel,
    kind: SourceKind,
}

impl SupplySourceSeed {
    fn on_rail(&self) -> bool {
        matches!(self.kind, SourceKind::Rail | SourceKind::Port)
    }

    fn connects_road(&self) -> bool {
        matches!(
            self.kind,
            SourceKind::Rail | SourceKind::Port | SourceKind::Truck
        )
    }
}

/// Source entries before rail propagation (legacy router offsets 310–820).
fn supply_source_seeds(
    state: &GameState,
    phase: usize,
    phase_value: u8,
    source_range: u32,
    ruined_city_disruption: u32,
    ship_landings: impl Fn(HexId) -> Result<Vec<HexId>, SimulationError>,
) -> Result<Vec<SupplySourceSeed>, SimulationError> {
    let phase_disruption =
        SupplyDeficit::from_value(i32::from(phase_value)).ok_or(LogisticsError::InvalidInput)?;
    let infrastructure = StateInfrastructure(state);
    let mut seeds = Vec::new();
    for source in router_supply_sources(state, phase)? {
        let source_disruption =
            SupplyDeficit::from_value(source.value).ok_or(LogisticsError::InvalidNetwork {
                reason: "invalid supply source value",
            })?;
        let city_disruption = if infrastructure.ruined_city(source.at)? {
            ruined_city_disruption
        } else {
            0
        };
        let disruption =
            source_seed_disruption(phase_disruption, source_disruption, city_disruption)?;
        if source.source_kind == SourceKind::Ship {
            seeds.extend(
                ship_landings(source.at)?
                    .into_iter()
                    .map(|at| SupplySourceSeed {
                        at,
                        label: SupplyLabel::start(0, disruption),
                        kind: SourceKind::Ship,
                    }),
            );
        } else {
            seeds.push(SupplySourceSeed {
                at: source.at,
                label: SupplyLabel::start(source_range, disruption),
                kind: source.source_kind,
            });
        }
    }
    Ok(seeds)
}

#[cfg(test)]
fn direct_supply_source_seeds(
    state: &GameState,
    phase: usize,
    phase_value: u8,
    source_range: u32,
    ruined_city_disruption: u32,
) -> Result<Vec<SupplySourceSeed>, SimulationError> {
    supply_source_seeds(
        state,
        phase,
        phase_value,
        source_range,
        ruined_city_disruption,
        |_| {
            Err(SimulationError::NotImplemented(
                "ship supply landing positions",
            ))
        },
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TrafficSupplyLabel {
    pub(crate) disruption: u32,
    pub(crate) distance: u32,
}

/// Propagate railway seeds over the typed topology. The caller supplies the
/// rail-edge disruption and river/bridge passability for each directed step.
/// Roots are settled before any frontier node, as in legacy `calculate_route`.
fn propagate_rail_supply(
    state: &GameState,
    phase: usize,
    topology: &CsrTopology,
    seeds: &[SupplySourceSeed],
    rail_edge_cost: impl Fn(HexId, HexId, HexEdge) -> Result<Option<u32>, LogisticsError>,
) -> Result<BTreeMap<HexId, TrafficSupplyLabel>, SimulationError> {
    let faction = state
        .turn_sequence
        .get(phase)
        .ok_or(SimulationError::InvariantViolation {
            reason: "supply phase is not in the battle",
        })?;
    let mut settled = BTreeMap::new();
    let mut frontier = BinaryHeap::new();
    let mut pending = BTreeMap::new();
    let mut enqueue_neighbors = |at,
                                 label: TrafficSupplyLabel,
                                 settled: &BTreeMap<HexId, TrafficSupplyLabel>,
                                 frontier: &mut BinaryHeap<Reverse<(u32, u32, HexId)>>|
     -> Result<(), LogisticsError> {
        let neighbors = topology
            .neighbors(at)
            .ok_or(LogisticsError::InvalidNetwork {
                reason: "rail supply position is outside the topology",
            })?;
        for (to, edge) in neighbors {
            if settled.contains_key(&to) || !state.playable_hexes.contains(&to) {
                continue;
            }
            let owner =
                state
                    .ownership
                    .hex_owner
                    .get(&to)
                    .ok_or(LogisticsError::InvalidNetwork {
                        reason: "rail destination ownership is unknown",
                    })?;
            if owner.as_ref() != Some(faction) {
                continue;
            }
            match state.map().land_sea(to) {
                Some(uoc_spatial::LandSea::Land) => {}
                Some(uoc_spatial::LandSea::Sea) => continue,
                None => {
                    return Err(LogisticsError::InvalidNetwork {
                        reason: "rail destination land or sea classification is unknown",
                    });
                }
            }
            if let Some(cost) = rail_edge_cost(at, to, edge)? {
                let (disruption, distance) =
                    advance_rail_label(label.disruption, label.distance, cost)?;
                let candidate = (disruption, distance);
                let best = pending.entry(to).or_insert((u32::MAX, u32::MAX));
                if candidate < *best {
                    *best = candidate;
                    frontier.push(Reverse((disruption, distance, to)));
                }
            }
        }
        Ok(())
    };

    for seed in seeds.iter().filter(|seed| seed.on_rail()) {
        let label = TrafficSupplyLabel {
            disruption: seed.label.disruption.0,
            distance: 0,
        };
        if settled.insert(seed.at, label).is_some() {
            return Err(LogisticsError::InvalidNetwork {
                reason: "multiple rail supply seeds at the same position",
            }
            .into());
        }
    }
    for (&at, &label) in &settled {
        enqueue_neighbors(at, label, &settled, &mut frontier)?;
    }
    while let Some(Reverse((disruption, distance, at))) = frontier.pop() {
        if let Entry::Vacant(entry) = settled.entry(at) {
            let label = TrafficSupplyLabel {
                disruption,
                distance,
            };
            entry.insert(label);
            enqueue_neighbors(at, label, &settled, &mut frontier)?;
        }
    }
    settled.retain(|hex, _| state.playable_hexes.contains(hex));
    Ok(settled)
}

/// Per-cell weather is authoritative only when explicitly present.
fn supply_weather(state: &GameState, at: HexId) -> Result<Weather, LogisticsError> {
    match state.weather.per_hex.get(&at) {
        Some(crate::WeatherKind::Dry) => Ok(Weather::Dry),
        Some(crate::WeatherKind::Snow) => Ok(Weather::Snow),
        Some(crate::WeatherKind::Mud) => Ok(Weather::Mud),
        None => Err(LogisticsError::InvalidNetwork {
            reason: "supply weather is unknown",
        }),
    }
}

/// `gamelike.py:374-379` compares total steps to `max_stragglers = 3`
/// (`state/decompiled_constants.py:23`); the current state model stores one
/// aggregate per cell. Missing data is empty only for a complete list.
fn supply_blocking_stragglers(state: &GameState, at: HexId) -> Result<bool, LogisticsError> {
    if !state.stragglers_complete {
        return Err(LogisticsError::InvalidNetwork {
            reason: "straggler data is incomplete",
        });
    }
    match state.stragglers.get(&at) {
        None => Ok(false),
        Some(entry) if entry.at != at || !(1..=3).contains(&entry.steps) => {
            Err(LogisticsError::InvalidNetwork {
                reason: "invalid straggler aggregate",
            })
        }
        Some(entry) => Ok(entry.steps >= 3),
    }
}

/// The authoritative map-object subsystem must resolve these live facts.
/// Unknown bridge/city state must be returned as an error, not a default.
pub(crate) trait SupplyInfrastructure {
    fn bridge(&self, edge: HexEdge) -> Result<Bridge, LogisticsError>;
    fn ruined_city(&self, hex: HexId) -> Result<bool, LogisticsError>;
}

/// Supplies map-object facts directly from the sole live state. A missing
/// baseline is an error; empty known sets are distinct from unknown data.
pub(crate) struct StateInfrastructure<'a>(pub &'a GameState);

impl SupplyInfrastructure for StateInfrastructure<'_> {
    fn bridge(&self, edge: HexEdge) -> Result<Bridge, LogisticsError> {
        let baseline =
            self.0
                .map_object_baseline
                .as_ref()
                .ok_or(LogisticsError::InvalidNetwork {
                    reason: "map objects are unknown",
                })?;
        if !self.0.static_map.edges().contains_key(&edge) {
            return Err(LogisticsError::InvalidNetwork {
                reason: "bridge edge is outside the map",
            });
        }
        if baseline.permanent_bridges.contains(&edge) {
            return Ok(if self.0.infrastructure.destroyed_bridges.contains(&edge) {
                Bridge::None
            } else {
                Bridge::Permanent
            });
        }
        Ok(match self.0.infrastructure.pontoon_bridges.get(&edge) {
            Some(false) => Bridge::Pontoon,
            Some(true) | None => Bridge::None,
        })
    }
    fn ruined_city(&self, hex: HexId) -> Result<bool, LogisticsError> {
        let baseline =
            self.0
                .map_object_baseline
                .as_ref()
                .ok_or(LogisticsError::InvalidNetwork {
                    reason: "map objects are unknown",
                })?;
        if !self.0.static_map.has_hex(hex) {
            return Err(LogisticsError::InvalidNetwork {
                reason: "city hex is outside the map",
            });
        }
        Ok(baseline.cities.contains(&hex) && self.0.infrastructure.ruined_cities.contains(&hex))
    }
}

/// Read-only composition of the authoritative battle state and explicitly
/// selected static game data. No cache or additional mutable state is held.
pub(crate) struct BattleEdgePolicy<'a> {
    pub state: &'a GameState,
    pub terrain: &'a LegacyTerrainGrid,
    pub vectors: &'a LegacyVectorGrid,
    pub table: &'a TerrainSupplyTable,
    pub config: &'a SupplyConfig,
    pub infrastructure: &'a dyn SupplyInfrastructure,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HubConnection {
    Direct {
        at: HexId,
        seed: SupplyLabel,
    },
    Road {
        at: HexId,
        seed: SupplyLabel,
        distance: u32,
    },
    Disconnected,
}

/// Only validated static inputs survive bootstrap. Resolve all mutable facts
/// against the command's original state, including bridges and source ownership.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HubRoutes {
    pub(crate) topology: CsrTopology,
    pub(crate) terrain: LegacyTerrainGrid,
    pub(crate) vectors: LegacyVectorGrid,
    pub(crate) table: TerrainSupplyTable,
    pub(crate) config: SupplyConfig,
}

impl HubRoutes {
    pub(crate) fn sites(&self, state: &GameState) -> Result<HubSites, SimulationError> {
        let turn = state.turn();
        if state.turn_sequence().get(turn.phase_index) != Some(&turn.active_faction) {
            return Err(SimulationError::InvariantViolation {
                reason: "active faction does not match the supply phase",
            });
        }
        self.sites_for_phase(state, turn.phase_index)
    }

    pub(crate) fn sites_for_phase(
        &self,
        state: &GameState,
        phase: usize,
    ) -> Result<HubSites, SimulationError> {
        let faction = state
            .turn_sequence()
            .get(phase)
            .ok_or(SimulationError::InvalidPatch("missing supply phase"))?;
        let value = *state
            .battle_resources()
            .phase_supply_values
            .get(faction)
            .ok_or(SimulationError::NotImplemented(
                "effective phase supply value",
            ))?;
        let policy = BattleEdgePolicy {
            state,
            terrain: &self.terrain,
            vectors: &self.vectors,
            table: &self.table,
            config: &self.config,
            infrastructure: &StateInfrastructure(state),
        };
        let network = policy.hub_supply_network(phase, &self.topology, value)?;
        let roots = network
            .rail
            .keys()
            .copied()
            .chain(
                network
                    .sources
                    .iter()
                    .filter(|source| source.connects_road())
                    .map(|source| source.at),
            )
            .collect();
        let connected = network
            .hubs
            .into_iter()
            .filter_map(|(id, connection)| {
                (!matches!(connection, HubConnection::Disconnected)).then_some(id)
            })
            .collect();
        Ok(HubSites {
            connected,
            roots,
            traffic: None,
        })
    }
}

/// Command-local snapshot. Only new sites need the bounded forward search.
/// router_supply.py:231–247, router_traffic.py:36–47. Unlike the reverse
/// hub connection search, each destination must be playable and owned.
pub(crate) struct HubSites {
    pub(crate) connected: BTreeSet<SupplyHubId>,
    roots: BTreeSet<HexId>,
    traffic: Option<BTreeSet<HexId>>,
}
impl HubSites {
    pub(crate) fn reaches(
        &mut self,
        state: &GameState,
        routes: &HubRoutes,
        hex: HexId,
    ) -> Result<bool, SimulationError> {
        if self.roots.contains(&hex) {
            return Ok(true);
        }
        if let Some(cells) = &self.traffic {
            return Ok(cells.contains(&hex));
        }
        let actor = state.turn().active_faction;
        let policy = BattleEdgePolicy {
            state,
            terrain: &routes.terrain,
            vectors: &routes.vectors,
            table: &routes.table,
            config: &routes.config,
            infrastructure: &StateInfrastructure(state),
        };
        let mut seen = self.roots.clone();
        let mut pending: VecDeque<_> = seen.iter().map(|&at| (at, 0)).collect();
        while let Some((from, distance)) = pending.pop_front() {
            let Some(next) =
                next_bounded_distance(distance, routes.config.supply_hub_road_connection)
            else {
                continue;
            };
            let neighbors =
                routes
                    .topology
                    .neighbors(from)
                    .ok_or(LogisticsError::InvalidNetwork {
                        reason: "traffic origin outside topology",
                    })?;
            for (to, edge) in neighbors {
                if !seen.contains(&to)
                    && controlled_destination(state, actor, to)?
                    && policy.road_connection_step(from, to, edge, actor)?
                {
                    seen.insert(to);
                    pending.push_back((to, next));
                }
            }
        }
        Ok(self.traffic.insert(seen).contains(&hex))
    }
}

pub(crate) struct HubSupplyNetwork {
    pub(crate) hubs: BTreeMap<SupplyHubId, HubConnection>,
    pub(crate) rail: BTreeMap<HexId, TrafficSupplyLabel>,
    pub(crate) road: BTreeMap<HexId, TrafficSupplyLabel>,
    sources: Vec<SupplySourceSeed>,
}

impl HubSupplyNetwork {
    /// Legacy router `_calc_field` seeds, before the supply-field search.
    pub(crate) fn field_seeds(&self, source_range: u32) -> Vec<(HexId, SupplyLabel)> {
        let mut seeds = Vec::new();
        if source_range != 0 {
            seeds.extend(
                self.rail
                    .iter()
                    .map(|(&at, rail)| (at, SupplyLabel::start(source_range, rail.disruption))),
            );
            let source_hexes: BTreeSet<_> = self.sources.iter().map(|source| source.at).collect();
            seeds.extend(
                self.road
                    .iter()
                    .filter(|(at, _)| !source_hexes.contains(*at))
                    .map(|(&at, road)| (at, SupplyLabel::start(0, road.disruption))),
            );
        }
        seeds.extend(
            self.sources
                .iter()
                .filter(|source| !source.on_rail())
                .map(|source| (source.at, source.label)),
        );
        seeds.extend(self.hubs.values().filter_map(|hub| match *hub {
            HubConnection::Direct { at, seed } | HubConnection::Road { at, seed, .. } => {
                Some((at, seed))
            }
            HubConnection::Disconnected => None,
        }));
        seeds
    }
}

pub(crate) struct BattleSupplyField {
    pub(crate) network: HubSupplyNetwork,
    pub(crate) cells: BTreeMap<HexId, SupplyFieldValue>,
}

impl BattleEdgePolicy<'_> {
    /// Build the traffic network and supply field against the same immutable battle state.
    /// Roots remain eligible at their declared positions. Only traversed destinations
    /// pass the faction, playability and terrain checks.
    pub(crate) fn compute_supply_field(
        &self,
        phase: usize,
        topology: &CsrTopology,
        phase_supply_value: u8,
        max_candidates: usize,
    ) -> Result<BattleSupplyField, SimulationError> {
        let faction =
            *self
                .state
                .turn_sequence
                .get(phase)
                .ok_or(SimulationError::InvariantViolation {
                    reason: "supply phase is not in the battle",
                })?;
        let network = self.hub_supply_network(phase, topology, phase_supply_value)?;
        let seeds = network.field_seeds(self.config.supply_source_mp);
        let cells =
            search_controlled_supply(self.state, faction, topology, &seeds, self, max_candidates)?;
        Ok(BattleSupplyField { network, cells })
    }

    /// Live rail propagation with the legacy base-network crossing rules.
    pub(crate) fn rail_supply(
        &self,
        phase: usize,
        topology: &CsrTopology,
        seeds: &[SupplySourceSeed],
    ) -> Result<BTreeMap<HexId, TrafficSupplyLabel>, SimulationError> {
        propagate_rail_supply(self.state, phase, topology, seeds, |from, to, edge| {
            self.rail_edge_cost(from, to, edge)
        })
    }

    /// Resolve eligible hubs against the base traffic network.
    pub(crate) fn hub_supply_network(
        &self,
        phase: usize,
        topology: &CsrTopology,
        phase_supply_value: u8,
    ) -> Result<HubSupplyNetwork, SimulationError> {
        let faction =
            self.state
                .turn_sequence
                .get(phase)
                .ok_or(SimulationError::InvariantViolation {
                    reason: "supply phase is not in the battle",
                })?;
        if !self.state.supply_hubs_complete {
            return Err(LogisticsError::InvalidNetwork {
                reason: "supply hub inventory is unknown",
            }
            .into());
        }
        let seeds = supply_source_seeds(
            self.state,
            phase,
            phase_supply_value,
            self.config.supply_source_mp,
            self.config.supply_disruption_destroyed_city,
            |at| {
                self.ship_supply_landings(topology, phase, at)
                    .map_err(SimulationError::from)
            },
        )?;
        let rail = self.rail_supply(phase, topology, &seeds)?;
        let mut road_connections: BTreeMap<_, _> = rail
            .iter()
            .map(|(&at, label)| (at, label.disruption))
            .collect();
        road_connections.extend(
            seeds
                .iter()
                .filter(|seed| seed.connects_road())
                .map(|seed| (seed.at, seed.label.disruption.0)),
        );

        let mut connections = BTreeMap::new();
        let mut road = BTreeMap::new();
        for hub in self
            .state
            .supply_hubs()
            .values()
            .filter(|hub| &hub.faction == faction)
        {
            let owner = self.state.ownership.hex_owner.get(&hub.at).ok_or(
                LogisticsError::InvalidNetwork {
                    reason: "supply hub ownership is unknown",
                },
            )?;
            if owner.as_ref() != Some(faction) {
                continue;
            }
            let (upstream, road_distance) = if let Some(&disruption) = road_connections.get(&hub.at)
            {
                (disruption, None)
            } else if let Some((disruption, distance)) = self.road_connection(
                topology,
                hub.at,
                *faction,
                &road_connections,
                &rail,
                &mut road,
            )? {
                (
                    road_upstream_disruption(
                        disruption,
                        self.config.supply_disruption_upstream_truck,
                    )?,
                    Some(distance),
                )
            } else {
                connections.insert(hub.id, HubConnection::Disconnected);
                continue;
            };
            let range = u32::try_from(hub.trucks)
                .ok()
                .and_then(|trucks| self.config.hub_range(trucks))
                .ok_or(LogisticsError::InvalidNetwork {
                    reason: "invalid supply hub truck count",
                })?;
            let hub_disruption =
                SupplyDeficit::from_value(hub.value).ok_or(LogisticsError::InvalidNetwork {
                    reason: "invalid supply hub value",
                })?;
            let disruption = hub_seed_disruption(upstream, hub_disruption)?;
            let seed = SupplyLabel::start(range, disruption);
            let connection = match road_distance {
                Some(distance) => HubConnection::Road {
                    at: hub.at,
                    seed,
                    distance,
                },
                None => HubConnection::Direct { at: hub.at, seed },
            };
            connections.insert(hub.id, connection);
        }
        Ok(HubSupplyNetwork {
            hubs: connections,
            rail,
            road,
            sources: seeds,
        })
    }

    /// Water-only expansion can end at land. Both the active game phase and
    /// the router phase must own the landing, so off-phase ship queries are empty.
    fn ship_supply_landings(
        &self,
        topology: &CsrTopology,
        phase: usize,
        source: HexId,
    ) -> Result<Vec<HexId>, LogisticsError> {
        use uoc_spatial::LandSea;

        let turn = self.state.turn();
        let range = self.config.supply_ship_distance;
        if phase != turn.phase_index || range == 0 {
            return Ok(Vec::new());
        }
        // VectorMap.is_uv_sea reads the resolved terrain code directly.
        let classification = |at| {
            let code =
                self.terrain
                    .resolved_code_at(at)
                    .map_err(|_| LogisticsError::InvalidNetwork {
                        reason: "ship supply terrain coordinate is invalid",
                    })?;
            let properties = self
                .table
                .properties(code)
                .ok_or(LogisticsError::InvalidNetwork {
                    reason: "ship supply terrain classification is unknown",
                })?;
            Ok::<_, LogisticsError>(if properties.sea {
                LandSea::Sea
            } else {
                LandSea::Land
            })
        };
        let neighbors = |at| {
            topology
                .neighbors(at)
                .ok_or(LogisticsError::InvalidNetwork {
                    reason: "ship supply position is outside the topology",
                })
        };
        if classification(source)? != LandSea::Sea {
            return Ok(Vec::new());
        }
        let mut pending = VecDeque::from([(source, 0)]);
        let mut sea = BTreeSet::from([source]);
        let mut land = BTreeSet::new();
        while let Some((at, distance)) = pending.pop_front() {
            let Some(next_distance) = next_bounded_distance(distance, range) else {
                continue;
            };
            for (to, _) in neighbors(at)? {
                match classification(to)? {
                    LandSea::Sea if sea.insert(to) => pending.push_back((to, next_distance)),
                    LandSea::Land => {
                        land.insert(to);
                    }
                    LandSea::Sea => {}
                }
            }
        }
        let mut landings = Vec::new();
        for at in land {
            let owner =
                self.state
                    .ownership
                    .hex_owner
                    .get(&at)
                    .ok_or(LogisticsError::InvalidNetwork {
                        reason: "ship landing ownership is unknown",
                    })?;
            if *owner != Some(turn.active_faction) {
                continue;
            }
            for (adjacent, _) in neighbors(at)? {
                if !sea.contains(&adjacent) {
                    continue;
                }
                let beach = self
                    .vectors
                    .beach_between(adjacent, at)
                    .map_err(|_| LogisticsError::InvalidNetwork {
                        reason: "ship landing beach lookup failed",
                    })?
                    .ok_or(LogisticsError::InvalidNetwork {
                        reason: "ship landing beach layer is unknown",
                    })?;
                if beach {
                    landings.push(at);
                    break;
                }
            }
        }
        Ok(landings)
    }

    /// Select endpoints whose shortest route does not first pass another endpoint.
    /// Visit each distance layer in legacy UV order, so ties choose the same parent.
    fn road_connection(
        &self,
        topology: &CsrTopology,
        start: HexId,
        faction: FactionId,
        connections: &BTreeMap<HexId, u32>,
        rail: &BTreeMap<HexId, TrafficSupplyLabel>,
        road: &mut BTreeMap<HexId, TrafficSupplyLabel>,
    ) -> Result<Option<(u32, u32)>, LogisticsError> {
        let mut predecessors = BTreeMap::from([(start, start)]);
        let mut frontier = BTreeMap::from([((0, 0), (start, false))]);
        let mut best_disruption = None::<u32>;
        let mut shortest_distance = None;
        for distance in 0..self.config.supply_hub_road_connection {
            let mut next = BTreeMap::new();
            for (_, (from, crossed_connection)) in frontier {
                // one_uplayable admits a non-playable destination but never expands it.
                if !self.state.playable_hexes.contains(&from) {
                    continue;
                }
                let neighbors = topology
                    .neighbors(from)
                    .ok_or(LogisticsError::InvalidNetwork {
                        reason: "hub road position is outside the topology",
                    })?;
                for (to, edge) in neighbors {
                    if predecessors.contains_key(&to)
                        || !self.road_connection_step(from, to, edge, faction)?
                    {
                        continue;
                    }
                    predecessors.insert(to, from);
                    let endpoint = connections.get(&to).copied();
                    if !crossed_connection {
                        if let Some(disruption) = endpoint {
                            best_disruption = Some(
                                best_disruption.map_or(disruption, |best| best.min(disruption)),
                            );
                            shortest_distance.get_or_insert(next_road_distance(distance)?);
                            let mut distance_from_connection =
                                rail.get(&to).map_or(0, |entry| entry.distance);
                            let mut at = from;
                            while at != start {
                                distance_from_connection =
                                    next_road_distance(distance_from_connection)?;
                                let label = TrafficSupplyLabel {
                                    disruption,
                                    distance: distance_from_connection,
                                };
                                road.entry(at)
                                    .and_modify(|prior| {
                                        (prior.disruption, prior.distance) = merge_road_metrics(
                                            (prior.disruption, prior.distance),
                                            (label.disruption, label.distance),
                                        );
                                    })
                                    .or_insert(label);
                                at = *predecessors.get(&at).ok_or(
                                    LogisticsError::InvalidNetwork {
                                        reason: "hub road path is missing a predecessor",
                                    },
                                )?;
                            }
                        }
                    }
                    let uv =
                        self.terrain
                            .grid()
                            .uv(to)
                            .map_err(|_| LogisticsError::InvalidNetwork {
                                reason: "hub road position is outside the terrain grid",
                            })?;
                    next.insert((uv.u, uv.v), (to, crossed_connection || endpoint.is_some()));
                }
            }
            if next.is_empty() {
                break;
            }
            frontier = next;
        }
        Ok(best_disruption.zip(shortest_distance))
    }

    fn road_connection_step(
        &self,
        from: HexId,
        to: HexId,
        edge: HexEdge,
        faction: FactionId,
    ) -> Result<bool, LogisticsError> {
        let owner =
            self.state
                .ownership
                .hex_owner
                .get(&to)
                .ok_or(LogisticsError::InvalidNetwork {
                    reason: "hub road destination ownership is unknown",
                })?;
        if owner.is_some() && *owner != Some(faction) {
            return Ok(false);
        }
        match self.state.map().land_sea(to) {
            Some(uoc_spatial::LandSea::Land) => {}
            Some(uoc_spatial::LandSea::Sea) => return Ok(false),
            None => {
                return Err(LogisticsError::InvalidNetwork {
                    reason: "hub road destination land or sea classification is unknown",
                });
            }
        }
        let samples = self
            .vectors
            .edge(from, to)
            .map_err(|_| LogisticsError::InvalidNetwork {
                reason: "hub road vector edge lookup failed",
            })?;
        let (barrier, traffic) = static_edge_features(samples)?;
        if traffic == uoc_logistics::supply_cost::Traffic::None {
            return Ok(false);
        }
        if matches!(barrier, Barrier::MinorRiver | Barrier::MajorRiver) {
            return Ok(self.infrastructure.bridge(edge)? != Bridge::None);
        }
        Ok(true)
    }

    fn rail_edge_cost(
        &self,
        from: HexId,
        to: HexId,
        edge: HexEdge,
    ) -> Result<Option<u32>, LogisticsError> {
        let samples = self
            .vectors
            .edge(from, to)
            .map_err(|_| LogisticsError::InvalidNetwork {
                reason: "rail vector edge lookup failed",
            })?;
        if samples.rail.line_id == 0 {
            return Ok(None);
        }
        let bridge_disruption = match samples.river.kind {
            // The traffic router ignores both wadi and ridge codes.
            0 | 3 | 5 => 0,
            river @ (1 | 2 | 4 | 6) => match self.infrastructure.bridge(edge)? {
                Bridge::None if river != 6 => return Ok(None),
                Bridge::Pontoon if river == 2 => 12,
                Bridge::Pontoon => 5,
                Bridge::Permanent | Bridge::None => 0,
            },
            _ => return Err(LogisticsError::UnverifiedCostPolicy),
        };
        let city_disruption = if self.infrastructure.ruined_city(to)? {
            self.config.supply_disruption_destroyed_city
        } else {
            0
        };
        Ok(Some(rail_edge_disruption(
            city_disruption,
            bridge_disruption,
        )?))
    }
}

impl BattleEdgePolicy<'_> {
    fn route_edge(
        &self,
        from: HexId,
        to: HexId,
        edge: HexEdge,
    ) -> Result<Option<uoc_logistics::hq_area::HqAreaEdge>, LogisticsError> {
        if HexEdge::new(from, to) != Some(edge) {
            return Err(LogisticsError::InvalidNetwork {
                reason: "supply edge does not match endpoints",
            });
        }
        let code =
            self.terrain
                .resolved_code_at(to)
                .map_err(|_| LogisticsError::InvalidNetwork {
                    reason: "terrain coordinate is invalid",
                })?;
        let properties = self
            .table
            .properties(code)
            .ok_or(LogisticsError::InvalidNetwork {
                reason: "terrain classification is unknown",
            })?;
        if properties.sea || properties.movement == TerrainSupplyCost::Blocked {
            return Ok(None);
        }
        let terrain = movement(properties.movement);
        let relief = relief(properties.relief);
        let (barrier, traffic) =
            static_edge_features(self.vectors.edge(from, to).map_err(|_| {
                LogisticsError::InvalidNetwork {
                    reason: "vector edge lookup failed",
                }
            })?)?;
        // A bridge only affects river barriers. Avoid requiring irrelevant bridge
        // data for dry edges and preserve unknown values where it matters.
        let bridge = route_bridge(self.infrastructure, barrier, edge)?;
        Ok(Some(uoc_logistics::hq_area::HqAreaEdge {
            terrain,
            relief,
            traffic,
            barrier,
            bridge,
            weather: supply_weather(self.state, to)?,
        }))
    }
}
fn movement(cost: TerrainSupplyCost) -> TerrainMovement {
    match cost {
        TerrainSupplyCost::Blocked => TerrainMovement::Blocked,
        TerrainSupplyCost::Points(n) => TerrainMovement::Points(n),
        TerrainSupplyCost::ExhaustA => TerrainMovement::ExhaustA,
    }
}
fn relief(t: TerrainRelief) -> Relief {
    match t {
        TerrainRelief::Mountain => Relief::Mountain,
        TerrainRelief::Alpine => Relief::Alpine,
        TerrainRelief::Other => Relief::Other,
    }
}
fn route_bridge(
    infra: &dyn SupplyInfrastructure,
    barrier: Barrier,
    edge: HexEdge,
) -> Result<Bridge, LogisticsError> {
    match barrier {
        Barrier::MinorRiver | Barrier::MajorRiver | Barrier::OtherRiver => infra.bridge(edge),
        _ => Ok(Bridge::None),
    }
}

fn route_hq_area(
    topology: &CsrTopology,
    origin: HexId,
    range: u32,
    mut resolve: impl FnMut(
        HexId,
        HexId,
        HexEdge,
    ) -> Result<Option<uoc_logistics::hq_area::HqAreaEdge>, LogisticsError>,
) -> Result<BTreeSet<HexId>, LogisticsError> {
    let mut frontier = BinaryHeap::from([(range, origin)]);
    let mut area = BTreeSet::new();
    while let Some((remaining, from)) = frontier.pop() {
        if !area.insert(from) {
            continue;
        }
        let neighbors = topology
            .neighbors(from)
            .ok_or(LogisticsError::InvalidNetwork {
                reason: "HQ outside routing topology",
            })?;
        if remaining == 0 {
            continue;
        }
        for (to, edge) in neighbors {
            if !area.contains(&to)
                && let Some(next) =
                    resolve(from, to, edge)?.and_then(|facts| facts.remaining_after(remaining))
            {
                frontier.push((next, to));
            }
        }
    }
    Ok(area)
}
impl SupplyStepPolicy for BattleEdgePolicy<'_> {
    fn step(
        &self,
        from: HexId,
        to: HexId,
        edge: HexEdge,
    ) -> Result<Option<SupplyStep>, LogisticsError> {
        let Some(facts) = self.route_edge(from, to, edge)? else {
            return Ok(None);
        };
        let uoc_logistics::hq_area::HqAreaEdge {
            terrain,
            relief,
            traffic,
            barrier,
            bridge,
            weather,
        } = facts;
        let c = self.config;
        let params = SupplyCostParameters {
            ridge: c.supply_cost_ridge,
            ruined_city: c.supply_disruption_destroyed_city,
            blocking_stragglers: c.supply_disruption_max_stragglers,
            mountain: c.supply_disruption_terrain_mtn,
            alpine: c.supply_disruption_terrain_alp,
            mud: c.supply_disruption_weather_mud,
            snow: c.supply_disruption_weather_snow,
            minor_river: c.supply_disruption_minor_river,
            pontoon_minor: c.supply_disruption_pontoon_minor,
            pontoon_major: c.supply_disruption_pontoon_major,
        };
        let facts = SupplyEdgeFacts {
            destination_allowed: true,
            terrain,
            relief,
            weather,
            ruined_city: self.infrastructure.ruined_city(to)?,
            blocking_stragglers: supply_blocking_stragglers(self.state, to)?,
            barrier,
            bridge,
            traffic,
        };
        calculate_supply_step(&params, facts)
    }
}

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
        let code =
            self.terrain
                .resolved_code_at(to)
                .map_err(|_| LogisticsError::InvalidNetwork {
                    reason: "terrain coordinate is invalid",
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
        if !controlled_destination(self.state, self.faction, to)? {
            return Ok(None);
        }
        self.complete_policy.step(from, to, edge)
    }
}
fn controlled_destination(
    state: &GameState,
    faction: FactionId,
    to: HexId,
) -> Result<bool, LogisticsError> {
    if !state.static_map.has_hex(to) {
        return Err(LogisticsError::InvalidNetwork {
            reason: "supply topology references an unknown hex",
        });
    }
    if !state.playable_hexes.contains(&to) {
        return Ok(false);
    }
    let owner = state
        .ownership
        .hex_owner
        .get(&to)
        .ok_or(LogisticsError::InvalidNetwork {
            reason: "supply ownership is unknown",
        })?;
    Ok(*owner == Some(faction))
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
    let result = search_certified_supply_field(topology, seeds, &policy, max_candidates)?;
    Ok(result.field)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uoc_logistics::supply_label::SupplyMovementCost;

    #[test]
    fn hq_area_settles_best_remaining_range_before_exhausted_alternative() {
        use uoc_logistics::{hq_area::HqAreaEdge, supply_cost::Traffic};
        let ids = (0..5).map(HexId).collect();
        let arcs = [(0, 1), (0, 2), (1, 3), (2, 1), (3, 4)]
            .map(|(a, b)| (b as usize, HexEdge::new(HexId(a), HexId(b)).unwrap()));
        let topology = CsrTopology::from_parts(ids, vec![0, 2, 3, 4, 5, 5], arcs.into()).unwrap();
        let visited = route_hq_area(&topology, HexId(0), 3, |from, to, _| {
            assert_ne!(from, HexId(3), "exhausted node expanded");
            Ok(Some(HqAreaEdge {
                terrain: if (from, to) == (HexId(0), HexId(1)) {
                    TerrainMovement::ExhaustA
                } else {
                    TerrainMovement::Points(1)
                },
                relief: Relief::Other,
                traffic: Traffic::None,
                weather: Weather::Dry,
                barrier: Barrier::None,
                bridge: Bridge::None,
            }))
        })
        .unwrap();
        assert_eq!(visited, (0..4).map(HexId).collect());
        assert_eq!(
            route_hq_area(&topology, HexId(0), 0, |_, _, _| panic!(
                "zero range reads no edges"
            ))
            .unwrap(),
            [HexId(0)].into()
        );
    }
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
    fn authoritative_map_objects_distinguish_permanent_pontoon_and_unknown() {
        use uoc_scenario::InitialMapObjects;
        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        let permanent = HexEdge::new(HexId(1), HexId(2)).unwrap();
        let pontoon = HexEdge::new(HexId(1), HexId(3)).unwrap();
        let other = HexEdge::new(HexId(2), HexId(4)).unwrap();
        let unknown = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        assert!(StateInfrastructure(&unknown).bridge(permanent).is_err());
        assert!(StateInfrastructure(&unknown).ruined_city(HexId(1)).is_err());
        let mut objects = InitialMapObjects::default();
        objects.permanent_bridges.insert(permanent);
        objects.pontoon_bridges.insert(pontoon, false);
        objects.cities.insert(HexId(1));
        objects.ruined_cities.insert(HexId(1));
        scenario.initial_map_objects = Some(objects);
        let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        assert_eq!(
            StateInfrastructure(&state).bridge(permanent).unwrap(),
            Bridge::Permanent
        );
        assert_eq!(
            StateInfrastructure(&state).bridge(pontoon).unwrap(),
            Bridge::Pontoon
        );
        assert_eq!(
            StateInfrastructure(&state).bridge(other).unwrap(),
            Bridge::None
        );
        assert!(StateInfrastructure(&state).ruined_city(HexId(1)).unwrap());
        assert!(!StateInfrastructure(&state).ruined_city(HexId(2)).unwrap());
        state.infrastructure.destroyed_bridges.insert(permanent);
        state.infrastructure.pontoon_bridges.insert(pontoon, true);
        assert_eq!(
            StateInfrastructure(&state).bridge(permanent).unwrap(),
            Bridge::None
        );
        assert_eq!(
            StateInfrastructure(&state).bridge(pontoon).unwrap(),
            Bridge::None
        );
        assert!(
            StateInfrastructure(&state)
                .bridge(HexEdge::new(HexId(1), HexId(4)).unwrap())
                .is_err()
        );
    }
    #[test]
    fn dynamic_facts_are_explicit_and_derive_from_current_state() {
        let mut state = state();
        let at = HexId(2);
        assert!(supply_weather(&state, at).is_err());
        assert!(supply_blocking_stragglers(&state, at).is_err());
        for (input, expected) in [
            (crate::WeatherKind::Dry, Weather::Dry),
            (crate::WeatherKind::Snow, Weather::Snow),
            (crate::WeatherKind::Mud, Weather::Mud),
        ] {
            state.weather.per_hex.insert(at, input);
            assert_eq!(supply_weather(&state, at).unwrap(), expected);
        }
        state.stragglers_complete = true;
        assert!(!supply_blocking_stragglers(&state, at).unwrap());
        state.stragglers.insert(
            at,
            crate::StragglersState {
                at,
                faction: FactionId(1),
                steps: 2,
            },
        );
        assert!(!supply_blocking_stragglers(&state, at).unwrap());
        state.stragglers.get_mut(&at).unwrap().steps = 3;
        assert!(supply_blocking_stragglers(&state, at).unwrap());
        state.stragglers.get_mut(&at).unwrap().steps = 4;
        assert!(supply_blocking_stragglers(&state, at).is_err());
    }
    #[test]
    fn phase_source_filter_checks_faction_control_and_ship_exception() {
        use uoc_domain::SupplySourceId;
        use uoc_scenario::supply_sources::InitialSupplySource;

        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        let own = scenario.turn_sequence[0];
        let enemy = scenario.turn_sequence[1];
        scenario.initial_ownership = BTreeMap::from([
            (HexId(1), Some(own)),
            (HexId(2), None),
            (HexId(3), Some(enemy)),
        ]);
        scenario.initial_supply_sources = Some(vec![
            (
                SupplySourceId(1),
                InitialSupplySource {
                    at: HexId(1),
                    faction: own,
                    kind: SourceKind::Rail,
                    value: 100,
                },
            ),
            (
                SupplySourceId(12),
                InitialSupplySource {
                    at: HexId(2),
                    faction: own,
                    kind: SourceKind::Truck,
                    value: 100,
                },
            ),
            (
                SupplySourceId(3),
                InitialSupplySource {
                    at: HexId(3),
                    faction: own,
                    kind: SourceKind::Port,
                    value: 100,
                },
            ),
            (
                SupplySourceId(4),
                InitialSupplySource {
                    at: HexId(4),
                    faction: own,
                    kind: SourceKind::Ship,
                    value: 100,
                },
            ),
            (
                SupplySourceId(5),
                InitialSupplySource {
                    at: HexId(4),
                    faction: enemy,
                    kind: SourceKind::Air,
                    value: 100,
                },
            ),
            (
                SupplySourceId(6),
                InitialSupplySource {
                    at: HexId(2),
                    faction: own,
                    kind: SourceKind::Air,
                    value: 0,
                },
            ),
        ]);
        let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        let ids = |state: &GameState, phase| {
            active_supply_sources(state, phase).map(|sources| {
                sources
                    .into_iter()
                    .map(|source| source.id.0)
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(ids(&state, 0), Ok(vec![1, 12, 4, 6]));
        assert_eq!(
            router_supply_sources(&state, 0)
                .unwrap()
                .iter()
                .map(|source| (source.at, source.id.0))
                .collect::<Vec<_>>(),
            [(HexId(1), 1), (HexId(2), 6), (HexId(4), 4)]
        );
        assert!(matches!(
            ids(&state, 1),
            Err(SimulationError::Logistics(LogisticsError::InvalidNetwork {
                reason: "supply source ownership is unknown"
            }))
        ));
        assert!(matches!(
            ids(&state, 2),
            Err(SimulationError::InvariantViolation { .. })
        ));
        state.ownership.hex_owner.insert(HexId(4), Some(enemy));
        assert_eq!(ids(&state, 0), Ok(vec![1, 12, 4, 6]));
        assert_eq!(ids(&state, 1), Ok(vec![5]));

        scenario.initial_supply_sources = Some(Vec::new());
        let empty = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        assert_eq!(ids(&empty, 0), Ok(vec![]));
        scenario.initial_supply_sources = None;
        let unknown = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        assert!(matches!(
            ids(&unknown, 0),
            Err(SimulationError::Logistics(LogisticsError::InvalidNetwork {
                reason: "supply source inventory is unknown"
            }))
        ));
    }

    #[test]
    fn direct_source_seeds_use_phase_source_and_city_disruption() {
        use uoc_domain::SupplySourceId;
        use uoc_scenario::{InitialMapObjects, supply_sources::InitialSupplySource};

        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        let faction = scenario.turn_sequence[0];
        let cities = [HexId(1)]
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>();
        scenario.initial_map_objects = Some(InitialMapObjects {
            cities: cities.clone(),
            ruined_cities: cities,
            ..Default::default()
        });
        let kinds = [
            SourceKind::Rail,
            SourceKind::Port,
            SourceKind::Truck,
            SourceKind::Air,
        ];
        scenario.initial_supply_sources = Some(
            (1..=4)
                .zip(kinds)
                .map(|(id, kind)| {
                    let at = HexId(id);
                    scenario.initial_ownership.insert(at, None);
                    (
                        SupplySourceId(id),
                        InitialSupplySource {
                            at,
                            faction,
                            kind,
                            value: 40,
                        },
                    )
                })
                .collect(),
        );
        let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        let seeds = direct_supply_source_seeds(&state, 0, 50, 2, 10).unwrap();
        assert_eq!(
            seeds,
            [
                (1, 120, SourceKind::Rail),
                (2, 110, SourceKind::Port),
                (3, 110, SourceKind::Truck),
                (4, 110, SourceKind::Air),
            ]
            .map(|(id, disruption, kind)| SupplySourceSeed {
                at: HexId(id),
                label: SupplyLabel::start(2, disruption),
                kind,
            })
        );
        assert_eq!(
            direct_supply_source_seeds(&state, 0, 50, 2, u32::MAX),
            Err(SimulationError::Logistics(
                LogisticsError::SupplyLabelOverflow
            ))
        );
        assert_eq!(
            direct_supply_source_seeds(&state, 0, 101, 2, 10),
            Err(SimulationError::Logistics(LogisticsError::InvalidInput))
        );
        state
            .supply_sources
            .get_mut(&SupplySourceId(4))
            .unwrap()
            .source_kind = SourceKind::Ship;
        assert_eq!(
            direct_supply_source_seeds(&state, 0, 50, 2, 10),
            Err(SimulationError::NotImplemented(
                "ship supply landing positions"
            ))
        );
        state.supply_sources.remove(&SupplySourceId(4));
        state.map_object_baseline = None;
        state
            .supply_sources
            .get_mut(&SupplySourceId(1))
            .unwrap()
            .value = -1;
        assert_eq!(
            direct_supply_source_seeds(&state, 0, 50, 2, 10),
            Err(SimulationError::Logistics(LogisticsError::InvalidNetwork {
                reason: "invalid supply source value",
            }))
        );
        state
            .supply_sources
            .get_mut(&SupplySourceId(1))
            .unwrap()
            .value = 40;
        assert_eq!(
            direct_supply_source_seeds(&state, 0, 50, 2, 10),
            Err(SimulationError::Logistics(LogisticsError::InvalidNetwork {
                reason: "map objects are unknown",
            }))
        );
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
        assert!(matches!(
            search_controlled_supply(&state, FactionId(1), &topology, &seeds, &OpenLand, 0),
            Err(SimulationError::Logistics(
                LogisticsError::SupplySearchBudgetExceeded
            ))
        ));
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
    #[ignore = "requires tutorial_5 control and matching louisiana map metadata and rasters"]
    fn installed_initial_control_drives_owned_search() {
        check_installed_search(
            "_packages/base/data/scenarios/tutorial_5.usc/scenarios/tutorial_5",
            5,
            None,
            None,
        );
    }

    #[test]
    #[ignore = "requires tutorial_93 and matching Louisiana assets"]
    fn installed_destroyed_bridge_drives_owned_search() {
        check_installed_search(
            "_packages/base/data/campaigns/tutorial.usc/scenarios/tutorial_93",
            10,
            Some([54, 47, 0]),
            None,
        );
    }

    #[test]
    #[ignore = "run scripts/test_city_overlay.py with tutorial_5 assets"]
    fn installed_city_overlay_reaches_supply() {
        check_installed_search(
            "_packages/base/data/scenarios/tutorial_5.usc/scenarios/tutorial_5",
            5,
            None,
            Some([41, 37]),
        );
    }

    #[test]
    #[ignore = "requires installed st_vith and Ardennes assets"]
    fn installed_st_vith_pontoon_reaches_supply() {
        use uoc_domain::SupplySourceId;
        use uoc_scenario::supply_sources::SourceKind;
        use uoc_spatial::legacy_grid::{LegacyUv, LegacyUvt};
        let fixture = installed_fixture(
            "_packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith",
            true,
        );
        let mut state = fixture.state;
        let grid = fixture.terrain.grid();
        assert!(state.supply_sources_complete());
        assert_eq!(state.supply_sources().len(), 11);
        assert!(state.supply_hubs_complete);
        assert_eq!(state.supply_hubs().len(), 5);
        assert!(
            state
                .supply_hubs()
                .values()
                .all(|hub| hub.in_supply.is_some() == (hub.faction == state.turn().active_faction))
        );
        let axis_supply_value = state.battle_resources().phase_supply_values[&FactionId(2)];
        assert_eq!(axis_supply_value, 70);
        let truck = &state.supply_sources()[&SupplySourceId(7)];
        assert_eq!(truck.at, grid.id(LegacyUv { u: 53, v: 59 }).unwrap());
        assert_eq!(truck.faction, FactionId(2));
        assert_eq!(truck.source_kind, SourceKind::Truck);
        assert_eq!(truck.value, 100);
        for (phase, ids) in [(0, &[4, 6, 7, 8][..]), (1, &[1, 9, 10, 11, 12, 13, 14][..])] {
            assert_eq!(
                router_supply_sources(&state, phase)
                    .unwrap()
                    .iter()
                    .map(|source| source.id.0)
                    .collect::<Vec<_>>(),
                ids
            );
        }
        let seeds = direct_supply_source_seeds(
            &state,
            0,
            axis_supply_value,
            fixture.config.supply_source_mp,
            fixture.config.supply_disruption_destroyed_city,
        )
        .unwrap();
        assert_eq!(seeds.len(), 4);
        assert_eq!(
            seeds.iter().find(|seed| seed.at == truck.at),
            Some(&SupplySourceSeed {
                at: truck.at,
                label: SupplyLabel::start(1, 30),
                kind: SourceKind::Truck,
            })
        );
        assert_eq!(seeds.iter().filter(|seed| seed.on_rail()).count(), 3);
        let edge = |u, v, t| grid.edge_from_uvt(LegacyUvt { u, v, t }).unwrap();
        let infra = StateInfrastructure(&state);
        let pontoon = edge(47, 55, 2);
        assert_eq!(
            state.infrastructure.pontoon_bridges,
            BTreeMap::from([(pontoon, false)])
        );
        assert_eq!(infra.bridge(pontoon).unwrap(), Bridge::Pontoon);
        let permanent = &state
            .map_object_baseline
            .as_ref()
            .unwrap()
            .permanent_bridges;
        assert!(!permanent.contains(&pontoon));
        for damaged in [edge(47, 56, 0), edge(50, 59, 2)] {
            assert!(permanent.contains(&damaged));
            assert!(state.infrastructure.destroyed_bridges.contains(&damaged));
            assert_eq!(infra.bridge(damaged).unwrap(), Bridge::None);
        }

        // Explicit test inputs, not a reconstruction of historical weather or units.
        state.stragglers_complete = true;
        assert!(state.stragglers.is_empty());
        for &id in &state.playable_hexes {
            state.weather.per_hex.insert(id, crate::WeatherKind::Dry);
        }
        let faction = state.ownership.hex_owner[&pontoon.high].unwrap();
        assert_eq!(faction, FactionId(2)); // Axis, according to the imported control raster.
        assert_eq!(state.ownership.hex_owner[&pontoon.low], Some(FactionId(1)));
        assert!(
            [pontoon.low, pontoon.high]
                .iter()
                .all(|id| state.playable_hexes.contains(id))
        );
        let topology = grid.topology().unwrap();
        let evaluate = |s: &GameState| {
            let policy = BattleEdgePolicy {
                state: s,
                terrain: &fixture.terrain,
                vectors: &fixture.vectors,
                table: &fixture.table,
                config: &fixture.config,
                infrastructure: &StateInfrastructure(s),
            };
            let steps = [(pontoon.low, pontoon.high), (pontoon.high, pontoon.low)]
                .map(|(from, to)| policy.step(from, to, pontoon).unwrap());
            let field = search_controlled_supply(
                s,
                faction,
                &topology,
                &[(pontoon.high, SupplyLabel::start(1, 0))],
                &policy,
                2000,
            )
            .unwrap();
            (steps, field)
        };
        // River 1274 is a cell-level close-line marker here, not a river on
        // either edge. The actual crossing at [47,55,2] has river kind 1.
        for t in [0, 1] {
            let marked = edge(47, 54, t);
            let samples = fixture.vectors.edge(marked.low, marked.high).unwrap();
            assert_eq!(
                (
                    samples.river.line_id,
                    samples.river.kind,
                    samples.river.undefined_line_id
                ),
                (0, 0, 1274)
            );
            assert_eq!(static_edge_features(samples).unwrap().0, Barrier::None);
        }
        let (_, actual_field) = evaluate(&state);
        assert!(actual_field.contains_key(&pontoon.high));
        assert!(!actual_field.contains_key(&pontoon.low)); // Actual opposite bank is Allied.

        // Counterfactual only: give Axis the landing cell to isolate bridge availability.
        state.ownership.hex_owner.insert(pontoon.low, Some(faction));
        let (built, built_field) = evaluate(&state);
        assert_eq!(
            state.infrastructure.pontoon_bridges.insert(pontoon, true),
            Some(false)
        );
        let (unfinished, unfinished_field) = evaluate(&state);
        // A one-point seed can take the direct high-to-low step, but cannot
        // pay ExhaustA3 or reach the opposite bank by a multi-step detour.
        let across = &built_field[&pontoon.low];
        assert_eq!((across.reach.0, across.disruption.0), (1, 10));
        assert!(unfinished_field.contains_key(&pontoon.high));
        assert!(!unfinished_field.contains_key(&pontoon.low));
        assert_eq!(
            static_edge_features(fixture.vectors.edge(pontoon.low, pontoon.high).unwrap()).unwrap(),
            (
                Barrier::MinorRiver,
                uoc_logistics::supply_cost::Traffic::None
            )
        );
        // router_supply.py:75-82: no usable bridge on a minor river exhausts A3;
        // a pontoon retains destination movement and adds pontoon disruption.
        assert_eq!(
            built,
            [2, 1].map(|n| Some(SupplyStep::new(SupplyMovementCost::points(n), 10)))
        );
        assert_eq!(
            unfinished,
            [Some(SupplyStep::new(SupplyMovementCost::ExhaustA3, 10)); 2]
        );
    }

    #[test]
    #[ignore = "requires the installed Overlord scenario and Normandy map assets"]
    fn installed_overlord_ship_supplies_owned_beach() {
        use std::path::{Path, PathBuf};
        use uoc_domain::SupplySourceId;
        use uoc_spatial::{HexCoord, HexMap, TerrainCell, legacy_grid::LegacyUv};

        let source = PathBuf::from(std::env::var_os("UOC_SOURCE_ROOT").unwrap());
        let parquet = PathBuf::from(std::env::var_os("UOC_PARQUET_ROOT").unwrap());
        let layers = uoc_scenario::scenario_rasters::ScenarioRasters::load(
            &source,
            &parquet,
            Path::new("_packages/base/data/campaigns/west.usc/scenarios/overlord"),
            &BTreeMap::from([("allies", FactionId(1)), ("axis", FactionId(2))]),
            1_000_000,
        )
        .unwrap();
        let table =
            TerrainSupplyTable::load(&source.join("_packages/base/config/terrain")).unwrap();
        let config = SupplyConfig::load(&source.join("_packages/base/config/game.yml")).unwrap();
        let grid = layers.terrain.grid();
        let (width, height) = grid.shape();
        let mut cells = BTreeMap::new();
        for u in 0..width {
            for v in 0..height {
                let id = grid.id(LegacyUv { u, v }).unwrap();
                cells.insert(
                    id,
                    TerrainCell {
                        id,
                        coord: HexCoord {
                            u: u as i32,
                            v: v as i32,
                        },
                        terrain_tag: String::new(),
                        land_sea: layers.land_sea_at(&table, id).unwrap(),
                        elevation: 0,
                    },
                );
            }
        }
        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        scenario.turn_sequence = layers.turn_sequence.to_vec();
        scenario.map = HexMap::from_parts(cells, BTreeMap::new()).unwrap();
        scenario.initial_units.clear();
        scenario.initial_fow.clear();
        scenario.initial_supply_sources = Some(layers.load_supply_sources().unwrap());
        layers.control.apply_to(&mut scenario).unwrap();
        let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();

        let ship = state.supply_sources()[&SupplySourceId(7)].at;
        let beach = grid.id(LegacyUv { u: 37, v: 29 }).unwrap();
        assert_eq!(ship, grid.id(LegacyUv { u: 37, v: 28 }).unwrap());
        assert_eq!(
            layers.vectors.beach_between(ship, beach).unwrap(),
            Some(true)
        );
        let topology = grid.topology().unwrap();
        let landings = |state: &GameState, phase| {
            let policy = BattleEdgePolicy {
                state,
                terrain: &layers.terrain,
                vectors: &layers.vectors,
                table: &table,
                config: &config,
                infrastructure: &StateInfrastructure(state),
            };
            policy.ship_supply_landings(&topology, phase, ship).unwrap()
        };
        assert!(landings(&state, 0).is_empty());
        state.ownership.hex_owner.insert(beach, Some(FactionId(1)));
        assert_eq!(landings(&state, 0), vec![beach]);
        assert!(landings(&state, 1).is_empty());
    }

    struct InstalledFixture {
        state: GameState,
        terrain: LegacyTerrainGrid,
        vectors: LegacyVectorGrid,
        table: TerrainSupplyTable,
        costs: BTreeMap<HexId, Option<SupplyStep>>,
        config: SupplyConfig,
    }

    fn installed_fixture(dir: &str, import_supply_sources: bool) -> InstalledFixture {
        installed_fixture_with(dir, import_supply_sources, |_, _, _, _| {})
    }
    fn installed_fixture_with(
        dir: &str,
        import_supply_sources: bool,
        check: impl FnOnce(
            &uoc_scenario::ScenarioDefinition,
            &uoc_scenario::scenario_rasters::ScenarioRasters,
            &TerrainSupplyTable,
            &SupplyConfig,
        ),
    ) -> InstalledFixture {
        use std::{
            collections::BTreeMap,
            path::{Path, PathBuf},
        };
        use uoc_spatial::{HexCoord, HexMap, TerrainCell, legacy_grid::LegacyUv};
        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        let source =
            PathBuf::from(std::env::var_os("UOC_SOURCE_ROOT").expect("set UOC_SOURCE_ROOT"));
        let parquet =
            PathBuf::from(std::env::var_os("UOC_PARQUET_ROOT").expect("set UOC_PARQUET_ROOT"));
        let layers = uoc_scenario::scenario_rasters::ScenarioRasters::load(
            &source,
            &parquet,
            Path::new(dir),
            &BTreeMap::from([("allies", FactionId(1)), ("axis", FactionId(2))]),
            1_000_000,
        )
        .unwrap();
        if import_supply_sources {
            scenario.initial_supply_sources = Some(layers.load_supply_sources().unwrap());
            scenario.initial_supply_hubs = Some(layers.load_supply_hubs().unwrap());
            for (faction, supply) in layers.load_phase_supply().unwrap() {
                scenario
                    .initial_supply_values
                    .insert(faction, supply.supply_value);
                scenario.initial_truck_queues.insert(faction, supply.trucks);
            }
        }
        scenario.turn_sequence = layers.turn_sequence.to_vec();
        scenario.balance.base_num_turns = layers.base_num_turns.get();
        let grid = layers.terrain.grid();
        use uoc_scenario::terrain_supply::{
            TerrainSupplyCost, TerrainSupplyLookup, TerrainSupplyTable,
        };
        let table =
            TerrainSupplyTable::load(&source.join("_packages/base/config/terrain")).unwrap();
        let (width, height) = grid.shape();
        let mut cells = BTreeMap::new();
        let mut costs = BTreeMap::new();
        for u in 0..width {
            for v in 0..height {
                let id = grid.id(LegacyUv { u, v }).unwrap();
                let code = layers.terrain.code_at(id).unwrap();
                let movement = match table.cost_at(&layers.terrain, id).unwrap() {
                    TerrainSupplyLookup::Known(TerrainSupplyCost::Points(n)) => {
                        Some(SupplyMovementCost::points(n))
                    }
                    TerrainSupplyLookup::Known(TerrainSupplyCost::ExhaustA) => {
                        Some(SupplyMovementCost::ExhaustA)
                    }
                    TerrainSupplyLookup::Known(TerrainSupplyCost::Blocked) => None,
                    // A playable mask does not imply defined terrain. The test
                    // never traverses an undefined cell or assigns it a cost.
                    TerrainSupplyLookup::Undefined => None,
                    TerrainSupplyLookup::UnknownCode(code) => {
                        panic!("unmapped terrain code {code} in {dir}")
                    }
                };
                costs.insert(id, movement.map(|m| SupplyStep::new(m, 0)));
                cells.insert(
                    id,
                    TerrainCell {
                        id,
                        coord: HexCoord {
                            u: u as i32,
                            v: v as i32,
                        },
                        terrain_tag: code
                            .map_or_else(|| "undefined".into(), |c| format!("legacy:{c}")),
                        land_sea: layers.land_sea_at(&table, id).unwrap(),
                        elevation: 0,
                    },
                );
            }
        }
        let objects = layers.load_initial_objects(&table).unwrap();
        assert!(!objects.permanent_bridges.is_empty());
        let edges = cells
            .keys()
            .flat_map(|&id| {
                grid.neighbors(id)
                    .unwrap()
                    .into_iter()
                    .flatten()
                    .filter(move |&next| id < next)
                    .map(move |next| (HexEdge::new(id, next).unwrap(), Default::default()))
            })
            .collect();
        scenario.map = HexMap::from_parts(cells, edges).unwrap();
        scenario.initial_map_objects = Some(objects);
        scenario.initial_units.clear();
        scenario.initial_fow.clear();
        let map_name = layers.map_name().to_owned();
        layers.control.clone().apply_to(&mut scenario).unwrap();
        let config = SupplyConfig::load(&source.join("_packages/base/config/game.yml")).unwrap();
        scenario.map_name = map_name;
        check(&scenario, &layers, &table, &config);
        let state = if import_supply_sources {
            crate::SimulationSession::from_scenario_with_supply_network(
                &scenario, &layers, &table, &config,
            )
            .unwrap()
            .state_for_tests()
            .clone()
        } else {
            crate::bootstrap::state_from_scenario(&scenario).unwrap()
        };
        InstalledFixture {
            state,
            terrain: layers.terrain,
            vectors: layers.vectors,
            table,
            costs,
            config,
        }
    }

    #[test]
    #[ignore = "requires installed St. Vith supply and control layers"]
    fn installed_st_vith_deployment_handoff_round_trip() {
        use crate::rules::{LegacyRulesUnderReconstruction, execute_with};
        use crate::session::IssuedCommand;
        use crate::state::HqBranchState;
        use uoc_domain::{ActionActor, GameAction, HqId, NationalityCode, PhaseKind};
        use uoc_scenario::scenario_rasters::battle::HqBranch::Operations;

        installed_fixture_with(
            "_packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith",
            true,
            |scenario, layers, table, config| {
                let [outgoing, incoming] = layers.turn_sequence;
                let mut sc = scenario.clone();
                sc.deployment_enabled.insert(incoming, true);
                let hub = sc
                    .initial_supply_hubs
                    .as_ref()
                    .unwrap()
                    .iter()
                    .find(|h| h.faction == incoming)
                    .unwrap()
                    .clone();
                let id = HqId(77);
                sc.initial_hqs.push(uoc_scenario::InitialHq {
                    id,
                    faction: incoming,
                    at: Some(hub.at),
                    supply: 3,
                    max_cp: 4,
                    cp: 0,
                    motor_pool_branch: None,
                    motor_pool_flag: false,
                });
                let mut orders = crate::OrderInputs::default();
                orders.pools.insert(
                    id,
                    [(
                        1,
                        vec![crate::StoreOffer {
                            item: crate::StoreItem::Step,
                            nationality: NationalityCode("fixture".into()),
                            quantity: std::num::NonZeroU32::MIN,
                            price: 0,
                        }],
                    )]
                    .into(),
                );
                let weather = crate::WeatherState {
                    per_hex: sc
                        .playable_hexes
                        .iter()
                        .map(|&at| (at, crate::WeatherKind::Dry))
                        .collect(),
                };
                for deploying in [false, true] {
                    sc.deployment_enabled.insert(outgoing, deploying);
                    let session = crate::SimulationSession::from_scenario_with_supply_network(
                        &sc, layers, table, config,
                    )
                    .unwrap()
                    .with_initial_stragglers([])
                    .unwrap()
                    .with_supply_conditions(weather.clone(), Default::default())
                    .unwrap()
                    .with_routed_combat(orders.clone(), 42, [])
                    .unwrap();
                    let action = if deploying {
                        GameAction::DeploymentEnd
                    } else {
                        GameAction::EndTurn
                    };
                    let submit = |state: &mut GameState| {
                        let cmd = IssuedCommand::for_tests(
                            0,
                            ActionActor::Human(outgoing),
                            action.clone(),
                        );
                        execute_with(state, cmd, &LegacyRulesUnderReconstruction)
                    };
                    for connected in [true, false] {
                        let mut state = session.state_for_tests().clone();
                        if !connected {
                            state
                                .supply_sources
                                .retain(|_, src| src.faction != incoming);
                        }
                        state.supply_hubs.get_mut(&hub.id).unwrap().in_supply = Some(!connected);
                        state
                            .visibility
                            .intel_markers
                            .insert(incoming, [hub.at].into());
                        state.battle_resources.orders.branches.insert(
                            id,
                            [(
                                Operations,
                                HqBranchState {
                                    level: 1,
                                    full: 1,
                                    actions: Default::default(),
                                },
                            )]
                            .into(),
                        );
                        let before = state.clone();
                        let transition = submit(&mut state).unwrap();
                        assert_eq!(state.turn.phase_kind, PhaseKind::Deployment);
                        assert_eq!(state.turn.active_faction, incoming);
                        assert_eq!(state.turn.action_ordinal, before.turn.action_ordinal + 1);
                        assert!(state.action_history().is_empty());
                        assert_eq!(state.supply_hubs[&hub.id].in_supply, Some(connected));
                        assert!(state.visibility.intel_markers[&incoming].is_empty());
                        assert_eq!(
                            state.visibility.hidden_hexes,
                            before.visibility.hidden_hexes
                        );
                        assert_eq!(state.weather, before.weather);
                        let h = &state.hqs[&id];
                        assert_eq!(
                            (h.supply, h.command_points),
                            if connected { (3, 4) } else { (2, 2) }
                        );
                        let after = &state.battle_resources.orders;
                        assert_eq!(after.hq_salt.is_some(), !connected);
                        assert_eq!(transition.rng_changes().count(), usize::from(!connected));
                        assert_eq!(after.branches[&id][&Operations].level, u8::from(connected));
                        let pool = &after.inputs.as_ref().unwrap().pools[&id];
                        assert_eq!(pool[&u8::from(!connected)].len(), 1);
                        crate::transition::undo_delta(&mut state, transition.delta()).unwrap();
                        assert_eq!(state, before);
                        assert_eq!(submit(&mut state).unwrap(), transition);
                        if !connected {
                            // Capacity fails after the weighted branch draw. Neither the
                            // staged RNG nor the new salt may escape the rejected command.
                            let mut failed = before.clone();
                            failed.hqs.get_mut(&id).unwrap().max_cp = 1;
                            let original = failed.clone();
                            assert_eq!(
                                submit(&mut failed),
                                Err(SimulationError::NotImplemented(
                                    "deployment HQ capacity below suppression"
                                ))
                            );
                            assert_eq!(failed, original);

                            let mut failed = before;
                            failed.hqs.get_mut(&id).unwrap().supply = 1;
                            let original = failed.clone();
                            assert_eq!(
                                submit(&mut failed),
                                Err(SimulationError::NotImplemented("HQ straggler distribution"))
                            );
                            assert_eq!(failed, original);
                        }
                    }
                }
            },
        );
    }

    #[test]
    #[ignore = "requires installed Ardennes scenario and matching rasters"]
    fn installed_st_vith_combat_refreshes_both_networks() {
        use uoc_domain::{ActionIntent, GameAction, UnitId};
        installed_fixture_with(
            "_packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith",
            true,
            |scenario, layers, table, config| {
                let mut sc = scenario.clone();
                let [actor, enemy] = layers.turn_sequence;
                sc.deployment_enabled.insert(actor, false);
                // Synthetic combatants on actual cells. Prefer a front-line edge
                // without a river, so Combat needs no extra HQ catalog.
                let grid = layers.terrain.grid();
                let land = |at| {
                    sc.playable_hexes.contains(&at)
                        && sc.map.land_sea(at) == Some(uoc_spatial::LandSea::Land)
                };
                let (a, d) = sc
                    .playable_hexes
                    .iter()
                    .copied()
                    .filter(|&h| land(h) && sc.initial_ownership[&h] == Some(actor))
                    .find_map(|a| {
                        grid.neighbors(a)
                            .unwrap()
                            .into_iter()
                            .flatten()
                            .find(|&d| {
                                land(d)
                                    && sc.initial_ownership[&d] == Some(enemy)
                                    && matches!(
                                        static_edge_features(layers.vectors.edge(a, d).unwrap())
                                            .unwrap()
                                            .0,
                                        Barrier::None
                                    )
                            })
                            .map(|d| (a, d))
                    })
                    .unwrap();
                for (id, faction, at) in [(1, actor, a), (2, enemy, d)] {
                    sc.initial_units.push(uoc_scenario::InitialUnit {
                        legacy_id: UnitId(id),
                        recovery_movement: None,
                        hq: None,
                        has_equipment: false,
                        has_defense_flag: false,
                        faction,
                        type_name: "fixture".into(),
                        at,
                    });
                    sc.initial_fow.insert(
                        faction,
                        sc.playable_hexes
                            .iter()
                            .copied()
                            .filter(|h| *h != a && *h != d)
                            .collect(),
                    );
                }
                let cond = crate::InitialSupplyCondition {
                    level: 3,
                    xp: 100,
                    ap: 3,
                    mp: 4,
                };
                let weather = crate::WeatherState {
                    per_hex: sc
                        .playable_hexes
                        .iter()
                        .map(|&h| (h, crate::WeatherKind::Dry))
                        .collect(),
                };
                let mut session = crate::SimulationSession::from_scenario_with_supply_network(
                    &sc, layers, table, config,
                )
                .unwrap()
                .with_initial_stragglers([])
                .unwrap()
                .with_supply_conditions(weather, [(UnitId(1), cond), (UnitId(2), cond)].into())
                .unwrap()
                .with_routed_combat(Default::default(), 0, [])
                .unwrap();
                for (id, n) in [(1, 8), (2, 2)] {
                    session = session
                        .with_unit_losses(
                            UnitId(id),
                            n,
                            vec![],
                            crate::RecoveryQueue {
                                inactive: vec![],
                                tow_blocked: Default::default(),
                            },
                        )
                        .unwrap();
                }
                let before = session.state_for_tests().clone();
                let t = session
                    .player_seat(actor)
                    .submit(ActionIntent::new(
                        0,
                        GameAction::Combat {
                            att_id: UnitId(1),
                            dfe_id: UnitId(2),
                        },
                    ))
                    .unwrap();
                let mut after = session.state_for_tests().clone();
                assert_eq!(after.ownership.hex_owner[&d], Some(actor));
                assert_ne!(before.visibility, after.visibility);
                for (phase, f) in after.turn_sequence.iter().enumerate() {
                    let sites = after
                        .hub_routes
                        .as_ref()
                        .unwrap()
                        .sites_for_phase(&after, phase)
                        .unwrap();
                    let hubs: Vec<_> = after
                        .supply_hubs
                        .values()
                        .filter(|h| h.faction == *f)
                        .collect();
                    assert!(!hubs.is_empty());
                    for h in hubs {
                        assert_eq!(h.in_supply, Some(sites.connected.contains(&h.id)));
                    }
                }
                crate::transition::undo_delta(&mut after, t.delta()).unwrap();
                assert_eq!(after, before);
            },
        );
    }

    #[test]
    #[ignore = "requires installed Ardennes scenario and matching rasters"]
    fn installed_st_vith_trucks_use_live_routes() {
        use uoc_domain::{ActionActor, ActionIntent, GameAction, TruckAllocation};
        installed_fixture_with(
            "_packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith",
            true,
            |scenario, layers, table, config| {
                let mut scenario = scenario.clone();
                let actor = scenario.turn_sequence[0];
                // Explicit fixture inputs. The installed scenario has no spare trucks.
                scenario.initial_truck_queues.insert(actor, vec![3]);
                scenario.deployment_enabled.insert(actor, true);
                let mut session = crate::SimulationSession::from_scenario_with_supply_network(
                    &scenario, layers, table, config,
                )
                .unwrap()
                .with_initial_stragglers([])
                .unwrap();
                let ids = [SupplyHubId(1), SupplyHubId(2)];
                let [a, b] = ids.map(|id| session.state_for_tests().supply_hubs[&id].at);
                assert!(
                    session
                        .state_for_tests()
                        .supply_sources
                        .values()
                        .all(|s| s.at != a && s.at != b)
                );
                let deploy = GameAction::DeployTruck { uv: a };
                let batch = GameAction::SetTrucks {
                    trucks: vec![
                        TruckAllocation { hex: a, change: 1 },
                        TruckAllocation { hex: b, change: 1 },
                    ],
                };
                let original = session.state_for_tests().clone();
                let first = session
                    .player_seat(actor)
                    .submit(ActionIntent::new(0, deploy.clone()))
                    .unwrap();
                let second = session
                    .player_seat(actor)
                    .submit(ActionIntent::new(1, batch.clone()))
                    .unwrap();
                let mut state = session.state_for_tests().clone();
                assert_eq!(ids.map(|id| state.supply_hubs[&id].trucks), [3, 2]);
                assert_eq!(state.battle_resources.truck_queues[&actor].available(0), 0);
                crate::transition::undo_delta(&mut state, second.delta()).unwrap();
                crate::transition::undo_delta(&mut state, first.delta()).unwrap();
                assert_eq!(state, original);
                // Remove the two Axis sites to exercise forward placement on
                // actual traffic edges. Keep the three Allied IDs, including 5.
                let mut placement = scenario.clone();
                placement
                    .initial_supply_hubs
                    .as_mut()
                    .unwrap()
                    .retain(|hub| hub.faction != actor);
                let fresh = || {
                    crate::SimulationSession::from_scenario_with_supply_network(
                        &placement, layers, table, config,
                    )
                    .unwrap()
                    .with_initial_stragglers([])
                    .unwrap()
                };
                let mut build = fresh().with_initial_prepositioned_assets([]).unwrap();
                let empty = build.state_for_tests().clone();
                for relief in [TerrainRelief::Alpine, TerrainRelief::Mountain] {
                    let mut blocked = empty.clone();
                    std::sync::Arc::make_mut(&mut blocked.relief).insert(a, relief);
                    let before = blocked.clone();
                    let cmd = crate::session::IssuedCommand::for_tests(
                        0,
                        ActionActor::Human(actor),
                        deploy.clone(),
                    );
                    assert_eq!(
                        crate::rules::execute_with(
                            &mut blocked,
                            cmd,
                            &crate::rules::LegacyRulesUnderReconstruction
                        ),
                        Err(crate::RuleRejection::TruckPositionNotSupplied.into())
                    );
                    assert_eq!(blocked, before);
                }
                let create = build
                    .player_seat(actor)
                    .submit(ActionIntent::new(0, deploy.clone()))
                    .unwrap();
                let id = SupplyHubId(6);
                let created = &build.state_for_tests().supply_hubs[&id];
                assert_eq!(
                    (
                        created.at,
                        created.faction,
                        created.trucks,
                        created.value,
                        created.in_supply
                    ),
                    (a, actor, 1, 100, Some(true))
                );
                let replace = GameAction::SetTrucks {
                    trucks: vec![
                        TruckAllocation { hex: a, change: -1 },
                        TruckAllocation { hex: b, change: 3 },
                    ],
                };
                let swap = build
                    .player_seat(actor)
                    .submit(ActionIntent::new(1, replace))
                    .unwrap();
                let mut rebuilt = build.state_for_tests().clone();
                assert_eq!(rebuilt.supply_hubs[&id].at, b);
                assert_eq!(rebuilt.supply_hubs[&id].trucks, 3);
                assert_eq!(
                    rebuilt.battle_resources.truck_queues[&actor].available(0),
                    0
                );
                crate::transition::undo_delta(&mut rebuilt, swap.delta()).unwrap();
                crate::transition::undo_delta(&mut rebuilt, create.delta()).unwrap();
                assert_eq!(rebuilt, empty);
                let mut occupied = fresh()
                    .with_initial_prepositioned_assets([crate::PrepositionedAssetState {
                        id: uoc_domain::AssetId(1),
                        at: Some(b),
                        kind: "fixture".into(),
                    }])
                    .unwrap();
                let prior = occupied.state_for_tests().clone();
                assert_eq!(
                    occupied
                        .player_seat(actor)
                        .submit(ActionIntent::new(0, batch.clone())),
                    Err(crate::RuleRejection::TruckPositionNotSupplied.into())
                );
                assert_eq!(occupied.state_for_tests(), &prior);
                // Simulate loss of sources without refreshing start-of-turn flags.
                state.supply_sources.clear();
                assert_eq!(state.supply_hubs[&ids[0]].in_supply, Some(true));
                let before = state.clone();
                for action in [deploy, batch] {
                    let cmd = crate::session::IssuedCommand::for_tests(
                        0,
                        ActionActor::Human(actor),
                        action,
                    );
                    assert_eq!(
                        crate::rules::execute_with(
                            &mut state,
                            cmd,
                            &crate::rules::LegacyRulesUnderReconstruction
                        ),
                        Err(crate::RuleRejection::TruckPositionNotSupplied.into())
                    );
                    assert_eq!(state, before);
                }
            },
        );
    }

    #[test]
    #[ignore = "requires installed Ardennes scenario and matching rasters"]
    fn installed_hq_command_from_routed_bootstrap() {
        use uoc_domain::{ActionIntent, GameAction, HqId, UnitId};
        installed_fixture_with(
            "_packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith",
            true,
            |scenario, layers, table, config| {
                let mut scenario = scenario.clone();
                let faction = scenario.turn_sequence[0];
                scenario.deployment_enabled.insert(faction, false);
                let at = *layers
                    .control
                    .playable_hexes
                    .iter()
                    .find(|id| {
                        scenario.initial_ownership.get(id) == Some(&Some(faction))
                            && layers.land_sea_at(table, **id).unwrap()
                                == Some(uoc_spatial::LandSea::Land)
                    })
                    .unwrap();
                let h = HqId(77);
                let unit_id = UnitId(78);
                scenario.initial_hqs.push(uoc_scenario::InitialHq {
                    id: h,
                    faction,
                    at: Some(at),
                    supply: 3,
                    max_cp: 3,
                    cp: 3,
                    motor_pool_branch: None,
                    motor_pool_flag: false,
                });
                scenario.initial_units.push(uoc_scenario::InitialUnit {
                    legacy_id: unit_id,
                    recovery_movement: Some(uoc_scenario::RecoveryMovement::Other),
                    hq: Some(h),
                    has_equipment: false,
                    has_defense_flag: false,
                    faction,
                    type_name: "fixture".into(),
                    at,
                });
                let mut session = crate::SimulationSession::from_scenario_with_routed_hqs(
                    &scenario,
                    layers,
                    table,
                    config,
                    [(
                        h,
                        (
                            2,
                            Some(crate::HqActionTerms {
                                level: 1,
                                required_level: 1,
                                cost: 1,
                            }),
                        ),
                    )]
                    .into(),
                )
                .unwrap()
                .with_supply_conditions(
                    crate::WeatherState {
                        per_hex: layers
                            .control
                            .playable_hexes
                            .iter()
                            .map(|id| (*id, crate::WeatherKind::Dry))
                            .collect(),
                    },
                    [(
                        unit_id,
                        crate::InitialSupplyCondition {
                            level: 0,
                            xp: 100,
                            ap: 0,
                            mp: 0,
                        },
                    )]
                    .into(),
                )
                .unwrap();
                session
                    .player_seat(faction)
                    .submit(ActionIntent::new(
                        0,
                        GameAction::EmergencySupply { hq_id: h, unit_id },
                    ))
                    .unwrap();
                let state = session.state_for_tests();
                assert_eq!(state.hqs[&h].command_points, 2);
                let u = &state.units[&unit_id];
                assert_eq!(
                    (
                        u.supply_level,
                        u.supplied_by,
                        u.action_points,
                        u.move_points
                    ),
                    (3, 1, 3, 1)
                );
            },
        );
    }
    fn check_installed_search(
        dir: &str,
        turns: u32,
        destroyed_side: Option<[usize; 3]>,
        ruined_uv: Option<[usize; 2]>,
    ) {
        use uoc_spatial::legacy_grid::LegacyUv;
        let InstalledFixture {
            mut state,
            terrain,
            vectors,
            table,
            costs,
            config,
        } = installed_fixture(dir, false);
        let grid = terrain.grid();
        let ruined = ruined_uv.map(|[u, v]| grid.id(LegacyUv { u, v }).unwrap());
        let cities = &state.map_object_baseline.as_ref().unwrap().cities;
        if let Some(target) = ruined {
            assert!(cities.contains(&target));
            assert!(
                cities.len() > 1,
                "expected an unaffected city for comparison"
            );
        }
        for &id in state.map().cells().keys() {
            assert_eq!(
                StateInfrastructure(&state).ruined_city(id).unwrap(),
                Some(id) == ruined,
                "city status at {id:?}"
            );
        }
        // is_uv_sea reads the resolved raster even at masked cells
        // (decompiled_vector_map_base.py:358-359). Check the mask separately.
        assert!(
            state
                .map()
                .cells()
                .values()
                .any(|c| c.terrain_tag == "undefined")
        );
        for &id in state.map().cells().keys() {
            assert_eq!(
                state.map().land_sea(id),
                table.land_sea(terrain.resolved_code_at(id).unwrap()),
                "land/sea classification at {id:?}"
            );
        }
        for expected in [
            Some(uoc_spatial::LandSea::Land),
            Some(uoc_spatial::LandSea::Sea),
        ] {
            assert!(
                state
                    .map()
                    .cells()
                    .keys()
                    .any(|&id| state.map().land_sea(id) == expected)
            );
        }
        // Explicit test-only dynamic inputs, not imported scenario conditions.
        state.stragglers_complete = true;
        for &id in &state.playable_hexes {
            state.weather.per_hex.insert(id, crate::WeatherKind::Dry);
        }
        let policy = BattleEdgePolicy {
            state: &state,
            terrain: &terrain,
            vectors: &vectors,
            table: &table,
            config: &config,
            infrastructure: &StateInfrastructure(&state),
        };
        assert_eq!(state.num_turns(), turns);
        let destroyed = &state.infrastructure.destroyed_bridges;
        assert_eq!(destroyed.len(), usize::from(destroyed_side.is_some()));
        if let Some(expected) = destroyed_side {
            let edge = *destroyed.first().unwrap();
            let side = grid.edge_uvt(edge.low, edge.high).unwrap();
            assert_eq!([side.u, side.v, side.t], expected);
            assert!(
                state
                    .map_object_baseline
                    .as_ref()
                    .unwrap()
                    .permanent_bridges
                    .contains(&edge)
            );
            assert_eq!(policy.infrastructure.bridge(edge).unwrap(), Bridge::None);
        }
        let faction = FactionId(1);
        let owned = |id: HexId| {
            state.playable_hexes.contains(&id)
                && state.ownership.hex_owner.get(&id) == Some(&Some(faction))
        };
        // Select an owned, fully defined neighborhood where a real static edge
        // changes the cost relative to the destination-only baseline.
        let seed = state
            .playable_hexes
            .iter()
            .copied()
            .find(|&id| {
                if !owned(id) || costs[&id].is_none() {
                    return false;
                }
                let neighbors: Vec<_> = grid
                    .neighbors(id)
                    .unwrap()
                    .into_iter()
                    .flatten()
                    .filter(|&n| owned(n))
                    .collect();
                if neighbors
                    .iter()
                    .any(|&n| terrain.code_at(n).unwrap().is_none())
                {
                    return false;
                }
                let mut changed = false;
                let mut reachable = false;
                for next in neighbors {
                    let (barrier, traffic) =
                        match static_edge_features(vectors.edge(id, next).unwrap()) {
                            // Do not use an ambiguous neighborhood for this positive fixture.
                            Err(LogisticsError::UnverifiedCostPolicy) => return false,
                            result => result.unwrap(),
                        };
                    let step = policy
                        .step(id, next, HexEdge::new(id, next).unwrap())
                        .unwrap();
                    changed |= (barrier != Barrier::None
                        || traffic != uoc_logistics::supply_cost::Traffic::None)
                        && step != costs[&next];
                    reachable |= step
                        .is_some_and(|s| SupplyLabel::start(1, 0).advance(s).unwrap().is_some());
                }
                changed && reachable
            })
            .expect("Louisiana contains an owned neighborhood with a nontrivial edge cost");
        let field = search_controlled_supply(
            &state,
            faction,
            &grid.topology().unwrap(),
            &[(seed, SupplyLabel::start(1, 0))],
            &policy,
            2000,
        )
        .unwrap();
        assert!(field.len() > 1);
        assert!(field.keys().copied().all(owned));
    }
}
