//! Explicit supply-related fields from a selected game configuration file.
//!
//! `state/gamelike/decompiled_gamelike.py:46-47` loads `config/game.yml`;
//! game constants and scenario variants may change it. The caller must choose
//! the correctly merged configuration; this parser does not apply overrides.
use crate::ScenarioImportError;
use serde::Deserialize;
use std::path::Path;

/// Unknown keys are intentionally ignored because the game file also contains
/// many unrelated settings. Every field below is required and nonnegative.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SupplyConfig {
    pub supply_hubs_ranges: [u32; crate::InitialSupplyHub::MAX_TRUCKS as usize],
    pub supply_hub_road_connection: u32,
    pub supply_source_mp: u32,
    pub supply_ship_distance: u32,
    pub supply_cost_ridge: u32,
    pub supply_disruption_destroyed_city: u32,
    pub supply_disruption_max_stragglers: u32,
    pub supply_disruption_terrain_mtn: u32,
    pub supply_disruption_terrain_alp: u32,
    pub supply_disruption_weather_mud: u32,
    pub supply_disruption_weather_snow: u32,
    pub supply_disruption_minor_river: u32,
    pub supply_disruption_pontoon_minor: u32,
    pub supply_disruption_pontoon_major: u32,
    pub supply_disruption_upstream_truck: u32,
}

impl SupplyConfig {
    /// Parse one selected YAML document; missing, malformed, negative, duplicate
    /// or incorrectly sized required values are errors rather than defaults.
    pub fn parse_yaml(input: &str) -> Result<Self, ScenarioImportError> {
        Ok(serde_yaml_ng::from_str(input)?)
    }

    pub fn load(path: &Path) -> Result<Self, ScenarioImportError> {
        let input = std::fs::read_to_string(path).map_err(|source| ScenarioImportError::Io {
            path: path.to_owned(),
            source,
        })?;
        Self::parse_yaml(&input)
    }

    /// Legacy config lists one entry for each hub size 1 through 5.
    pub fn hub_range(&self, trucks: u32) -> Option<u32> {
        uoc_kernel::network::hub_range(trucks, &self.supply_hubs_ranges)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYNTHETIC: &str = "\
supply_hubs_ranges: [2, 4, 6, 8, 10]\n\
supply_hub_road_connection: 3\n\
supply_source_mp: 2\n\
supply_ship_distance: 1\n\
supply_cost_ridge: 4\n\
supply_disruption_destroyed_city: 1\n\
supply_disruption_max_stragglers: 2\n\
supply_disruption_terrain_mtn: 3\n\
supply_disruption_terrain_alp: 4\n\
supply_disruption_weather_mud: 5\n\
supply_disruption_weather_snow: 6\n\
supply_disruption_minor_river: 7\n\
supply_disruption_pontoon_minor: 8\n\
supply_disruption_pontoon_major: 9\n\
supply_disruption_upstream_truck: 10\n\
unrelated_setting: true\n";

    #[test]
    fn parses_required_fields_and_checks_hub_index() {
        let parsed = SupplyConfig::parse_yaml(SYNTHETIC).unwrap();
        assert_eq!(parsed.hub_range(0), None);
        assert_eq!(parsed.hub_range(1), Some(2));
        assert_eq!(parsed.hub_range(3), Some(6));
        assert_eq!(parsed.hub_range(5), Some(10));
        assert_eq!(parsed.hub_range(6), None);
        assert_eq!(parsed.hub_range(u32::MAX), None);
        assert_eq!(parsed.supply_disruption_weather_mud, 5);
    }

    #[test]
    fn malformed_missing_negative_and_duplicate_values_fail() {
        for bad in [
            SYNTHETIC.replace("[2, 4, 6, 8, 10]", "[1, 2]"),
            SYNTHETIC.replace("supply_source_mp: 2\n", ""),
            SYNTHETIC.replace("supply_source_mp: 2", "supply_source_mp: -1"),
            format!("{SYNTHETIC}supply_source_mp: 3\n"),
        ] {
            assert!(matches!(
                SupplyConfig::parse_yaml(&bad),
                Err(ScenarioImportError::Yaml(_))
            ));
        }
    }

    /// Explicit opt-in, so the workspace test suite never depends on proprietary files.
    #[test]
    #[ignore = "requires UOC_GAME_CONFIG pointing to a local game.yml"]
    fn installed_game_config_smoke() {
        let path = std::env::var_os("UOC_GAME_CONFIG").expect("set UOC_GAME_CONFIG");
        let parsed = SupplyConfig::load(Path::new(&path)).expect("parse installed game config");
        assert!(parsed.hub_range(1).is_some());
        assert!(parsed.hub_range(5).is_some());
        assert!(parsed.hub_range(6).is_none());
    }
}
