//! Static raster inputs for one explicitly selected map/scenario pair.
pub mod battle;
use crate::{
    InitialSupplyHub, ScenarioImportError, initial_control::InitialControl,
    map_metadata::MapMetadata,
};
use std::{
    collections::BTreeMap,
    num::NonZeroU32,
    path::{Path, PathBuf},
};
use uoc_domain::{FactionId, SupplyHubId};
use uoc_spatial::legacy_grid::{LegacyTerrainGrid, LegacyUv, LegacyVectorGrid};

pub struct ScenarioRasters {
    map_name: String,
    map_root: PathBuf,
    scenario_root: PathBuf,
    phase_factions: BTreeMap<String, FactionId>,
    metadata: MapMetadata,
    max_cells: usize,
    /// Phase order from main.yml, resolved using caller-owned faction identities.
    pub turn_sequence: [FactionId; 2],
    /// Nominal base scenario length; excludes campaign adjustments.
    pub base_num_turns: NonZeroU32,
    pub terrain: LegacyTerrainGrid,
    pub vectors: LegacyVectorGrid,
    pub control: InitialControl,
}

#[derive(serde::Deserialize)]
struct ScenarioHeader {
    map_name: String,
    turn_seq: [String; 2],
    base_num_turns: NonZeroU32,
}

impl ScenarioHeader {
    fn turn_sequence(
        &self,
        factions: &BTreeMap<&str, FactionId>,
    ) -> Result<[FactionId; 2], ScenarioImportError> {
        let resolve = |name: &str| {
            factions
                .get(name)
                .copied()
                .ok_or(ScenarioImportError::InvalidData {
                    reason: "unmapped scenario faction",
                })
        };
        let ids = [resolve(&self.turn_seq[0])?, resolve(&self.turn_seq[1])?];
        if ids[0] == ids[1] {
            return Err(ScenarioImportError::InvalidData {
                reason: "scenario phases must resolve to distinct factions",
            });
        }
        Ok(ids)
    }
}

fn map_name(map_name: &str) -> Result<&str, ScenarioImportError> {
    if map_name.is_empty()
        || !map_name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(ScenarioImportError::InvalidData {
            reason: "invalid scenario map name",
        });
    }
    Ok(map_name)
}

#[derive(Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct BridgeOverrides {
    #[serde(default)]
    map: Vec<([usize; 3], DamageStatus)>,
    #[serde(default)]
    gamelike: Vec<([usize; 3], PontoonStatus)>,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PontoonStatus {
    #[serde(default)]
    in_build: bool,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct DamageStatus {
    #[serde(default)]
    in_repair: bool,
}

#[derive(Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CityOverrides {
    #[serde(default)]
    map: Vec<([usize; 2], DamageStatus)>,
}

impl CityOverrides {
    fn ruined_cells(
        self,
        grid: uoc_spatial::legacy_grid::LegacyGrid,
        cities: &std::collections::BTreeSet<uoc_domain::HexId>,
    ) -> Result<std::collections::BTreeSet<uoc_domain::HexId>, ScenarioImportError> {
        let mut ruined = std::collections::BTreeSet::new();
        for ([u, v], status) in self.map {
            if status.in_repair {
                return Err(ScenarioImportError::InvalidData {
                    reason: "city repair state not modeled",
                });
            }
            let id = grid.id(uoc_spatial::legacy_grid::LegacyUv { u, v })?;
            if !cities.contains(&id) {
                return Err(ScenarioImportError::InvalidData {
                    reason: "city override has no matching playable city",
                });
            }
            if !ruined.insert(id) {
                return Err(ScenarioImportError::InvalidData {
                    reason: "duplicate ruined city",
                });
            }
        }
        Ok(ruined)
    }
}

fn read_overrides<T: serde::de::DeserializeOwned + Default>(
    path: PathBuf,
) -> Result<T, ScenarioImportError> {
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(source) => Err(ScenarioImportError::Io { path, source }),
        Ok(_) => Ok(serde_yaml_ng::from_str(
            &std::fs::read_to_string(&path)
                .map_err(|source| ScenarioImportError::Io { path, source })?,
        )?),
    }
}

/// One explicitly declared phase's supply settings.
#[derive(Debug, serde::Deserialize)]
pub struct InitialPhaseSupply {
    #[serde(default = "full_supply_value")]
    pub supply_value: u8,
    #[serde(default)]
    pub trucks: Vec<u32>,
}

