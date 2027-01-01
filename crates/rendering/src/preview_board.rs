//! Native Bevy geometry for the diagnostic battle board.
use crate::RenderSpatialLayout;
use bevy::{ecs::system::SystemParam, prelude::*};
use std::collections::BTreeMap;
use uoc_domain::HexId;
use uoc_presentation::{BridgeStage, VisibleFrame};

mod ground;
mod map_lines;
mod textures;
mod water;
use uoc_domain::BoardTerrain;
pub(crate) fn install_surfaces(
    app: &mut App,
    board: &crate::scene::StaticBoard,
) -> Result<(), crate::art::Error> {
    ground::install_ground(app, board)?;
    let lines = uoc_assets::lines::Lines::load(board.map.root())?;
    let level = board.map.water_level().filter(|_| {
        board
            .terrain_by_hex
            .values()
            .any(|t| *t == BoardTerrain::Sea)
    });
    let waves = if level.is_some() || lines.strips.values().any(|strip| strip.water) {
        water::Waves::load(app.world_mut(), board)?
    } else {
        None
    };
    if let (Some(waves), Some(level)) = (&waves, level) {
        water::install(app, waves, level);
    }
    map_lines::install(app, board, lines, waves.as_ref())
}

pub struct PreviewBoard;
impl Plugin for PreviewBoard {
    fn build(&self, app: &mut App) {
        app.init_resource::<BoardSurface>()
            .add_systems(Startup, create_board_assets)
            .add_systems(Update, synchronize_board.in_set(BridgeStage::Animate));
    }
}

#[derive(Resource, Default)]
pub struct BoardSurface(pub BTreeMap<HexId, BoardTerrain>);

#[derive(Resource)]
struct BoardAssets {
    palette: BTreeMap<BoardTerrain, Handle<StandardMaterial>>,
    unknown: Handle<StandardMaterial>,
    mesh: Handle<Mesh>,
}

fn create_board_assets(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(BoardAssets {
        mesh: meshes.add(crate::diagnostic::cell_mesh()),
        palette: textures::palette(&mut images, &mut materials),
        unknown: materials.add(Color::srgb(0.36, 0.36, 0.36)),
    });
}

#[derive(Default)]
struct BoardTiles {
    handles: BTreeMap<HexId, Handle<Mesh>>,
    mask_generation: Option<u64>,
    entities: BTreeMap<HexId, Entity>,
}

#[derive(SystemParam)]
struct BoardLayers<'w> {
    surface: Res<'w, BoardSurface>,
    ground: Option<Res<'w, ground::Ground>>,
    sea: Option<Res<'w, water::Sea>>,
    skin: Option<Res<'w, crate::art::BoardSkin>>,
    map_lines: Option<Res<'w, map_lines::MapLines>>,
    relief: Option<Res<'w, crate::relief::Relief>>,
}

fn synchronize_board(
    mut commands: Commands,
    frame: Res<VisibleFrame>,
    layout: Res<RenderSpatialLayout>,
    assets: Res<BoardAssets>,
    mut tiles: Local<BoardTiles>,
    layers: BoardLayers,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let layout_changed = layout.is_changed() || layers.surface.is_changed();
    if !layout_changed && tiles.mask_generation == Some(frame.mask_generation()) {
        return;
    }
    tiles.mask_generation = Some(frame.mask_generation());
    let scope = frame.scope();
    tiles.entities.retain(|hex, entity| {
        let keep = !layout_changed && scope.is_some_and(|view| view.visible_hexes().contains(hex));
        if !keep {
            commands.entity(*entity).despawn();
        }
        keep
    });
    let Some(scope) = scope else { return };
    for &hex in scope.visible_hexes() {
        let Some(at) = layout.position(hex) else {
            continue;
        };
        if tiles.entities.contains_key(&hex) {
            continue;
        }
        let patch = layers.ground.as_ref().and_then(|g| g.0.get(&hex));
        let mesh = if let Some(terrain) = &layers.relief {
            if let Some(handle) = tiles.handles.get(&hex) {
                handle.clone()
            } else {
                let Some(mut mesh) = terrain.mesh(hex) else {
                    continue;
                };
                if let Some(patch) = patch {
                    patch.map_uv(&mut mesh);
                }
                let handle = meshes.add(mesh);
                tiles.handles.insert(hex, handle.clone());
                handle
            }
        } else {
            assets.mesh.clone()
        };
        let kind = layers.surface.0.get(&hex);
        let mut tile = commands.spawn((
            Mesh3d(mesh),
            Transform::from_translation(at),
            Pickable::IGNORE,
        ));
        if let Some(water) = layers
            .sea
            .as_ref()
            .filter(|_| kind == Some(&BoardTerrain::Sea))
        {
            tile.insert(MeshMaterial3d(water.0.clone()));
        } else {
            match patch.map(|p| &p.material) {
                Some(ground::GroundMaterial::Weather(handle)) => {
                    tile.insert(MeshMaterial3d(handle.clone()));
                }
                Some(ground::GroundMaterial::Base(paint)) => paint.attach(&mut tile),
                None => {
                    let material = kind
                        .and_then(|kind| assets.palette.get(kind))
                        .unwrap_or(&assets.unknown);
                    tile.insert(MeshMaterial3d(material.clone()));
                }
            }
        }
        let entity = tile.id();
        if let (Some(map_lines), Some(terrain)) = (&layers.map_lines, &layers.relief) {
            map_lines.attach(hex, entity, terrain, &mut commands, &mut meshes);
        }
        if let Some(w) = &layers.skin {
            w.0.attach(&mut commands, entity, hex);
        }
        tiles.entities.insert(hex, entity);
    }
}
