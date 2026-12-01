//! Explicit geometry metadata from a selected legacy map.yml.
use crate::ScenarioImportError;
use serde::Deserialize;
use std::path::Path;
use uoc_spatial::{error::LegacyGridError, legacy_grid::LegacyGrid};

#[derive(Deserialize)]
struct RawMap {
    hexmap: RawHexMap,
}
#[derive(Deserialize)]
struct RawHexMap {
    size: [usize; 2],
    radius: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapMetadata {
    pub width: usize,
    pub height: usize,
    pub radius: f64,
}

impl MapMetadata {
    /// Parses dimensions only; ignores projection and rendering metadata.
    pub fn parse_yaml(input: &str) -> Result<Self, ScenarioImportError> {
        let raw: RawMap = serde_yaml_ng::from_str(input)?;
        Ok(Self {
            width: raw.hexmap.size[0],
            height: raw.hexmap.size[1],
            radius: raw.hexmap.radius,
        })
    }

    pub fn load(path: &Path) -> Result<Self, ScenarioImportError> {
        let input = std::fs::read_to_string(path).map_err(|source| ScenarioImportError::Io {
            path: path.to_owned(),
            source,
        })?;
        Self::parse_yaml(&input)
    }

    pub fn grid(self, max_cells: usize) -> Result<LegacyGrid, LegacyGridError> {
        LegacyGrid::new(self.width, self.height, max_cells)
    }

    pub fn geometry(
        self,
        max_cells: usize,
    ) -> Result<uoc_spatial::legacy_grid::LegacyMapGeometry, LegacyGridError> {
        uoc_spatial::legacy_grid::LegacyMapGeometry::new(self.grid(max_cells)?, self.radius)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_dimensions_and_enforces_explicit_grid_limit() {
        let meta = MapMetadata::parse_yaml("hexmap: {size: [4, 3], radius: 1.0}\n").unwrap();
        assert_eq!(meta.grid(12).unwrap().shape(), (4, 3));
        assert!(meta.grid(11).is_err());
        assert!(MapMetadata::parse_yaml("hexmap: {size: [4]}\n").is_err());
    }
    #[test]
    #[ignore = "requires UOC_MAP_YML pointing to local map metadata"]
    fn installed_map_metadata_smoke() {
        let path = std::env::var_os("UOC_MAP_YML").expect("set UOC_MAP_YML");
        let meta = MapMetadata::load(Path::new(&path)).expect("read map metadata");
        assert!(meta.grid(1_000_000).is_ok());
    }
}
