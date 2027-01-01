#![forbid(unsafe_code)]
//! Scenario documents, variants and initial conditions (not runtime game state).
pub mod campaign_route;
pub mod error;
pub mod feature_locations;
pub mod fixtures;
pub mod initial_control;
pub mod map_metadata;
pub mod scenario_rasters;
pub mod supply_config;
pub mod supply_sources;
pub mod terrain_supply;
pub use error::*;
use std::collections::{BTreeMap, BTreeSet};
use uoc_domain::{FactionId, HexEdge, HexId, ScenarioId, SupplyHubId, SupplySourceId, UnitId};
use uoc_spatial::HexMap;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioDefinition {
    pub id: ScenarioId,
    pub map_name: String,
    pub map: HexMap,
    pub turn_sequence: Vec<FactionId>,
    pub playable_hexes: BTreeSet<HexId>,
    pub initial_ownership: BTreeMap<HexId, Option<FactionId>>,
    pub initial_fow: BTreeMap<FactionId, BTreeSet<HexId>>,
    pub deployment_enabled: BTreeMap<FactionId, bool>,
    pub initial_units: Vec<InitialUnit>,
    pub initial_hqs: Vec<InitialHq>,
    /// None means not imported; Some(empty) explicitly describes no hubs.
    pub initial_supply_hubs: Option<Vec<InitialSupplyHub>>,
    /// Declarations in load order. None means they were not imported.
    pub initial_supply_sources: Option<Vec<(SupplySourceId, supply_sources::InitialSupplySource)>>,
    /// Each absent faction has unknown truck data; an empty vector is known empty.
    pub initial_truck_queues: BTreeMap<FactionId, Vec<u32>>,
    /// Initial effective value per faction, after any caller-selected overrides.
    pub initial_supply_values: BTreeMap<FactionId, u8>,
    /// None means map-object data was not imported; Some contains complete lists.
    pub initial_map_objects: Option<InitialMapObjects>,
    pub variants: Vec<ScenarioVariant>,
    pub balance: ScenarioParameters,
}
/// Complete static map objects and their explicitly imported initial state.
/// A pontoon value is true while it is under construction.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InitialMapObjects {
    pub permanent_bridges: BTreeSet<HexEdge>,
    pub destroyed_bridges: BTreeSet<HexEdge>,
    pub pontoon_bridges: BTreeMap<HexEdge, bool>,
    pub cities: BTreeSet<HexId>,
    pub ruined_cities: BTreeSet<HexId>,
}

