//! Typed adapter for the numerical portion of supply-network construction.
//!
//! The caller owns the graph, source eligibility, connection order and live facts.

use crate::LogisticsError;
use uoc_kernel::network;

#[derive(Clone, Copy)]
pub struct SupplyDeficit(network::SupplyDeficit);

impl SupplyDeficit {
    pub fn from_value(value: i32) -> Option<Self> {
        network::supply_deficit(value).map(Self)
    }
}

pub fn source_seed_disruption(
    phase: SupplyDeficit,
    source: SupplyDeficit,
    ruined_city_penalty: u32,
) -> Result<u32, LogisticsError> {
    network::source_seed_disruption(phase.0, source.0, ruined_city_penalty)
        .ok_or(LogisticsError::SupplyLabelOverflow)
}

pub fn hub_seed_disruption(upstream: u32, hub: SupplyDeficit) -> Result<u32, LogisticsError> {
    network::hub_seed_disruption(upstream, hub.0).ok_or(LogisticsError::SupplyLabelOverflow)
}

pub fn road_upstream_disruption(base: u32, truck_penalty: u32) -> Result<u32, LogisticsError> {
    network::add_traffic_disruption(base, truck_penalty).ok_or(LogisticsError::SupplyLabelOverflow)
}

pub fn rail_edge_disruption(city: u32, bridge: u32) -> Result<u32, LogisticsError> {
    network::add_traffic_disruption(city, bridge).ok_or(LogisticsError::SupplyCostOverflow)
}

pub fn next_road_distance(distance: u32) -> Result<u32, LogisticsError> {
    network::next_road_distance(distance).ok_or(LogisticsError::SupplyLabelOverflow)
}

pub fn next_bounded_distance(distance: u32, limit: u32) -> Option<u32> {
    network::next_bounded_distance(distance, limit)
}

pub fn merge_road_metrics(current: (u32, u32), incoming: (u32, u32)) -> (u32, u32) {
    network::merge_road_metrics(current, incoming)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_values_are_checked_before_seed_arithmetic() {
        for invalid in [i32::MIN, -1, 101, i32::MAX] {
            assert!(SupplyDeficit::from_value(invalid).is_none());
        }

        let full = SupplyDeficit::from_value(100).unwrap();
        let empty = SupplyDeficit::from_value(0).unwrap();
        assert_eq!(source_seed_disruption(full, full, 0), Ok(0));
        assert_eq!(source_seed_disruption(empty, empty, 12), Ok(212));
        assert_eq!(hub_seed_disruption(30, full), Ok(30));
        assert_eq!(hub_seed_disruption(30, empty), Ok(130));
    }

    #[test]
    fn seed_and_upstream_additions_preserve_exact_overflow_boundaries() {
        let phase = SupplyDeficit::from_value(75).unwrap();
        let source = SupplyDeficit::from_value(50).unwrap();
        let hub = SupplyDeficit::from_value(99).unwrap();
        let max_ruins = u32::MAX - 75;

        assert_eq!(
            source_seed_disruption(phase, source, max_ruins),
            Ok(u32::MAX)
        );
        assert_eq!(
            source_seed_disruption(phase, source, max_ruins + 1),
            Err(LogisticsError::SupplyLabelOverflow),
        );
        let upstream = road_upstream_disruption(u32::MAX - 2, 1).unwrap();
        assert_eq!(hub_seed_disruption(upstream, hub), Ok(u32::MAX));
        assert_eq!(
            hub_seed_disruption(u32::MAX, hub),
            Err(LogisticsError::SupplyLabelOverflow),
        );
        assert_eq!(
            road_upstream_disruption(u32::MAX, 1),
            Err(LogisticsError::SupplyLabelOverflow),
        );
        assert_eq!(
            rail_edge_disruption(u32::MAX, 1),
            Err(LogisticsError::SupplyCostOverflow),
        );
    }

    #[test]
    fn road_metrics_combine_independently_and_distances_do_not_wrap() {
        let low_disruption = (3, 13);
        let short_route = (7, 4);
        assert_eq!(merge_road_metrics(low_disruption, short_route), (3, 4));
        assert_eq!(merge_road_metrics(short_route, low_disruption), (3, 4));
        assert_eq!(next_road_distance(0), Ok(1));
        assert_eq!(next_road_distance(u32::MAX - 1), Ok(u32::MAX));
        assert_eq!(
            next_road_distance(u32::MAX),
            Err(LogisticsError::SupplyLabelOverflow),
        );
        assert_eq!(next_bounded_distance(0, 0), None);
        assert_eq!(next_bounded_distance(5, 4), None);
        assert_eq!(
            next_bounded_distance(u32::MAX - 1, u32::MAX),
            Some(u32::MAX)
        );
        assert_eq!(next_bounded_distance(u32::MAX, u32::MAX), None);
    }
}
