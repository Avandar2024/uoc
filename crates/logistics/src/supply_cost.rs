//! Data-driven supply edge cost. The caller supplies all terrain and live facts.
//!
//! Source: `state/game/decompiled_router_supply.py:14-94`, with traffic type
//! mapping from `tools/map/decompiled_vector_map_base.py:486-496`. This does
//! not load a map, calculate ownership, or implement supply-source connectivity.

use crate::LogisticsError;
use crate::supply_label::{SupplyMovementCost, SupplyStep};
use crate::supply_search::SupplyStepPolicy;
use uoc_domain::{HexEdge, HexId};
use uoc_kernel::supply::sum_edge_charges;
use uoc_spatial::legacy_grid::LegacyEdgeSamples;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainMovement {
    Blocked,
    Points(u32),
    ExhaustA,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relief {
    Other,
    Mountain,
    Alpine,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weather {
    Dry,
    Snow,
    Mud,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Barrier {
    None,
    MinorRiver,
    MajorRiver,
    OtherRiver,
    Ridge,
    Escarpment,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bridge {
    None,
    Permanent,
    Pontoon,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Traffic {
    None,
    Rail,
    Road,
    DirtRoad,
}

/// Interpret static edge rasters for supply. Live bridge state is supplied
/// separately. Supply reads the resolved edge arrays, not the `undef_*` line
/// markers (router_supply.py:29-30,61-83). Unrecognized costs still fail closed.
/// Sources: `tools/map/decompiled_vector_map_base.py:461-466,486-496` and
/// `tools/map/processing/decompiled_calculate_rivers.py:94`,
/// `tools/map/processing/decompiled_calculate_traffic.py:17-25`.
pub fn static_edge_features(
    samples: LegacyEdgeSamples,
) -> Result<(Barrier, Traffic), LogisticsError> {
    let barrier = match samples.river.kind {
        0 | 3 => Barrier::None,
        1 => Barrier::MinorRiver,
        2 => Barrier::MajorRiver,
        4 => Barrier::OtherRiver,
        5 => Barrier::Ridge,
        6 => Barrier::Escarpment,
        _ => return Err(LogisticsError::UnverifiedCostPolicy),
    };
    let traffic = if samples.rail.line_id != 0 {
        Traffic::Rail
    } else {
        match samples.road.kind {
            0 => Traffic::None,
            1 => Traffic::Road,
            2 => Traffic::DirtRoad,
            _ => return Err(LogisticsError::UnverifiedCostPolicy),
        }
    };
    Ok((barrier, traffic))
}

/// Every field is required: callers must not convert unknown facts to defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupplyEdgeFacts {
    /// Destination is positionable and owned by the routing faction.
    pub destination_allowed: bool,
    pub terrain: TerrainMovement,
    pub relief: Relief,
    pub weather: Weather,
    pub ruined_city: bool,
    pub blocking_stragglers: bool,
    pub barrier: Barrier,
    pub bridge: Bridge,
    pub traffic: Traffic,
}

/// Values come from the selected game configuration, not built-in constants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupplyCostParameters {
    pub ridge: u32,
    pub ruined_city: u32,
    pub blocking_stragglers: u32,
    pub mountain: u32,
    pub alpine: u32,
    pub mud: u32,
    pub snow: u32,
    pub minor_river: u32,
    pub pontoon_minor: u32,
    pub pontoon_major: u32,
}

/// A complete set of facts for one directed edge. Missing data must be an error.
pub trait SupplyEdgeSource {
    fn facts(
        &self,
        from: HexId,
        to: HexId,
        edge: HexEdge,
    ) -> Result<SupplyEdgeFacts, LogisticsError>;
}

pub struct ConfiguredSupplyPolicy<'a> {
    pub parameters: SupplyCostParameters,
    pub source: &'a dyn SupplyEdgeSource,
}

impl SupplyStepPolicy for ConfiguredSupplyPolicy<'_> {
    fn step(
        &self,
        from: HexId,
        to: HexId,
        edge: HexEdge,
    ) -> Result<Option<SupplyStep>, LogisticsError> {
        calculate_supply_step(&self.parameters, self.source.facts(from, to, edge)?)
    }
}

/// Calculate a step with disruption enabled. Blocked terrain, ownership or
/// crossings yield None. Overflow yields an error rather than a partial result.
pub fn calculate_supply_step(
    p: &SupplyCostParameters,
    facts: SupplyEdgeFacts,
) -> Result<Option<SupplyStep>, LogisticsError> {
    if !facts.destination_allowed {
        return Ok(None);
    }
    let mut movement = match facts.terrain {
        TerrainMovement::Blocked => return Ok(None),
        TerrainMovement::Points(value @ 1..=3) => SupplyMovementCost::points(value),
        TerrainMovement::Points(_) => return Err(LogisticsError::InvalidInput),
        TerrainMovement::ExhaustA => SupplyMovementCost::ExhaustA,
    };
    let base_disruption = sum_edge_charges(
        if facts.ruined_city { p.ruined_city } else { 0 },
        if facts.blocking_stragglers {
            p.blocking_stragglers
        } else {
            0
        },
        match facts.relief {
            Relief::Mountain => p.mountain,
            Relief::Alpine => p.alpine,
            Relief::Other => 0,
        },
    )
    .ok_or(LogisticsError::SupplyCostOverflow)?;

    let mut crossing_disruption = 0;
    match facts.barrier {
        Barrier::Ridge => {
            if let SupplyMovementCost::Points(points) = movement {
                movement = SupplyMovementCost::points(
                    sum_edge_charges(points.0, p.ridge, 0)
                        .ok_or(LogisticsError::SupplyCostOverflow)?,
                );
            }
        }
        Barrier::Escarpment if facts.traffic == Traffic::None => return Ok(None),
        Barrier::MinorRiver | Barrier::MajorRiver | Barrier::OtherRiver => {
            if facts.bridge == Bridge::None {
                return if facts.barrier == Barrier::MinorRiver {
                    let disruption = sum_edge_charges(base_disruption, p.minor_river, 0)
                        .ok_or(LogisticsError::SupplyCostOverflow)?;
                    Ok(Some(SupplyStep::new(
                        SupplyMovementCost::ExhaustA3,
                        disruption,
                    )))
                } else {
                    Ok(None)
                };
            }
            if facts.bridge == Bridge::Pontoon {
                crossing_disruption = if facts.barrier == Barrier::MajorRiver {
                    p.pontoon_major
                } else {
                    p.pontoon_minor
                };
            }
        }
        Barrier::None | Barrier::Escarpment => {}
    }
    let traffic_applies = !facts.blocking_stragglers
        && match facts.traffic {
            Traffic::Rail | Traffic::Road => true,
            Traffic::DirtRoad => facts.weather != Weather::Mud,
            Traffic::None => false,
        };
    let weather_disruption = if traffic_applies {
        movement = SupplyMovementCost::points(1);
        0
    } else {
        match facts.weather {
            Weather::Mud => p.mud,
            Weather::Snow => p.snow,
            Weather::Dry => 0,
        }
    };
    let disruption = sum_edge_charges(base_disruption, crossing_disruption, weather_disruption)
        .ok_or(LogisticsError::SupplyCostOverflow)?;
    Ok(Some(SupplyStep::new(movement, disruption)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use uoc_numerics::vector_raster::VectorSample;

    #[test]
    fn static_edges_apply_river_codes_rail_priority_and_reject_uncertainty() {
        let sample = VectorSample {
            line_id: 0,
            kind: 0,
            undefined_line_id: 0,
        };
        let mut edge = LegacyEdgeSamples {
            river: sample,
            road: sample,
            rail: sample,
        };
        for (kind, barrier) in [
            (0, Barrier::None),
            (1, Barrier::MinorRiver),
            (2, Barrier::MajorRiver),
            (3, Barrier::None),
            (4, Barrier::OtherRiver),
            (5, Barrier::Ridge),
            (6, Barrier::Escarpment),
        ] {
            edge.river.kind = kind;
            assert_eq!(static_edge_features(edge).unwrap().0, barrier);
        }
        edge.river.kind = 0;
        edge.road.kind = 2;
        assert_eq!(static_edge_features(edge).unwrap().1, Traffic::DirtRoad);
        edge.rail.line_id = 15;
        assert_eq!(static_edge_features(edge).unwrap().1, Traffic::Rail);
        edge.river.undefined_line_id = 42;
        edge.road.undefined_line_id = 43;
        edge.rail.undefined_line_id = 44;
        assert_eq!(
            static_edge_features(edge).unwrap(),
            (Barrier::None, Traffic::Rail)
        );
        edge.rail.line_id = 0;
        assert_eq!(
            static_edge_features(edge).unwrap(),
            (Barrier::None, Traffic::DirtRoad)
        );
        edge.road.kind = 255;
        assert!(matches!(
            static_edge_features(edge),
            Err(LogisticsError::UnverifiedCostPolicy)
        ));
        edge.road.kind = 0;
        edge.river.kind = 7;
        assert!(matches!(
            static_edge_features(edge),
            Err(LogisticsError::UnverifiedCostPolicy)
        ));
    }

    struct FixedFacts(SupplyEdgeFacts);
    impl SupplyEdgeSource for FixedFacts {
        fn facts(
            &self,
            _from: HexId,
            _to: HexId,
            _edge: HexEdge,
        ) -> Result<SupplyEdgeFacts, LogisticsError> {
            Ok(self.0)
        }
    }

    fn params() -> SupplyCostParameters {
        SupplyCostParameters {
            ridge: 2,
            ruined_city: 3,
            blocking_stragglers: 4,
            mountain: 5,
            alpine: 6,
            mud: 7,
            snow: 8,
            minor_river: 9,
            pontoon_minor: 10,
            pontoon_major: 11,
        }
    }
    fn facts() -> SupplyEdgeFacts {
        SupplyEdgeFacts {
            destination_allowed: true,
            terrain: TerrainMovement::Points(2),
            relief: Relief::Other,
            weather: Weather::Dry,
            ruined_city: false,
            blocking_stragglers: false,
            barrier: Barrier::None,
            bridge: Bridge::None,
            traffic: Traffic::None,
        }
    }

    #[test]
    fn roads_weather_and_blocking_stragglers_follow_explicit_inputs() {
        let p = params();
        let mut f = facts();
        f.weather = Weather::Mud;
        assert_eq!(
            calculate_supply_step(&p, f).unwrap(),
            Some(SupplyStep::new(SupplyMovementCost::points(2), 7))
        );
        f.traffic = Traffic::Road;
        assert_eq!(
            calculate_supply_step(&p, f).unwrap(),
            Some(SupplyStep::new(SupplyMovementCost::points(1), 0))
        );
        f.traffic = Traffic::DirtRoad;
        assert_eq!(
            calculate_supply_step(&p, f).unwrap(),
            Some(SupplyStep::new(SupplyMovementCost::points(2), 7))
        );
        f.traffic = Traffic::Rail;
        f.blocking_stragglers = true;
        assert_eq!(
            calculate_supply_step(&p, f).unwrap(),
            Some(SupplyStep::new(SupplyMovementCost::points(2), 11))
        );
    }

    #[test]
    fn crossings_and_ridge_handle_special_costs_and_disruption() {
        let p = params();
        let mut f = facts();
        f.relief = Relief::Mountain;
        f.ruined_city = true;
        f.weather = Weather::Snow;
        f.barrier = Barrier::MinorRiver;
        assert_eq!(
            calculate_supply_step(&p, f).unwrap(),
            Some(SupplyStep::new(SupplyMovementCost::ExhaustA3, 17))
        );
        f.barrier = Barrier::MajorRiver;
        assert_eq!(calculate_supply_step(&p, f).unwrap(), None);
        f.bridge = Bridge::Pontoon;
        assert_eq!(
            calculate_supply_step(&p, f).unwrap(),
            Some(SupplyStep::new(SupplyMovementCost::points(2), 27))
        );
        f.barrier = Barrier::Ridge;
        f.bridge = Bridge::None;
        assert_eq!(
            calculate_supply_step(&p, f).unwrap(),
            Some(SupplyStep::new(SupplyMovementCost::points(4), 16))
        );
        f.barrier = Barrier::Escarpment;
        assert_eq!(calculate_supply_step(&p, f).unwrap(), None);
        f.traffic = Traffic::Road;
        assert_eq!(
            calculate_supply_step(&p, f).unwrap(),
            Some(SupplyStep::new(SupplyMovementCost::points(1), 8))
        );
    }

    #[test]
    fn rejects_blocked_inputs_and_checked_overflow() {
        let mut f = facts();
        f.destination_allowed = false;
        assert_eq!(calculate_supply_step(&params(), f).unwrap(), None);
        f.destination_allowed = true;
        f.terrain = TerrainMovement::Blocked;
        assert_eq!(calculate_supply_step(&params(), f).unwrap(), None);
        f.terrain = TerrainMovement::Points(3);
        f.barrier = Barrier::Ridge;
        let mut p = params();
        p.ridge = u32::MAX;
        assert_eq!(
            calculate_supply_step(&p, f),
            Err(LogisticsError::SupplyCostOverflow)
        );
        f.traffic = Traffic::Road;
        assert_eq!(
            calculate_supply_step(&p, f),
            Err(LogisticsError::SupplyCostOverflow)
        );
        f.terrain = TerrainMovement::Points(0);
        assert_eq!(
            calculate_supply_step(&params(), f),
            Err(LogisticsError::InvalidInput)
        );
    }

    #[test]
    fn base_overflow_precedes_crossing_rejection_and_edge_charges_stay_uncapped() {
        let mut p = params();
        p.ruined_city = u32::MAX;
        let mut f = facts();
        f.ruined_city = true;
        f.blocking_stragglers = true;
        f.barrier = Barrier::MajorRiver;
        assert_eq!(
            calculate_supply_step(&p, f),
            Err(LogisticsError::SupplyCostOverflow)
        );
        f.blocking_stragglers = false;
        assert_eq!(calculate_supply_step(&p, f), Ok(None));

        p.ruined_city = u32::MAX - p.pontoon_major - p.snow;
        f.bridge = Bridge::Pontoon;
        f.weather = Weather::Snow;
        assert_eq!(
            calculate_supply_step(&p, f),
            Ok(Some(SupplyStep::new(
                SupplyMovementCost::points(2),
                u32::MAX
            )))
        );
        p.ruined_city += 1;
        assert_eq!(
            calculate_supply_step(&p, f),
            Err(LogisticsError::SupplyCostOverflow)
        );
    }

    #[test]
    fn configured_policy_drives_bounded_search_on_legacy_topology() {
        use crate::supply_label::SupplyLabel;
        use crate::supply_search::search_supply_field;
        use uoc_spatial::legacy_grid::{LegacyGrid, LegacyUv};
        let grid = LegacyGrid::new(3, 1, 3).unwrap();
        let origin = grid.id(LegacyUv { u: 0, v: 0 }).unwrap();
        let end = grid.id(LegacyUv { u: 2, v: 0 }).unwrap();
        let graph = grid.topology().unwrap();
        let mut f = facts();
        f.traffic = Traffic::Road;
        let source = FixedFacts(f);
        let policy = ConfiguredSupplyPolicy {
            parameters: params(),
            source: &source,
        };
        let field = search_supply_field(&graph, &[(origin, SupplyLabel::start(2, 0))], &policy, 20)
            .unwrap();
        assert_eq!(field[&end].reach.0, 1);
        assert_eq!(field[&end].disruption.0, 0);
        f.destination_allowed = false;
        let blocked = FixedFacts(f);
        let policy = ConfiguredSupplyPolicy {
            parameters: params(),
            source: &blocked,
        };
        let field = search_supply_field(&graph, &[(origin, SupplyLabel::start(2, 0))], &policy, 20)
            .unwrap();
        assert!(!field.contains_key(&end));
    }
}
