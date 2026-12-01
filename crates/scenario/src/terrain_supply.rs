//! Read explicitly selected terrain definitions and their supply movement costs.
//!
//! Source: `tools/map/decompiled_terrain_types.py:26-29,45-70`. The original
//! initializer has a decompilation failure marker, so this module implements
//! the corroborated data contract only, not map geometry or package merging.
use crate::ScenarioImportError;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use uoc_domain::HexId;
use uoc_spatial::{error::LegacyGridError, legacy_grid::LegacyTerrainGrid};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainSupplyCost {
    Blocked,
    Points(u32),
    ExhaustA,
}

/// Undefined raster cells and unmapped terrain codes remain distinguishable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainSupplyLookup {
    Undefined,
    UnknownCode(u8),
    Known(TerrainSupplyCost),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerrainSupplyTable {
    symbols: BTreeMap<String, u8>,
    costs: BTreeMap<u8, TerrainSupplyCost>,
    sea_codes: Option<BTreeSet<u8>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainRelief {
    Other,
    Mountain,
    Alpine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerrainSupplyProperties {
    pub sea: bool,
    pub relief: TerrainRelief,
    pub movement: TerrainSupplyCost,
}

#[derive(Deserialize)]
struct TerrainFile {
    types: BTreeMap<String, u8>,
    special: Special,
}
#[derive(Deserialize)]
struct Special {
    no_movement_table: BTreeSet<String>,
    sea_types: Option<BTreeSet<String>>,
}
#[derive(Deserialize)]
struct MovementFile {
    movement: Movement,
}
#[derive(Deserialize)]
struct Movement {
    supply: RawCost,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum RawCost {
    Integer(u32),
    Marker(String),
}

impl TerrainSupplyTable {
    /// Loads `terrain.yml` and each `t_<symbol>.yml` under the selected directory.
    /// This does not merge game packages or silently treat missing files as blocked.
    pub fn load(directory: &Path) -> Result<Self, ScenarioImportError> {
        let index_path = directory.join("terrain.yml");
        let index = read(&index_path)?;
        Self::parse_with(&index, |symbol| {
            read(&directory.join(format!("t_{symbol}.yml")))
        })
    }

    fn parse_with(
        index: &str,
        mut movement_for: impl FnMut(&str) -> Result<String, ScenarioImportError>,
    ) -> Result<Self, ScenarioImportError> {
        let data: TerrainFile = serde_yaml_ng::from_str(index)?;
        let mut seen = BTreeSet::new();
        for (symbol, &id) in &data.types {
            // Limit file name construction to the original documented symbol format.
            if symbol.is_empty()
                || symbol.len() > 6
                || !symbol
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            {
                return Err(ScenarioImportError::InvalidData {
                    reason: "invalid terrain symbol",
                });
            }
            if !seen.insert(id) {
                return Err(ScenarioImportError::InvalidData {
                    reason: "duplicate terrain code",
                });
            }
        }
        if data
            .special
            .no_movement_table
            .iter()
            .any(|symbol| !data.types.contains_key(symbol))
        {
            return Err(ScenarioImportError::InvalidData {
                reason: "unknown no-movement terrain",
            });
        }
        let sea_codes = data
            .special
            .sea_types
            .as_ref()
            .map(|names| {
                names
                    .iter()
                    .map(|name| {
                        data.types
                            .get(name)
                            .copied()
                            .ok_or(ScenarioImportError::InvalidData {
                                reason: "unknown sea terrain",
                            })
                    })
                    .collect::<Result<BTreeSet<_>, _>>()
            })
            .transpose()?;
        let mut costs = BTreeMap::new();
        for (symbol, &id) in &data.types {
            let cost = if data.special.no_movement_table.contains(symbol) {
                TerrainSupplyCost::Blocked
            } else {
                let movement: MovementFile = serde_yaml_ng::from_str(&movement_for(symbol)?)?;
                match movement.movement.supply {
                    RawCost::Integer(value @ 1..=3) => TerrainSupplyCost::Points(value),
                    RawCost::Marker(value) if value == "A" => TerrainSupplyCost::ExhaustA,
                    RawCost::Marker(value) if value == "X" => TerrainSupplyCost::Blocked,
                    _ => {
                        return Err(ScenarioImportError::InvalidData {
                            reason: "invalid terrain supply cost",
                        });
                    }
                }
            };
            costs.insert(id, cost);
        }
        Ok(Self {
            symbols: data.types,
            costs,
            sea_codes,
        })
    }

    pub fn code(&self, symbol: &str) -> Option<u8> {
        self.symbols.get(symbol).copied()
    }

    /// None means an unknown terrain code, not an impassable known terrain.
    pub fn cost(&self, code: u8) -> Option<TerrainSupplyCost> {
        self.costs.get(&code).copied()
    }

    /// Only catalogued terrain and an explicit `special.sea_types` list are evidence.
    pub fn land_sea(&self, code: u8) -> Option<uoc_spatial::LandSea> {
        self.costs.get(&code)?;
        Some(if self.sea_codes.as_ref()?.contains(&code) {
            uoc_spatial::LandSea::Sea
        } else {
            uoc_spatial::LandSea::Land
        })
    }

    /// Requires an explicit sea classification and both relief symbols; absent
    /// metadata or unknown codes are not assumed to describe ordinary land.
    /// `vector_map_base.py:69-70,358-366` defines sea and mountain classifications.
    pub fn properties(&self, code: u8) -> Option<TerrainSupplyProperties> {
        let sea = self.land_sea(code)? == uoc_spatial::LandSea::Sea;
        let mountain = *self.symbols.get("MTN")?;
        let alpine = *self.symbols.get("ALP")?;
        let movement = *self.costs.get(&code)?;
        let relief = if code == mountain {
            TerrainRelief::Mountain
        } else if code == alpine {
            TerrainRelief::Alpine
        } else {
            TerrainRelief::Other
        };
        Some(TerrainSupplyProperties {
            sea,
            relief,
            movement,
        })
    }

    /// Resolve an explicitly constructed legacy grid ID through its raster and
    /// this table. Unknown input is never silently converted to blocked terrain.
    pub fn cost_at(
        &self,
        terrain: &LegacyTerrainGrid,
        id: HexId,
    ) -> Result<TerrainSupplyLookup, LegacyGridError> {
        Ok(match terrain.code_at(id)? {
            None => TerrainSupplyLookup::Undefined,
            Some(code) => match self.cost(code) {
                Some(cost) => TerrainSupplyLookup::Known(cost),
                None => TerrainSupplyLookup::UnknownCode(code),
            },
        })
    }
}

fn read(path: &Path) -> Result<String, ScenarioImportError> {
    std::fs::read_to_string(path).map_err(|source| ScenarioImportError::Io {
        path: PathBuf::from(path),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const INDEX: &str =
        "types: {SEA: 1, PLAIN: 2, HILL: 3, MOUN: 4}\nspecial: {no_movement_table: [SEA]}\n";

    fn parse(
        index: &str,
        files: &[(&str, &str)],
    ) -> Result<TerrainSupplyTable, ScenarioImportError> {
        TerrainSupplyTable::parse_with(index, |symbol| {
            files
                .iter()
                .find(|(name, _)| *name == symbol)
                .map(|(_, content)| (*content).to_owned())
                .ok_or(ScenarioImportError::InvalidData {
                    reason: "missing test terrain",
                })
        })
    }

    #[test]
    fn maps_numeric_special_blocked_and_unknown_values() {
        let table = parse(
            INDEX,
            &[
                ("PLAIN", "movement: {supply: 1}"),
                ("HILL", "movement: {supply: A}"),
                ("MOUN", "movement: {supply: X}"),
            ],
        )
        .unwrap();
        assert_eq!(table.code("PLAIN"), Some(2));
        assert_eq!(table.cost(1), Some(TerrainSupplyCost::Blocked));
        assert_eq!(table.cost(2), Some(TerrainSupplyCost::Points(1)));
        assert_eq!(table.cost(3), Some(TerrainSupplyCost::ExhaustA));
        assert_eq!(table.cost(4), Some(TerrainSupplyCost::Blocked));
        assert_eq!(table.cost(99), None);
        assert_eq!(table.properties(2), None);
        assert_eq!(table.land_sea(2), None);
    }

    #[test]
    fn classifies_explicit_sea_and_mountain_codes_without_defaulting_missing_data() {
        let index = "types: {SEA: 1, CLR: 2, MTN: 3, ALP: 4}\nspecial: {no_movement_table: [SEA, ALP], sea_types: [SEA]}\n";
        let table = parse(
            index,
            &[
                ("CLR", "movement: {supply: 1}"),
                ("MTN", "movement: {supply: A}"),
            ],
        )
        .unwrap();
        assert_eq!(
            table.properties(1),
            Some(TerrainSupplyProperties {
                sea: true,
                relief: TerrainRelief::Other,
                movement: TerrainSupplyCost::Blocked
            })
        );
        assert_eq!(
            table.properties(3),
            Some(TerrainSupplyProperties {
                sea: false,
                relief: TerrainRelief::Mountain,
                movement: TerrainSupplyCost::ExhaustA
            })
        );
        assert_eq!(table.properties(4).unwrap().relief, TerrainRelief::Alpine);
        assert_eq!(table.properties(99), None);
        assert_eq!(table.land_sea(99), None);
        assert_eq!(table.land_sea(1), Some(uoc_spatial::LandSea::Sea));
        assert_eq!(table.land_sea(4), Some(uoc_spatial::LandSea::Land));
        let invalid = index.replace("sea_types: [SEA]", "sea_types: [MISSING]");
        assert!(
            parse(
                &invalid,
                &[
                    ("CLR", "movement: {supply: 1}"),
                    ("MTN", "movement: {supply: A}")
                ]
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_missing_files_invalid_cost_duplicate_code_and_unsafe_symbol() {
        assert!(parse(INDEX, &[]).is_err());
        let single = "types: {PLAIN: 2}\nspecial: {no_movement_table: []}\n";
        for value in ["0", "4", "Q", "-1"] {
            assert!(
                parse(
                    single,
                    &[("PLAIN", &format!("movement: {{supply: {value}}}"))]
                )
                .is_err()
            );
        }
        assert!(parse("types: {A: 1, B: 1}\nspecial: {no_movement_table: []}", &[]).is_err());
        assert!(
            parse(
                "types: {'../BAD': 1}\nspecial: {no_movement_table: []}",
                &[]
            )
            .is_err()
        );
        assert!(parse("types: {A: 1}\nspecial: {no_movement_table: [B]}", &[]).is_err());
    }

    #[test]
    #[ignore = "requires UOC_TERRAIN_DIR pointing to local terrain configuration"]
    fn installed_terrain_config_smoke() {
        let path = std::env::var_os("UOC_TERRAIN_DIR").expect("set UOC_TERRAIN_DIR");
        let table =
            TerrainSupplyTable::load(Path::new(&path)).expect("parse installed terrain config");
        let code = table.code("CLR").expect("required terrain");
        assert!(table.cost(code).is_some());
    }

    #[test]
    #[ignore = "requires UOC_TERRAIN_DIR, UOC_TERRAIN_NPZ and UOC_MAP_YML"]
    fn installed_map_raster_and_terrain_table_agree() {
        let directory = std::env::var_os("UOC_TERRAIN_DIR").expect("set UOC_TERRAIN_DIR");
        let raster = std::env::var_os("UOC_TERRAIN_NPZ").expect("set UOC_TERRAIN_NPZ");
        let metadata = std::env::var_os("UOC_MAP_YML").expect("set UOC_MAP_YML");
        let table = TerrainSupplyTable::load(Path::new(&directory)).unwrap();
        let terrain =
            LegacyTerrainGrid::read_npz(std::fs::File::open(raster).unwrap(), 1_000_000).unwrap();
        let grid = crate::map_metadata::MapMetadata::load(Path::new(&metadata))
            .unwrap()
            .grid(1_000_000)
            .unwrap();
        assert_eq!(terrain.grid(), grid);
        let (width, height) = grid.shape();
        let mut known = 0;
        for u in 0..width {
            for v in 0..height {
                let id = grid
                    .id(uoc_spatial::legacy_grid::LegacyUv { u, v })
                    .unwrap();
                if matches!(
                    table.cost_at(&terrain, id).unwrap(),
                    TerrainSupplyLookup::Known(_)
                ) {
                    known += 1;
                }
            }
        }
        assert!(known > 0);
    }
}
