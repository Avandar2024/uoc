//! Explicitly load legacy map feature tiles as static city and bridge positions.
//!
//! `tools/map/decompiled_map_features.py:24-29,53-75,99-105` loads tile YAML.
//! `state/gamelike/decompiled_map_objects.py:43-62` maps object positions to
//! a cell or nearest hexside. This is NOT a complete scenario object baseline:
//! playable-area filtering and scenario map-object overrides are separate.
use crate::{ScenarioImportError, map_metadata::MapMetadata};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
use uoc_domain::{HexEdge, HexId};
use uoc_spatial::legacy_grid::LegacyMapGeometry;

#[derive(Debug, Deserialize)]
struct Feature {
    name: String,
    position: [f64; 2],
    map_id: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeatureLocations {
    pub cities: BTreeSet<HexId>,
    pub bridges: BTreeSet<HexEdge>,
}

impl FeatureLocations {
    /// Loads every `.yml` tile in both selected feature directories. Unsupported
    /// formats and malformed locations fail rather than produce a partial result.
    pub fn load(
        map_root: &Path,
        metadata: MapMetadata,
        max_cells: usize,
    ) -> Result<Self, ScenarioImportError> {
        Self::load_selected(map_root, metadata, max_cells, None)
    }

    /// For initial objects only: city IDs outside the selected playable cells
    /// cannot identify an initial city. Keep the full-map audit strict.
    pub(crate) fn load_selected(
        map_root: &Path,
        metadata: MapMetadata,
        max_cells: usize,
        playable: Option<&BTreeSet<HexId>>,
    ) -> Result<Self, ScenarioImportError> {
        let geometry = metadata.geometry(max_cells)?;
        let mut result = Self::default();
        for (kind, directory) in [
            (false, map_root.join("features/cities")),
            (true, map_root.join("features/bridges")),
        ] {
            let mut files: Vec<PathBuf> = std::fs::read_dir(&directory)
                .map_err(|source| ScenarioImportError::Io {
                    path: directory.clone(),
                    source,
                })?
                .map(|entry| {
                    entry
                        .map(|entry| entry.path())
                        .map_err(|source| ScenarioImportError::Io {
                            path: directory.clone(),
                            source,
                        })
                })
                .collect::<Result<_, _>>()?;
            files.sort();
            let mut seen_ids = BTreeSet::new();
            for path in files {
                if path.extension().and_then(|s| s.to_str()) != Some("yml") || !path.is_file() {
                    return Err(ScenarioImportError::InvalidData {
                        reason: "unsupported feature tile",
                    });
                }
                let text =
                    std::fs::read_to_string(&path).map_err(|source| ScenarioImportError::Io {
                        path: path.clone(),
                        source,
                    })?;
                result.add_tile(&text, geometry, kind, &mut seen_ids, playable)?;
            }
        }
        Ok(result)
    }

    fn add_tile(
        &mut self,
        text: &str,
        geometry: LegacyMapGeometry,
        bridges: bool,
        seen_ids: &mut BTreeSet<u64>,
        playable: Option<&BTreeSet<HexId>>,
    ) -> Result<(), ScenarioImportError> {
        let entries: Option<Vec<Feature>> = serde_yaml_ng::from_str(text)?;
        for feature in entries.into_iter().flatten() {
            if feature.name.is_empty() {
                return Err(ScenarioImportError::InvalidData {
                    reason: "empty feature name",
                });
            }
            if bridges {
                self.bridges.insert(geometry.edge(feature.position)?);
            } else {
                let cell = geometry.cell(feature.position)?;
                if playable.is_some_and(|cells| !cells.contains(&cell)) {
                    continue;
                }
                self.cities.insert(cell);
            }
            if let Some(id) = feature.map_id
                && !seen_ids.insert(id)
            {
                return Err(ScenarioImportError::InvalidData {
                    reason: "duplicate feature id",
                });
            }
        }
        Ok(())
    }

    /// Counts are useful without exposing a new authority over battle state.
    pub fn counts(&self) -> BTreeMap<&'static str, usize> {
        BTreeMap::from([
            ("cities", self.cities.len()),
            ("bridges", self.bridges.len()),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uoc_spatial::legacy_grid::LegacyGrid;
    #[test]
    fn yaml_feature_positions_are_mapped_and_invalid_input_rejected() {
        let geometry = LegacyMapGeometry::new(LegacyGrid::new(5, 5, 25).unwrap(), 1.0).unwrap();
        let mut result = FeatureLocations::default();
        let mut seen = BTreeSet::new();
        result
            .add_tile(
                "- {name: city, map_id: 1, position: [3.5, 3.4641016151377544]}",
                geometry,
                false,
                &mut seen,
                None,
            )
            .unwrap();
        assert_eq!(result.cities.len(), 1);
        let playable = result.cities.clone();
        // A duplicate outside the playable area is filtered before the ID check.
        result
            .add_tile(
                "- {name: city, map_id: 1, position: [0.5, 0.0]}",
                geometry,
                false,
                &mut seen,
                Some(&playable),
            )
            .unwrap();
        assert_eq!(result.cities, playable);
        assert!(matches!(
            result.add_tile(
                "- {name: city, map_id: 1, position: [3.5, 3.4]}",
                geometry,
                false,
                &mut seen,
                Some(&playable),
            ),
            Err(ScenarioImportError::InvalidData {
                reason: "duplicate feature id"
            })
        ));
        assert!(
            result
                .add_tile(
                    "- {name: city, position: [-1.0, 3.4]}",
                    geometry,
                    false,
                    &mut seen,
                    None
                )
                .is_err()
        );
    }
    #[test]
    #[ignore = "requires UOC_FEATURE_MAP_DIR pointing to installed louisiana map"]
    fn installed_map_feature_tiles_load() {
        let dir = PathBuf::from(
            std::env::var_os("UOC_FEATURE_MAP_DIR").expect("set UOC_FEATURE_MAP_DIR"),
        );
        let meta = MapMetadata::load(&dir.join("map.yml")).unwrap();
        let features = FeatureLocations::load(&dir, meta, 1_000_000).unwrap();
        assert!(!features.cities.is_empty());
        assert!(!features.bridges.is_empty());
    }
}
