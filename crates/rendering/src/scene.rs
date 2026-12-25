//! Assembly of static display data. Runtime ownership stays outside the renderer.
use crate::{
    RenderSpatialLayout, RenderingError,
    art::{self, BoardSkin, Installed},
    figures,
    preview_board::{self, BoardSurface, PreviewBoard},
    relief::Relief,
    scenery::Scenery,
};
use bevy::prelude::*;
use std::{collections::BTreeMap, path::Path};
pub use uoc_assets::map::MapAssets;
use uoc_domain::{BoardTerrain, FactionId, HexId, UnitId};

pub struct StaticBoard {
    pub map: MapAssets,
    pub coordinates: Vec<(HexId, [i32; 2])>,
    pub positions: Vec<(HexId, Vec3)>,
    pub terrain_by_hex: BTreeMap<HexId, BoardTerrain>,
}

impl StaticBoard {
    pub(crate) fn pitch(&self) -> f32 {
        self.map.pitch()
    }
    pub(crate) fn center(&self, [u, v]: [i32; 2]) -> Vec2 {
        Vec2::new(
            (0.5 + 1.5 * u as f32) * self.map.radius as f32,
            (v as f32 + 0.5 * (u & 1) as f32) * self.pitch(),
        )
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SceneError {
    #[error(transparent)]
    Asset(#[from] uoc_assets::Error),
    #[error(transparent)]
    Art(#[from] art::Error),
    #[error(transparent)]
    Layout(#[from] RenderingError),
}

/// Only the fixed viewer's approved initial model tags may be supplied.
/// Return friendly labels for the application to pass to its interface.
pub fn install(
    app: &mut App,
    mut board: StaticBoard,
    scenario: &Path,
    environment: &str,
    viewer: FactionId,
    tags: &BTreeMap<UnitId, String>,
) -> Result<BTreeMap<UnitId, String>, SceneError> {
    let relief = Relief::load(&mut board)?;
    let source = Installed::open(&board.map, scenario)?;
    crate::colorgrade::install(app, &board.map, environment)?;
    preview_board::install_surfaces(app, &board)?;
    let names = figures::install(app, viewer, tags, &[&source])?;
    if let Some(skin) = Scenery::load(app.world_mut(), &board)? {
        app.insert_resource(BoardSkin(Box::new(skin)));
    }
    let layout = RenderSpatialLayout::from_positions(board.positions)?;
    app.insert_resource(layout)
        .insert_resource(relief)
        .insert_resource(BoardSurface(board.terrain_by_hex))
        .add_plugins(PreviewBoard);
    Ok(names)
}