impl InitialMapObjects {
    fn validate_for_map(&self, map: &HexMap) -> Result<(), ScenarioValidationError> {
        if !self.destroyed_bridges.is_subset(&self.permanent_bridges)
            || !self.ruined_cities.is_subset(&self.cities)
            || self
                .pontoon_bridges
                .keys()
                .any(|edge| self.permanent_bridges.contains(edge))
            || self
                .permanent_bridges
                .iter()
                .chain(self.pontoon_bridges.keys())
                .any(|edge| !map.edges().contains_key(edge))
            || self.cities.iter().any(|hex| !map.has_hex(*hex))
        {
            return Err(ScenarioValidationError::InvalidMapObjects);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InitialSupplyHub {
    pub id: SupplyHubId,
    pub faction: FactionId,
    pub at: HexId,
    pub trucks: i32,
    pub value: i32,
}

impl InitialSupplyHub {
    /// Input schema limits, independent of the simulation's allocation policy.
    pub const MAX_TRUCKS: u8 = 5;
}

// The file format defaults omitted values to full. Explicit values use the
// same validity predicate as routing, including signed direct inputs.
fn full_supply_value() -> u8 {
    100
}

fn valid_supply_value(value: impl Into<i32>) -> bool {
    uoc_kernel::network::supply_deficit(value.into()).is_some()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InitialHq {
    pub id: uoc_domain::HqId,
    pub faction: FactionId,
    pub at: Option<HexId>,
    pub supply: u8,
    pub max_cp: i32,
    pub cp: i32,
    /// Selected motor-pool action branch: (current level, required level).
    pub motor_pool_branch: Option<(u8, u8)>,
    pub motor_pool_flag: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecoveryMovement {
    Mountain,
    Other,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InitialUnit {
    /// Resolved from unit type movement, never inferred from its name.
    pub recovery_movement: Option<RecoveryMovement>,
    pub legacy_id: UnitId,
    pub hq: Option<uoc_domain::HqId>,
    pub has_equipment: bool,
    /// Any of no-retreat, rearguard, elastic defense at battle start.
    pub has_defense_flag: bool,
    /// The initial faction is document data, not a guessed entity rule.
    pub faction: FactionId,
    pub type_name: String,
    /// Placement is a logical `HexId`; legacy `uv` must be converted at import.
    pub at: HexId,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioVariant {
    pub name: String,
    pub changes_ref: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScenarioParameters {
    pub weather_hint: Option<String>,
    pub environment: Option<String>,
    /// Legacy `base_num_turns`: the scenario's nominal turn count (`Gamelike.num_turns`).
    pub base_num_turns: u32,
    pub raw_config_ref: Option<String>, // prevents inventing poorly understood constants
}

impl ScenarioDefinition {
    // Mirror load_battle's placement checks for both direct construction and
    // proposed control changes. An HQ without a placement needs no map cell.
    fn validate_placements(
        &self,
        playable: &BTreeSet<HexId>,
    ) -> Result<(), ScenarioValidationError> {
        for hq in &self.initial_hqs {
            if let Some(at) = hq.at
                && !playable.contains(&at)
            {
                return Err(ScenarioValidationError::UnplayableHqHex(hq.id, at));
            }
        }
        for unit in &self.initial_units {
            if !playable.contains(&unit.at) {
                return Err(ScenarioValidationError::UnplayableUnitHex(
                    unit.legacy_id,
                    unit.at,
                ));
            }
        }
        Ok(())
    }

    /// Structural validation only: every referenced hex, faction and unit id must
    /// resolve, and the definition must describe at least one playable turn.
    /// Terrain meaning, deployment legality, supply and combat rules are NOT checked.
    pub fn validate(&self) -> Result<(), ScenarioValidationError> {
        if self.turn_sequence.is_empty() {
            return Err(ScenarioValidationError::EmptyTurnSequence);
        }
        let mut factions = BTreeSet::new();
        for faction in &self.turn_sequence {
            if !factions.insert(*faction) {
                return Err(ScenarioValidationError::DuplicateFaction(*faction));
            }
        }
        // Source evidence: `nonphasing_faction` is `turn_seq[1 - phase]` and supply data is
        // indexed by two phases, so any other length would violate a core game invariant.
        if self.turn_sequence.len() != 2 {
            return Err(ScenarioValidationError::UnsupportedFactionCount(
                self.turn_sequence.len(),
            ));
        }
        if self.playable_hexes.is_empty() {
            return Err(ScenarioValidationError::NoPlayableHexes);
        }
        for hex in &self.playable_hexes {
            if !self.map.has_hex(*hex) {
                return Err(ScenarioValidationError::UnknownPlayableHex(*hex));
            }
        }
        for (hex, owner) in &self.initial_ownership {
            if !self.map.has_hex(*hex) {
                return Err(ScenarioValidationError::UnknownOwnedHex(*hex));
            }
            if let Some(faction) = owner
                && !factions.contains(faction)
            {
                return Err(ScenarioValidationError::UnknownFaction(*faction));
            }
        }
        for (faction, hexes) in &self.initial_fow {
            if !factions.contains(faction) {
                return Err(ScenarioValidationError::UnknownFaction(*faction));
            }
            for hex in hexes {
                if !self.map.has_hex(*hex) {
                    return Err(ScenarioValidationError::UnknownFowHex(*hex));
                }
            }
        }
        for faction in self.deployment_enabled.keys() {
            if !factions.contains(faction) {
                return Err(ScenarioValidationError::UnknownFaction(*faction));
            }
        }
        for faction in self.initial_truck_queues.keys() {
            if !factions.contains(faction) {
                return Err(ScenarioValidationError::UnknownFaction(*faction));
            }
        }
        for (faction, value) in &self.initial_supply_values {
            if !factions.contains(faction) {
                return Err(ScenarioValidationError::UnknownFaction(*faction));
            }
            if !valid_supply_value(*value) {
                return Err(ScenarioValidationError::InvalidPhaseSupplyValue(*faction));
            }
        }
        if let Some(objects) = &self.initial_map_objects {
            objects.validate_for_map(&self.map)?;
        }
        let mut source_ids = BTreeSet::new();
        for (id, source) in self.initial_supply_sources.iter().flatten() {
            if !source_ids.insert(*id) {
                return Err(ScenarioValidationError::DuplicateSupplySource(*id));
            }
            if id.0 == 0 {
                return Err(ScenarioValidationError::InvalidSupplySourceId);
            }
            if !valid_supply_value(source.value) {
                return Err(ScenarioValidationError::InvalidSupplySourceValue(*id));
            }
            if !factions.contains(&source.faction) {
                return Err(ScenarioValidationError::UnknownFaction(source.faction));
            }
            if !self.map.has_hex(source.at) {
                return Err(ScenarioValidationError::UnknownSupplySourceHex(
                    *id, source.at,
                ));
            }
        }
        let mut hub_ids = BTreeSet::new();
        let mut hub_hexes = BTreeSet::new();
        for hub in self.initial_supply_hubs.iter().flatten() {
            // Legacy schema: positive ID, 1..=max_supply_hubs (5), value 0..=100.
            // See state/entities/data_validation/decompiled_supply.py:12-15 and
            // state/decompiled_constants.py:22.
            if hub.id.0 == 0 {
                return Err(ScenarioValidationError::InvalidSupplyHubId);
            }
            if !(1..=i32::from(InitialSupplyHub::MAX_TRUCKS)).contains(&hub.trucks) {
                return Err(ScenarioValidationError::InvalidSupplyHubTrucks(hub.id));
            }
            if !valid_supply_value(hub.value) {
                return Err(ScenarioValidationError::InvalidSupplyHubValue(hub.id));
            }
            if !hub_ids.insert(hub.id) {
                return Err(ScenarioValidationError::DuplicateSupplyHub(hub.id));
            }
            if !hub_hexes.insert(hub.at) {
                return Err(ScenarioValidationError::DuplicateSupplyHubHex(hub.at));
            }
            if !factions.contains(&hub.faction) {
                return Err(ScenarioValidationError::UnknownFaction(hub.faction));
            }
            if !self.map.has_hex(hub.at) {
                return Err(ScenarioValidationError::UnknownSupplyHubHex(hub.id, hub.at));
            }
        }
        let mut hq_factions = BTreeMap::new();
        for hq in &self.initial_hqs {
            if !factions.contains(&hq.faction) {
                return Err(ScenarioValidationError::UnknownFaction(hq.faction));
            }
            if hq.id.0 == 0
                || hq_factions.insert(hq.id, hq.faction).is_some()
                || hq.at.is_some_and(|at| !self.map.has_hex(at))
                || uoc_domain::SupplyLevel::checked(hq.supply).is_none()
                || !(0..=hq.max_cp).contains(&hq.cp)
            {
                return Err(ScenarioValidationError::InvalidHq(hq.id));
            }
        }
        let mut unit_ids = BTreeSet::new();
        let mut occupied = BTreeSet::new();
        for unit in &self.initial_units {
            if unit.legacy_id.0 == 0 {
                return Err(ScenarioValidationError::InvalidUnitId);
            }
            if !unit_ids.insert(unit.legacy_id) {
                return Err(ScenarioValidationError::DuplicateUnit(unit.legacy_id));
            }
            if unit.type_name.trim().is_empty() {
                return Err(ScenarioValidationError::EmptyUnitType(unit.legacy_id));
            }
            if !factions.contains(&unit.faction) {
                return Err(ScenarioValidationError::UnknownFaction(unit.faction));
            }
            // Match the roster checks in scenario_rasters/battle.rs for direct callers.
            if let Some(hq) = unit.hq
                && hq_factions.get(&hq) != Some(&unit.faction)
            {
                return Err(ScenarioValidationError::InvalidUnitHq(unit.legacy_id, hq));
            }
            if !self.map.has_hex(unit.at) {
                return Err(ScenarioValidationError::UnknownUnitHex(
                    unit.legacy_id,
                    unit.at,
                ));
            }
            if !occupied.insert(unit.at) {
                return Err(ScenarioValidationError::DuplicateUnitHex(unit.at));
            }
        }
        self.validate_placements(&self.playable_hexes)?;
        if self.balance.base_num_turns == 0 {
            return Err(ScenarioValidationError::ZeroBaseNumTurns);
        }
        Ok(())
    }
}

/// TODO: main.yml, playable/own/fow npz, map vector data, variants, validation.
/// For campaign-backed inputs use ScenarioRasters::load_battle with explicit
/// raster, faction and catalog selection. This single-path API remains unavailable.
pub fn import_legacy_scenario(
    _root: &std::path::Path,
) -> Result<ScenarioDefinition, ScenarioImportError> {
    Err(ScenarioImportError::NotImplemented)
}

#[cfg(test)]
mod validation_tests {
    use super::*;
    use uoc_domain::{HexEdge, ScenarioId};
    use uoc_spatial::{EdgeFeatures, HexCoord, TerrainCell};

    fn cell(id: HexId) -> TerrainCell {
        TerrainCell {
            id,
            coord: HexCoord {
                u: id.0 as i32,
                v: 0,
            },
            terrain_tag: "synthetic-plain".into(),
            land_sea: None,
            elevation: 0,
        }
    }

    fn valid() -> ScenarioDefinition {
        let map = HexMap::from_parts(
            BTreeMap::from([(HexId(1), cell(HexId(1))), (HexId(2), cell(HexId(2)))]),
            BTreeMap::from([(
                HexEdge::new(HexId(1), HexId(2)).unwrap(),
                EdgeFeatures::default(),
            )]),
        )
        .unwrap();
        ScenarioDefinition {
            id: ScenarioId(1),
            map_name: "synthetic".into(),
            map,
            turn_sequence: vec![FactionId(1), FactionId(2)],
            playable_hexes: BTreeSet::from([HexId(1), HexId(2)]),
            initial_ownership: BTreeMap::from([(HexId(1), Some(FactionId(1)))]),
            initial_fow: BTreeMap::from([(FactionId(2), BTreeSet::from([HexId(1)]))]),
            deployment_enabled: BTreeMap::new(),
            initial_supply_hubs: None,
            initial_supply_sources: None,
            initial_truck_queues: BTreeMap::new(),
            initial_supply_values: BTreeMap::new(),
            initial_map_objects: None,
            initial_hqs: vec![],
            initial_units: vec![InitialUnit {
                recovery_movement: None,
                legacy_id: UnitId(1),
                hq: None,
                has_equipment: false,
                has_defense_flag: false,
                faction: FactionId(1),
                type_name: "synthetic-infantry".into(),
                at: HexId(1),
            }],
            variants: vec![],
            balance: ScenarioParameters {
                base_num_turns: 12,
                ..ScenarioParameters::default()
            },
        }
    }

    #[test]
    fn ownership_accepts_unowned_cells_and_both_turn_factions_only() {
        let mut scenario = valid();
        for owner in [None, Some(FactionId(2))] {
            scenario.initial_ownership.insert(HexId(2), owner);
            assert_eq!(scenario.validate(), Ok(()));
        }
        scenario
            .initial_ownership
            .insert(HexId(2), Some(FactionId(9)));
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::UnknownFaction(FactionId(9)))
        );
    }

    #[test]
    fn starting_units_need_positive_ids_and_distinct_playable_cells() {
        let mut scenario = valid();
        let mut other = scenario.initial_units[0].clone();
        other.legacy_id = UnitId(0);
        other.faction = FactionId(2);
        scenario.initial_units.push(other);
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::InvalidUnitId)
        );
        scenario.initial_units[1].legacy_id = UnitId(2);
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::DuplicateUnitHex(HexId(1)))
        );
        scenario.initial_units[1].at = HexId(2);
        assert_eq!(scenario.validate(), Ok(()));
        scenario.playable_hexes.remove(&HexId(2));
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::UnplayableUnitHex(
                UnitId(2),
                HexId(2)
            ))
        );
    }

