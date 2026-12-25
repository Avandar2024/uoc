//! Composition boundary for the local preview and its renderer.
use bevy::prelude::*;
use std::path::Path;
#[cfg(test)]
use uoc_rendering::relief::Relief;
use uoc_rendering::scene::{self, MapAssets, SceneError, StaticBoard};
use uoc_runtime::{BattlePreview, RuntimePlugin};

fn split(battle: BattlePreview) -> Result<(RuntimePlugin, StaticBoard), SceneError> {
    let map = MapAssets::open(&battle.map_root, battle.ground_weather)?;
    Ok((
        battle.runtime,
        StaticBoard {
            map,
            coordinates: battle.coordinates,
            positions: battle.positions,
            terrain_by_hex: battle.terrain_by_hex,
        },
    ))
}

pub fn install(
    app: &mut App,
    mut battle: BattlePreview,
    directory: &Path,
) -> Result<RuntimePlugin, SceneError> {
    let viewer = battle.viewer;
    let environment = std::mem::take(&mut battle.environment);
    let tags = std::mem::take(&mut battle.own_model_tags);
    let (runtime, board) = split(battle)?;
    let names = scene::install(app, board, directory, &environment, viewer, &tags)?;
    app.insert_resource(uoc_interface::OwnUnitLabels { viewer, names });
    Ok(runtime)
}
#[cfg(test)]
mod board;
#[cfg(test)]
mod elevation;
#[cfg(test)]
mod figures;
#[cfg(test)]
mod scenery;
