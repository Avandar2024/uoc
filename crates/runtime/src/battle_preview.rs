//! Trusted composition of the local session with approved static board geometry.
use crate::RuntimePlugin;
use bevy::prelude::Vec3;
use std::path::Path;
use thiserror::Error;
pub use uoc_domain::BoardTerrain;
use uoc_domain::HexId;
use uoc_simulation::{LocalBattle, LocalBattleError};

#[derive(Debug, Error)]
pub enum BattlePreviewError {
    #[error("missing local asset root {0}")]
    MissingRoot(&'static str),
    #[error(transparent)]
    Load(#[from] LocalBattleError),
}

pub struct BattlePreview {
    pub viewer: uoc_domain::FactionId,
    pub own_model_tags: std::collections::BTreeMap<uoc_domain::UnitId, String>,
    /// Static material selector for the initial preview.
    pub ground_weather: &'static str,
    pub environment: String,
    pub map_root: std::path::PathBuf,
    pub coordinates: Vec<(HexId, [i32; 2])>,
    pub runtime: RuntimePlugin,
    pub terrain_by_hex: std::collections::BTreeMap<HexId, BoardTerrain>,
    pub positions: Vec<(HexId, Vec3)>,
}

impl BattlePreview {
    pub fn load(directory: &Path) -> Result<Self, BattlePreviewError> {
        let root = |key| std::env::var_os(key).ok_or(BattlePreviewError::MissingRoot(key));
        let source = root("UOC_SOURCE_ROOT")?;
        let parquet = root("UOC_PARQUET_ROOT")?;
        let battle = LocalBattle::load(Path::new(&source), Path::new(&parquet), directory)?;
        let mut positions: Vec<_> = battle
            .coordinates
            .iter()
            .copied()
            .map(|(id, [u, v])| (id, display_center(u, v)))
            .collect();
        // Center diagnostic world space using only static playable coordinates.
        let center =
            positions.iter().map(|(_, at)| *at).sum::<Vec3>() / positions.len().max(1) as f32;
        for (_, at) in &mut positions {
            *at -= center;
        }
        let runtime = RuntimePlugin::with_session(battle.session, battle.first_faction);
        Ok(Self {
            ground_weather: match battle.initial_weather {
                uoc_simulation::WeatherKind::Snow => "snow",
                uoc_simulation::WeatherKind::Mud => "mud",
                uoc_simulation::WeatherKind::Dry => "dry",
            },
            environment: battle.environment,
            viewer: battle.first_faction,
            own_model_tags: battle.own_model_tags,
            map_root: Path::new(&source)
                .join("_packages/base/data/maps")
                .join(battle.map_name),
            coordinates: battle.coordinates,
            runtime,
            positions,
            terrain_by_hex: battle.terrain_by_hex,
        })
    }
}

// tools/map/decompiled_hexmap.py::calculate_hex_centers, normalized to
// unit row pitch. The constant half-radius origin cancels on centering.
fn display_center(u: i32, v: i32) -> Vec3 {
    Vec3::new(
        u as f32 * (3f32.sqrt() / 2.),
        0.,
        v as f32 + (u & 1) as f32 * 0.5,
    )
}

#[test]
fn both_column_parities_have_six_equidistant_neighbors() {
    for u in [2, 3] {
        let offset = if u % 2 == 0 { -1 } else { 1 };
        for (du, dv) in [(0, 1), (0, -1), (-1, 0), (1, 0), (-1, offset), (1, offset)] {
            assert!(
                (display_center(u, 3).distance(display_center(u + du, 3 + dv)) - 1.).abs() < 1e-5
            );
        }
    }
}