#[derive(serde::Deserialize)]
struct PhaseSupplyDocument {
    supply: [InitialPhaseSupply; 2],
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct HubRecord {
    id: NonZeroU32,
    uv: [usize; 2],
    faction: String,
    trucks: i32,
    #[serde(default = "full_supply_value")]
    value: u8,
}

fn full_supply_value() -> u8 {
    100
}

impl ScenarioRasters {
    pub fn map_name(&self) -> &str {
        &self.map_name
    }

    /// Read declared sources only. A missing source document is an error,
    /// not proof of an empty source set. Active-source filtering is separate.
    pub fn load_supply_sources(
        &self,
    ) -> Result<
        Vec<(
            uoc_domain::SupplySourceId,
            crate::supply_sources::InitialSupplySource,
        )>,
        ScenarioImportError,
    > {
        let path = self.scenario_root.join("supply_sources.yml");
        let yaml = std::fs::read_to_string(&path)
            .map_err(|source| ScenarioImportError::Io { path, source })?;
        crate::supply_sources::decode(&yaml, self.terrain.grid(), &self.phase_factions)
    }

    /// Read the selected scenario's base-phase values and truck queues.
    /// The caller resolves campaign and variant overrides before bootstrap.
    pub fn load_phase_supply(
        &self,
    ) -> Result<BTreeMap<FactionId, InitialPhaseSupply>, ScenarioImportError> {
        let path = self.scenario_root.join("main.yml");
        let yaml = std::fs::read_to_string(&path)
            .map_err(|source| ScenarioImportError::Io { path, source })?;
        let document: PhaseSupplyDocument = serde_yaml_ng::from_str(&yaml)?;
        self.turn_sequence
            .into_iter()
            .zip(document.supply)
            .map(|(faction, data)| {
                if data.supply_value > 100 {
                    return Err(
                        crate::ScenarioValidationError::InvalidPhaseSupplyValue(faction).into(),
                    );
                }
                Ok((faction, data))
            })
            .collect()
    }

    /// Read hub declarations. The scenario bootstrap validates their uniqueness and bounds.
    pub fn load_supply_hubs(&self) -> Result<Vec<InitialSupplyHub>, ScenarioImportError> {
        let path = self.scenario_root.join("supply_hubs.yml");
        let yaml = std::fs::read_to_string(&path)
            .map_err(|source| ScenarioImportError::Io { path, source })?;
        let records: Vec<HubRecord> = serde_yaml_ng::from_str(&yaml)?;
        let grid = self.terrain.grid();
        records
            .into_iter()
            .map(|record| {
                let [u, v] = record.uv;
                let faction = self.phase_factions.get(&record.faction).copied().ok_or(
                    ScenarioImportError::InvalidData {
                        reason: "unknown supply hub faction",
                    },
                )?;
                Ok(InitialSupplyHub {
                    id: SupplyHubId(record.id.get()),
                    faction,
                    at: grid.id(LegacyUv { u, v })?,
                    trucks: record.trucks,
                    value: i32::from(record.value),
                })
            })
            .collect()
    }

    /// VectorMap.is_uv_sea reads the final terrain value, even on ambiguous
    /// coastline samples. Missing metadata and uncatalogued codes stay unknown.
    pub fn land_sea_at(
        &self,
        table: &crate::terrain_supply::TerrainSupplyTable,
        id: uoc_domain::HexId,
    ) -> Result<Option<uoc_spatial::LandSea>, ScenarioImportError> {
        Ok(table.land_sea(self.terrain.resolved_code_at(id)?))
    }