    #[test]
    fn assigned_hq_must_exist_and_belong_to_the_unit_faction() {
        let mut scenario = valid();
        let id = uoc_domain::HqId(7);
        scenario.initial_units[0].hq = Some(id);
        let invalid = ScenarioValidationError::InvalidUnitHq(UnitId(1), id);
        assert_eq!(scenario.validate(), Err(invalid.clone()));
        scenario.initial_hqs.push(InitialHq {
            id,
            faction: FactionId(2),
            at: None,
            supply: 0,
            max_cp: 0,
            cp: 0,
            motor_pool_branch: None,
            motor_pool_flag: false,
        });
        assert_eq!(scenario.validate(), Err(invalid));
        scenario.initial_hqs[0].faction = FactionId(1);
        assert_eq!(scenario.validate(), Ok(()));
        scenario.initial_hqs[0].supply = 4;
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::InvalidHq(id))
        );
        scenario.initial_hqs[0].supply = 3;
        assert_eq!(scenario.validate(), Ok(()));
        scenario.initial_hqs[0].at = Some(HexId(2));
        scenario.playable_hexes.remove(&HexId(2));
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::UnplayableHqHex(id, HexId(2)))
        );
    }

    #[test]
    fn supply_inputs_reject_duplicate_and_unknown_references() {
        let mut scenario = valid();
        let hub = InitialSupplyHub {
            id: SupplyHubId(1),
            faction: FactionId(1),
            at: HexId(1),
            trucks: 1,
            value: 100,
        };
        scenario.initial_supply_hubs = Some(vec![hub.clone(), hub.clone()]);
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::DuplicateSupplyHub(SupplyHubId(1)))
        );
        let mut other = hub.clone();
        other.id = SupplyHubId(2);
        scenario.initial_supply_hubs = Some(vec![hub.clone(), other]);
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::DuplicateSupplyHubHex(HexId(1)))
        );
        let mut bad = hub.clone();
        bad.at = HexId(99);
        scenario.initial_supply_hubs = Some(vec![bad]);
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::UnknownSupplyHubHex(
                SupplyHubId(1),
                HexId(99)
            ))
        );
        scenario.initial_supply_hubs = Some(vec![hub]);
        scenario.initial_truck_queues.insert(FactionId(99), vec![]);
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::UnknownFaction(FactionId(99)))
        );
    }

    #[test]
    fn map_objects_validate_static_and_dynamic_references() {
        let mut scenario = valid();
        let edge = HexEdge::new(HexId(1), HexId(2)).unwrap();
        let mut objects = InitialMapObjects::default();
        objects.destroyed_bridges.insert(edge);
        scenario.initial_map_objects = Some(objects.clone());
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::InvalidMapObjects)
        );
        objects.permanent_bridges.insert(edge);
        objects.cities.insert(HexId(1));
        objects.ruined_cities.insert(HexId(1));
        scenario.initial_map_objects = Some(objects.clone());
        assert!(scenario.validate().is_ok());
        objects.pontoon_bridges.insert(edge, false);
        scenario.initial_map_objects = Some(objects);
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::InvalidMapObjects)
        );
    }

    #[test]
    fn map_objects_are_validated_between_phase_values_and_supply_sources() {
        let mut scenario = valid();
        let faction = FactionId(1);
        let source = SupplySourceId(1);
        scenario.initial_supply_values.insert(faction, 101);
        scenario.initial_map_objects = Some(InitialMapObjects {
            cities: [HexId(99)].into(),
            ..Default::default()
        });
        scenario.initial_supply_sources = Some(vec![(
            source,
            supply_sources::InitialSupplySource {
                at: HexId(1),
                faction,
                kind: supply_sources::SourceKind::Rail,
                value: 101,
            },
        )]);
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::InvalidPhaseSupplyValue(faction))
        );
        scenario.initial_supply_values.clear();
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::InvalidMapObjects)
        );
        scenario.initial_map_objects = Some(InitialMapObjects::default());
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::InvalidSupplySourceValue(source))
        );
    }

    #[test]
    fn phase_and_source_values_use_network_bounds_with_distinct_errors() {
        let mut scenario = valid();
        let faction = FactionId(1);
        let id = SupplySourceId(1);
        for value in [0, 100, 101, u8::MAX] {
            scenario.initial_supply_values.insert(faction, value);
            scenario.initial_supply_sources = Some(vec![(
                id,
                supply_sources::InitialSupplySource {
                    at: HexId(1),
                    faction,
                    kind: supply_sources::SourceKind::Rail,
                    value,
                },
            )]);
            if value <= 100 {
                assert_eq!(scenario.validate(), Ok(()));
            } else {
                assert_eq!(
                    scenario.validate(),
                    Err(ScenarioValidationError::InvalidPhaseSupplyValue(faction))
                );
                scenario.initial_supply_values.clear();
                assert_eq!(
                    scenario.validate(),
                    Err(ScenarioValidationError::InvalidSupplySourceValue(id))
                );
            }
        }
    }

    #[test]
    fn initial_supply_hub_schema_enforces_source_boundaries() {
        let mut scenario = valid();
        let mut hub = InitialSupplyHub {
            id: SupplyHubId(1),
            faction: FactionId(1),
            at: HexId(1),
            trucks: 1,
            value: 0,
        };
        scenario.initial_supply_hubs = Some(vec![hub.clone()]);
        assert!(scenario.validate().is_ok());
        hub.trucks = 5;
        hub.value = 100;
        scenario.initial_supply_hubs = Some(vec![hub.clone()]);
        assert!(scenario.validate().is_ok());
        for count in [0, 6] {
            hub.trucks = count;
            scenario.initial_supply_hubs = Some(vec![hub.clone()]);
            assert_eq!(
                scenario.validate(),
                Err(ScenarioValidationError::InvalidSupplyHubTrucks(hub.id))
            );
        }
        hub.trucks = 1;
        for value in [-1, 101] {
            hub.value = value;
            scenario.initial_supply_hubs = Some(vec![hub.clone()]);
            assert_eq!(
                scenario.validate(),
                Err(ScenarioValidationError::InvalidSupplyHubValue(hub.id))
            );
        }
        hub.value = 100;
        hub.id = SupplyHubId(0);
        scenario.initial_supply_hubs = Some(vec![hub]);
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::InvalidSupplyHubId)
        );
    }

    #[test]
    fn synthetic_fixture_is_structurally_valid() {
        assert_eq!(fixtures::synthetic_duel().validate(), Ok(()));
    }
    #[test]
    fn empty_turn_sequence_is_rejected() {
        let mut scenario = valid();
        scenario.turn_sequence.clear();
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::EmptyTurnSequence)
        );
    }
    #[test]
    fn duplicate_faction_is_rejected() {
        let mut scenario = valid();
        scenario.turn_sequence.push(FactionId(1));
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::DuplicateFaction(FactionId(1)))
        );
    }
    #[test]
    fn non_two_phase_sequences_are_rejected() {
        let mut scenario = valid();
        scenario.turn_sequence.pop();
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::UnsupportedFactionCount(1))
        );

        let mut scenario = valid();
        scenario.turn_sequence.push(FactionId(3));
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::UnsupportedFactionCount(3))
        );
    }
    #[test]
    fn no_playable_hexes_is_rejected() {
        let mut scenario = valid();
        scenario.playable_hexes.clear();
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::NoPlayableHexes)
        );
    }
    #[test]
    fn unknown_playable_hex_is_rejected() {
        let mut scenario = valid();
        scenario.playable_hexes.insert(HexId(9));
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::UnknownPlayableHex(HexId(9)))
        );
    }
    #[test]
    fn unknown_fog_hex_and_faction_are_rejected() {
        let mut scenario = valid();
        scenario
            .initial_fow
            .get_mut(&FactionId(2))
            .unwrap()
            .insert(HexId(9));
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::UnknownFowHex(HexId(9)))
        );

        let mut scenario = valid();
        scenario.initial_fow.insert(FactionId(9), BTreeSet::new());
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::UnknownFaction(FactionId(9)))
        );
    }
    #[test]
    fn duplicate_units_and_unknown_placement_are_rejected() {
        let mut scenario = valid();
        let unit = scenario.initial_units[0].clone();
        scenario.initial_units.push(unit);
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::DuplicateUnit(UnitId(1)))
        );

        let mut scenario = valid();
        scenario.initial_units[0].at = HexId(9);
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::UnknownUnitHex(UnitId(1), HexId(9)))
        );
    }
    #[test]
    fn blank_unit_type_and_zero_turn_count_are_rejected() {
        let mut scenario = valid();
        scenario.initial_units[0].type_name = "  ".into();
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::EmptyUnitType(UnitId(1)))
        );

        let mut scenario = valid();
        scenario.balance.base_num_turns = 0;
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::ZeroBaseNumTurns)
        );
    }
    #[test]
    fn unit_faction_must_be_in_turn_sequence() {
        let mut scenario = valid();
        scenario.initial_units[0].faction = FactionId(9);
        assert_eq!(
            scenario.validate(),
            Err(ScenarioValidationError::UnknownFaction(FactionId(9)))
        );
    }
    #[test]
    fn validation_error_keeps_typed_source_chain() {
        use std::error::Error as _;
        let error = ScenarioImportError::from(ScenarioValidationError::EmptyTurnSequence);
        assert!(error.source().is_some());
        assert!(matches!(
            error,
            ScenarioImportError::Validation(ScenarioValidationError::EmptyTurnSequence)
        ));
    }
}
