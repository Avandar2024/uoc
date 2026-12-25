//! Explicitly synthetic fixture data for structural tests.
//!
//! This is **not** playable content and **not** an imported legacy scenario. Terrain tags
//! carry the `synthetic-` prefix so they can never be mistaken for a recovered terrain
//! catalog. Coordinates are bookkeeping values only; no neighbor convention is implied.

use std::collections::{BTreeMap, BTreeSet};
use uoc_domain::{FactionId, HexEdge, HexId, ScenarioId, UnitId};
use uoc_spatial::{EdgeFeatures, HexCoord, HexMap, TerrainCell};

use crate::{InitialUnit, ScenarioDefinition, ScenarioParameters};

fn cell(id: u32, u: i32, v: i32) -> TerrainCell {
    TerrainCell {
        id: HexId(id),
        coord: HexCoord { u, v },
        terrain_tag: "synthetic-plain".into(),
        land_sea: None,
        elevation: 0,
    }
}

fn feature(river: Option<&str>, traffic: Option<&str>) -> EdgeFeatures {
    EdgeFeatures {
        river_kind: river.map(str::to_owned),
        traffic_kind: traffic.map(str::to_owned),
        ..Default::default()
    }
}

/// A 2×2 synthetic map with two factions, one unit each, and asymmetric fog masks.
pub fn synthetic_duel() -> ScenarioDefinition {
    let cells = BTreeMap::from([
        (HexId(1), cell(1, 0, 0)),
        (HexId(2), cell(2, 1, 0)),
        (HexId(3), cell(3, 0, 1)),
        (HexId(4), cell(4, 1, 1)),
    ]);
    let edges = BTreeMap::from([
        (
            HexEdge::new(HexId(1), HexId(2)).unwrap(),
            feature(None, Some("synthetic-road")),
        ),
        (
            HexEdge::new(HexId(1), HexId(3)).unwrap(),
            feature(Some("synthetic-river"), None),
        ),
        (
            HexEdge::new(HexId(2), HexId(4)).unwrap(),
            feature(None, Some("synthetic-road")),
        ),
        (
            HexEdge::new(HexId(3), HexId(4)).unwrap(),
            feature(None, None),
        ),
    ]);
    let map = HexMap::from_parts(cells, edges).expect("fixture topology is valid by construction");
    ScenarioDefinition {
        id: ScenarioId(1),
        map_name: "synthetic-duel".into(),
        map,
        turn_sequence: vec![FactionId(1), FactionId(2)],
        playable_hexes: BTreeSet::from([HexId(1), HexId(2), HexId(3), HexId(4)]),
        initial_ownership: BTreeMap::from([
            (HexId(1), Some(FactionId(1))),
            (HexId(2), None),
            (HexId(3), Some(FactionId(2))),
            (HexId(4), None),
        ]),
        // `initial_fow` is read as the *hidden* set. See docs/RULE_QUESTIONS.md.
        initial_fow: BTreeMap::from([
            (FactionId(1), BTreeSet::from([HexId(3), HexId(4)])),
            (FactionId(2), BTreeSet::from([HexId(1), HexId(2)])),
        ]),
        deployment_enabled: BTreeMap::from([(FactionId(1), false), (FactionId(2), false)]),
        initial_hqs: vec![],
        initial_units: vec![
            InitialUnit {
                legacy_id: UnitId(1),
                recovery_movement: None,
                has_defense_flag: false,
                hq: None,
                has_equipment: false,
                faction: FactionId(1),
                type_name: "synthetic-rifle".into(),
                at: HexId(1),
            },
            InitialUnit {
                legacy_id: UnitId(2),
                recovery_movement: None,
                has_defense_flag: false,
                hq: None,
                has_equipment: false,
                faction: FactionId(2),
                type_name: "synthetic-rifle".into(),
                at: HexId(3),
            },
        ],
        initial_supply_hubs: None,
        initial_supply_sources: None,
        initial_truck_queues: BTreeMap::new(),
        initial_supply_values: BTreeMap::new(),
        initial_map_objects: None,
        variants: Vec::new(),
        balance: ScenarioParameters {
            weather_hint: None,
            environment: Some("synthetic".into()),
            base_num_turns: 12,
            raw_config_ref: Some("synthetic-fixture".into()),
        },
    }
}