    /// Import static cities and bridges, including destroyed permanent bridges.
    /// Source: decompiled_map_objects.py:43-68. Never treat an unread or
    /// unsupported override as a known empty destruction/pontoon list.
    pub fn load_initial_objects(
        &self,
        table: &crate::terrain_supply::TerrainSupplyTable,
    ) -> Result<crate::InitialMapObjects, ScenarioImportError> {
        let features = crate::feature_locations::FeatureLocations::load_selected(
            &self.map_root,
            self.metadata,
            self.max_cells,
            Some(&self.control.playable_hexes),
        )?;
        let playable = &self.control.playable_hexes;
        let positionable = |id| -> Result<bool, ScenarioImportError> {
            if !playable.contains(&id) {
                return Ok(false);
            }
            let classification =
                self.land_sea_at(table, id)?
                    .ok_or(ScenarioImportError::InvalidData {
                        reason: "unclassified terrain at playable bridge endpoint",
                    })?;
            Ok(classification == uoc_spatial::LandSea::Land)
        };
        let mut objects = crate::InitialMapObjects {
            ruined_cities: read_overrides::<CityOverrides>(self.scenario_root.join("cities.yml"))?
                .ruined_cells(self.terrain.grid(), &features.cities)?,
            cities: features.cities,
            ..Default::default()
        };
        for edge in features.bridges {
            if positionable(edge.low)? || positionable(edge.high)? {
                objects.permanent_bridges.insert(edge);
            }
        }
        let data: BridgeOverrides = read_overrides(self.scenario_root.join("bridges.yml"))?;
        let edge_at = |[u, v, t]: [usize; 3]| {
            self.terrain
                .grid()
                .edge_from_uvt(uoc_spatial::legacy_grid::LegacyUvt { u, v, t })
        };
        for (side, status) in data.map {
            if status.in_repair {
                return Err(ScenarioImportError::InvalidData {
                    reason: "bridge repair state not modeled",
                });
            }
            let edge = edge_at(side)?;
            if !objects.permanent_bridges.contains(&edge) {
                return Err(ScenarioImportError::InvalidData {
                    reason: "bridge override has no matching permanent bridge",
                });
            }
            if !objects.destroyed_bridges.insert(edge) {
                return Err(ScenarioImportError::InvalidData {
                    reason: "duplicate destroyed bridge",
                });
            }
        }
        for (side, status) in data.gamelike {
            let edge = edge_at(side)?;
            if objects.permanent_bridges.contains(&edge) {
                return Err(ScenarioImportError::InvalidData {
                    reason: "pontoon overlaps permanent bridge",
                });
            }
            if objects
                .pontoon_bridges
                .insert(edge, status.in_build)
                .is_some()
            {
                return Err(ScenarioImportError::InvalidData {
                    reason: "duplicate pontoon bridge",
                });
            }
        }
        Ok(objects)
    }

