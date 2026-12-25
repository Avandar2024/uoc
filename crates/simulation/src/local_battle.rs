//! Local installed-data bootstrap for the diagnostic board.
use crate::{SimulationError, SimulationSession, WeatherKind};
use std::{collections::BTreeMap, path::Path};
use thiserror::Error;
use uoc_domain::{FactionId, HexId, ScenarioId, UnitId};
use uoc_scenario::{
    ScenarioImportError, scenario_rasters::ScenarioRasters, supply_config::SupplyConfig,
    terrain_supply::TerrainSupplyTable,
};

#[derive(Debug, Error)]
pub enum LocalBattleError {
    #[error("unsupported scenario weather")]
    Weather,
    #[error(transparent)]
    Import(#[from] ScenarioImportError),
    #[error(transparent)]
    Simulation(#[from] SimulationError),
}

pub use uoc_domain::BoardTerrain;

pub struct LocalBattle {
    /// Display metadata scoped to the fixed local seat. Never export the opposing roster.
    pub own_model_tags: BTreeMap<UnitId, String>,
    pub environment: String,
    pub initial_weather: WeatherKind,
    pub map_name: String,
    pub session: SimulationSession,
    pub first_faction: FactionId,
    pub terrain_by_hex: BTreeMap<HexId, BoardTerrain>,
    pub coordinates: Vec<(HexId, [i32; 2])>,
}

impl WeatherKind {
    /// Local battles use one fixed surface condition for each weather hint.
    pub fn from_local_hint(hint: Option<&str>) -> Result<Self, LocalBattleError> {
        match hint {
            Some("snow" | "pure_snow") => Ok(Self::Snow),
            Some("mud" | "very_muddy") => Ok(Self::Mud),
            Some("dry" | "very_dry") | None => Ok(Self::Dry),
            _ => Err(LocalBattleError::Weather),
        }
    }
}

impl LocalBattle {
    pub fn load(source: &Path, parquet: &Path, directory: &Path) -> Result<Self, LocalBattleError> {
        let base = source.join("_packages/base");
        let factions = BTreeMap::from([
            ("allies", FactionId(1)),
            ("axis", FactionId(2)),
            ("soviet", FactionId(3)),
        ]);
        let layers = ScenarioRasters::load(source, parquet, directory, &factions, 1_000_000)?;
        let terrain = TerrainSupplyTable::load(&base.join("config/terrain"))?;
        let supply = SupplyConfig::load(&base.join("config/game.yml"))?;
        let document =
            layers.load_battle(ScenarioId(1), &terrain, &base.join("data/entity_types"))?;
        let weather =
            WeatherKind::from_local_hint(document.scenario.balance.weather_hint.as_deref())?;
        use BoardTerrain::*;
        let types: BTreeMap<_, _> = [
            ("FOR", Forest),
            ("HIL", Hills),
            ("MTN", Mountain),
            ("ALP", Mountain),
            ("CTY", City),
            ("SWP", Marsh),
            ("SAL", Marsh),
            ("DES", Desert),
            ("DUN", Desert),
            ("TUN", Tundra),
            ("BOC", Bocage),
            ("CLR", Open),
        ]
        .into_iter()
        .filter_map(|(name, kind)| terrain.code(name).map(|code| (code, kind)))
        .collect();
        let mut terrain_by_hex = BTreeMap::new();
        let coordinates =
            document
                .scenario
                .playable_hexes
                .iter()
                .map(|id| {
                    let cell = document.scenario.map.cells().get(id).ok_or(
                        SimulationError::InvalidPatch("missing playable map coordinate"),
                    )?;
                    let code = layers
                        .terrain
                        .resolved_code_at(*id)
                        .map_err(ScenarioImportError::from)?;
                    let kind = match cell.land_sea.as_ref() {
                        Some(uoc_spatial::LandSea::Sea) => Some(Sea),
                        Some(uoc_spatial::LandSea::Land) => types.get(&code).copied(),
                        None => None,
                    };
                    if let Some(kind) = kind {
                        terrain_by_hex.insert(*id, kind);
                    }
                    Ok((*id, [cell.coord.u, cell.coord.v]))
                })
                .collect::<Result<_, LocalBattleError>>()?;
        let first_faction = layers.turn_sequence[0];
        let own_model_tags = document
            .scenario
            .initial_units
            .iter()
            .filter(|unit| unit.faction == first_faction)
            .map(|unit| (unit.legacy_id, unit.type_name.clone()))
            .collect();
        let environment = document
            .scenario
            .balance
            .environment
            .clone()
            .unwrap_or_else(|| "default".into());
        let session = SimulationSession::from_battle_document(
            document,
            &layers,
            &terrain,
            &supply,
            0,
            weather,
            4,
            [],
        )?;
        Ok(Self {
            environment,
            initial_weather: weather,
            map_name: layers.map_name().to_owned(),
            session,
            first_faction,
            own_model_tags,
            coordinates,
            terrain_by_hex,
        })
    }
}