    /// `scenario` is one directory relative to both trusted asset roots. Resolve
    /// the base map from its main.yml, never by dimensions or a caller hint.
    /// Variant overlays and mod map precedence are not implemented.
    pub fn load(
        source_root: &Path,
        parquet_root: &Path,
        scenario: &Path,
        factions: &BTreeMap<&str, FactionId>,
        max_cells: usize,
    ) -> Result<Self, ScenarioImportError> {
        if scenario.as_os_str().is_empty()
            || !scenario
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            return Err(ScenarioImportError::InvalidData {
                reason: "expected a relative scenario directory",
            });
        }
        let path = source_root.join(scenario).join("main.yml");
        let header = std::fs::read_to_string(&path)
            .map_err(|source| ScenarioImportError::Io { path, source })?;
        let header: ScenarioHeader = serde_yaml_ng::from_str(&header)?;
        let turn_sequence = header.turn_sequence(factions)?;
        let map = Path::new("_packages/base/data/maps").join(map_name(&header.map_name)?);
        let map_root = source_root.join(&map);
        let metadata = MapMetadata::load(&map_root.join("map.yml"))?;
        let grid = metadata.grid(max_cells)?;
        let map_dir = parquet_root.join(map).join("game_data");
        let open = |name| {
            let path = map_dir.join(name);
            std::fs::File::open(&path).map_err(|source| ScenarioImportError::Io { path, source })
        };
        let terrain = LegacyTerrainGrid::read_parquet(open("terrain.npz.parquet")?, max_cells)?;
        if grid != terrain.grid() {
            return Err(ScenarioImportError::InvalidData {
                reason: "terrain dimensions do not match map metadata",
            });
        }
        let vectors = LegacyVectorGrid::read_parquet(
            grid,
            open("rivers.npz.parquet")?,
            open("roads.npz.parquet")?,
            open("rail.npz.parquet")?,
        )?;
        let beaches_path = map_dir.join("coastlines.npz.parquet");
        let vectors = match std::fs::File::open(&beaches_path) {
            Ok(file) => vectors.with_beaches_parquet(file)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => vectors,
            Err(source) => {
                return Err(ScenarioImportError::Io {
                    path: beaches_path,
                    source,
                });
            }
        };
        let control =
            InitialControl::load_parquet(grid, &turn_sequence, &parquet_root.join(scenario))?;
        Ok(Self {
            turn_sequence,
            base_num_turns: header.base_num_turns,
            map_name: header.map_name,
            map_root,
            metadata,
            max_cells,
            scenario_root: source_root.join(scenario),
            phase_factions: header.turn_seq.into_iter().zip(turn_sequence).collect(),
            terrain,
            vectors,
            control,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires installed Ardennes campaign and converted Parquet maps"]
    fn installed_ardennes_preserves_boundary_edges() {
        use uoc_spatial::legacy_grid::LegacyUv;
        let source = PathBuf::from(std::env::var_os("UOC_SOURCE_ROOT").unwrap());
        let parquet = PathBuf::from(std::env::var_os("UOC_PARQUET_ROOT").unwrap());
        let table = crate::terrain_supply::TerrainSupplyTable::load(
            &source.join("_packages/base/config/terrain"),
        )
        .unwrap();
        for name in ["unternnordwind", "losheim_gap", "bastogne"] {
            let path =
                Path::new("_packages/dlc10/data/campaigns/ardennes.usc/scenarios").join(name);
            let layers = ScenarioRasters::load(
                &source,
                &parquet,
                &path,
                &BTreeMap::from([("allies", FactionId(1)), ("axis", FactionId(2))]),
                1_000_000,
            )
            .unwrap();
            let objects = layers.load_initial_objects(&table).unwrap();
            let map = layers.battle_map(&table, &objects).unwrap();
            let grid = layers.terrain.grid();
            let (width, height) = grid.shape();
            assert_eq!(
                map.edges().len(),
                width * (height - 1) + (width - 1) * (2 * height - 1)
            );
            for v in 1..height {
                let a = grid.id(LegacyUv { u: 0, v: v - 1 }).unwrap();
                let b = grid.id(LegacyUv { u: 0, v }).unwrap();
                assert!(!layers.control.playable_hexes.contains(&a));
                assert!(!layers.control.playable_hexes.contains(&b));
                let edge = uoc_domain::HexEdge::new(a, b).unwrap();
                assert_eq!(
                    map.edges()[&edge].vectors,
                    Some(layers.vectors.edge(b, a).unwrap())
                );
                assert_eq!(
                    map.edges()[&edge].beach,
                    layers.vectors.beach_between(b, a).unwrap()
                );
            }
        }
    }

    #[test]
    #[ignore = "requires tutorial_93, Louisiana NPZ archives and converted Parquet assets"]
    fn installed_bridge_override_marks_matching_map_bridge_destroyed() {
        let source =
            PathBuf::from(std::env::var_os("UOC_SOURCE_ROOT").expect("set UOC_SOURCE_ROOT"));
        let parquet =
            PathBuf::from(std::env::var_os("UOC_PARQUET_ROOT").expect("set UOC_PARQUET_ROOT"));
        let load = || {
            ScenarioRasters::load(
                &source,
                &parquet,
                Path::new("_packages/base/data/campaigns/tutorial.usc/scenarios/tutorial_93"),
                &BTreeMap::from([("allies", FactionId(1)), ("axis", FactionId(2))]),
                1_000_000,
            )
            .unwrap()
        };
        let layers = load();
        let table = crate::terrain_supply::TerrainSupplyTable::load(
            &source.join("_packages/base/config/terrain"),
        )
        .unwrap();
        let objects = layers.load_initial_objects(&table).unwrap();
        assert!(!objects.permanent_bridges.is_empty());
        assert_eq!(objects.destroyed_bridges.len(), 1);
        let map = layers.battle_map(&table, &objects).unwrap();
        let repeated = load();
        let repeated_objects = repeated.load_initial_objects(&table).unwrap();
        assert_eq!(objects, repeated_objects);
        assert_eq!(map, repeated.battle_map(&table, &repeated_objects).unwrap());

        // Compare the imported Parquet layers with the original map archives.
        let open =
            |name: &str| std::fs::File::open(layers.map_root.join("game_data").join(name)).unwrap();
        let terrain = LegacyTerrainGrid::read_npz(open("terrain.npz"), 1_000_000).unwrap();
        let grid = terrain.grid();
        // tutorial_93/bridges.yml declares this one damaged permanent side.
        let side = uoc_spatial::legacy_grid::LegacyUvt { u: 54, v: 47, t: 0 };
        let damaged = grid.edge_from_uvt(side).unwrap();
        assert_eq!(grid.edge_uvt(damaged.low, damaged.high).unwrap(), side);
        assert!(objects.destroyed_bridges.contains(&damaged));
        assert_eq!(grid, layers.terrain.grid());
        let vectors = LegacyVectorGrid::read_npz(
            grid,
            open("rivers.npz"),
            open("roads.npz"),
            open("rail.npz"),
        )
        .unwrap();
        let topology = map.to_topology().unwrap();
        assert_eq!(topology, grid.topology().unwrap());
        assert_eq!(topology.arc_count(), 2 * map.edges().len());
        for (&id, cell) in map.cells() {
            let uv = grid.uv(id).unwrap();
            assert_eq!(grid.id(uv).unwrap(), id);
            assert_eq!(map.id_at(cell.coord), Some(id));
            assert_eq!(map.coord_of(id), Some(cell.coord));
            assert_eq!(usize::try_from(cell.coord.u).unwrap(), uv.u);
            assert_eq!(usize::try_from(cell.coord.v).unwrap(), uv.v);
            let code = terrain.resolved_code_at(id).unwrap();
            assert_eq!(cell.terrain_tag, format!("legacy:{code}"));
            assert_eq!(cell.land_sea, table.land_sea(code));
        }
        for edge in &objects.permanent_bridges {
            assert_eq!(map.edges()[edge].bridge_kind.as_deref(), Some("permanent"));
        }
        for (edge, features) in map.edges() {
            assert_eq!(
                features.vectors,
                Some(vectors.edge(edge.low, edge.high).unwrap())
            );
            assert_eq!(
                features.vectors,
                Some(layers.vectors.edge(edge.high, edge.low).unwrap())
            );
            assert_eq!(
                features.beach,
                layers.vectors.beach_between(edge.high, edge.low).unwrap()
            );
            assert_eq!(
                features.bridge_kind.is_some(),
                objects.permanent_bridges.contains(edge)
            );
        }
        assert!(
            objects
                .destroyed_bridges
                .is_subset(&objects.permanent_bridges)
        );
    }

    #[test]
    #[ignore = "requires converted st_vith and Ardennes assets"]
    fn installed_st_vith_imports_pontoon_and_destroyed_bridges() {
        check_pontoon_fixture(
            "_packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith",
            [47, 55, 2],
        );
    }

    #[test]
    #[ignore = "requires converted nordwind and europe_10 assets"]
    fn installed_nordwind_imports_playable_objects() {
        check_pontoon_fixture(
            "_packages/base/data/scenarios/nordwind.usc/scenarios/nordwind",
            [171, 191, 1],
        );
    }

    #[test]
    #[ignore = "requires st_vith source records and converted control rasters"]
    fn installed_st_vith_declared_sources() {
        use crate::supply_sources::SourceKind;
        use uoc_domain::SupplySourceId;
        use uoc_spatial::legacy_grid::LegacyUv;
        let source = PathBuf::from(std::env::var_os("UOC_SOURCE_ROOT").unwrap());
        let parquet = PathBuf::from(std::env::var_os("UOC_PARQUET_ROOT").unwrap());
        let layers = ScenarioRasters::load(
            &source,
            &parquet,
            Path::new("_packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith"),
            &BTreeMap::from([("allies", FactionId(1)), ("axis", FactionId(2))]),
            1_000_000,
        )
        .unwrap();
        let sources = layers.load_supply_sources().unwrap();
        assert_eq!(sources.len(), 11);
        assert_eq!(
            sources
                .iter()
                .filter(|(_, s)| s.faction == FactionId(2))
                .count(),
            4
        );
        for (id, u, v, faction, kind) in [
            (1, 46, 63, 1, SourceKind::Rail),
            (7, 53, 59, 2, SourceKind::Truck),
        ] {
            let (_, s) = sources
                .iter()
                .find(|(key, _)| *key == SupplySourceId(id))
                .unwrap();
            assert_eq!(
                (s.at, s.faction, s.kind, s.value),
                (
                    layers.terrain.grid().id(LegacyUv { u, v }).unwrap(),
                    FactionId(faction),
                    kind,
                    100
                )
            );
        }
    }

    fn check_pontoon_fixture(scenario: &str, expected_side: [usize; 3]) {
        let source = PathBuf::from(std::env::var_os("UOC_SOURCE_ROOT").unwrap());
        let parquet = PathBuf::from(std::env::var_os("UOC_PARQUET_ROOT").unwrap());
        let layers = ScenarioRasters::load(
            &source,
            &parquet,
            Path::new(scenario),
            &BTreeMap::from([("allies", FactionId(1)), ("axis", FactionId(2))]),
            1_000_000,
        )
        .unwrap();
        let table = crate::terrain_supply::TerrainSupplyTable::load(
            &source.join("_packages/base/config/terrain"),
        )
        .unwrap();
        let objects = layers.load_initial_objects(&table).unwrap();
        assert_eq!(objects.destroyed_bridges.len(), 2);
        assert_eq!(objects.pontoon_bridges.len(), 1);
        let (&edge, &in_build) = objects.pontoon_bridges.first_key_value().unwrap();
        let side = layers.terrain.grid().edge_uvt(edge.low, edge.high).unwrap();
        assert_eq!([side.u, side.v, side.t], expected_side);
        assert!(objects.cities.is_subset(&layers.control.playable_hexes));
        assert!(!in_build);
        assert!(!objects.permanent_bridges.contains(&edge));
        let map = layers.battle_map(&table, &objects).unwrap();
        assert_eq!(map.edges()[&edge].bridge_kind, None);
    }

    #[test]
    fn city_override_requires_a_matching_city_and_supported_status() {
        use uoc_spatial::legacy_grid::{LegacyGrid, LegacyUv};
        let grid = LegacyGrid::new(3, 2, 6).unwrap();
        let id = grid.id(LegacyUv { u: 2, v: 1 }).unwrap();
        let cities = std::collections::BTreeSet::from([id]);
        let apply = |yaml: &str| -> Result<_, ScenarioImportError> {
            serde_yaml_ng::from_str::<CityOverrides>(yaml)?.ruined_cells(grid, &cities)
        };
        assert!(apply("{}").unwrap().is_empty());
        for status in ["{}", "{in_repair: false}"] {
            assert_eq!(apply(&format!("map: [[[2,1], {status}]]")).unwrap(), cities);
        }
        for rejected in [
            "map: [[[0,0], {}]]",
            "map: [[[2,2], {}]]",
            "map: [[[2,1], {}], [[2,1], {}]]",
            "map: [[[2,1], {in_repair: true}]]",
            "map: [[[2,1], {other: false}]]",
            "gamelike: []",
        ] {
            assert!(apply(rejected).is_err(), "{rejected}");
        }
    }

    #[test]
    fn turn_limit_must_be_present_and_positive() {
        for field in [
            "",
            "base_num_turns: 0",
            "base_num_turns: -1",
            "base_num_turns: 4294967296",
        ] {
            let yaml = format!("map_name: test\nturn_seq: [allies, axis]\n{field}");
            assert!(
                serde_yaml_ng::from_str::<ScenarioHeader>(&yaml).is_err(),
                "{field}"
            );
        }
    }
    #[test]
    fn selects_only_an_explicit_single_map_name() {
        assert_eq!(map_name("europe_10").unwrap(), "europe_10");
        for invalid in ["", "../other", "/abs", "a\\b"] {
            assert!(map_name(invalid).is_err(), "{invalid}");
        }
    }
    #[test]
    fn phase_indices_follow_yaml_order_and_reject_unknown_or_aliased_factions() {
        let header: ScenarioHeader =
            serde_yaml_ng::from_str("map_name: test\nturn_seq: [axis, allies]\nbase_num_turns: 5")
                .unwrap();
        let mut ids = BTreeMap::from([("allies", FactionId(11))]);
        assert!(header.turn_sequence(&ids).is_err());
        ids.insert("axis", FactionId(11));
        assert!(header.turn_sequence(&ids).is_err());
        ids.insert("axis", FactionId(22));
        assert_eq!(
            header.turn_sequence(&ids).unwrap(),
            [FactionId(22), FactionId(11)]
        );
        for invalid in [
            "map_name: test",
            "map_name: test\nturn_seq: [axis]",
            "map_name: test\nturn_seq: [a,b,c]",
        ] {
            assert!(
                serde_yaml_ng::from_str::<ScenarioHeader>(&format!("{invalid}\nbase_num_turns: 5"))
                    .is_err()
            );
        }
    }
}
