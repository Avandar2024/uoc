//! Native Bevy geometry for the diagnostic battle board.
use bevy::prelude::*;
use std::collections::BTreeMap;
use uoc_domain::HexId;
use uoc_presentation::{BridgeStage, VisibleFrame};
use uoc_rendering::RenderSpatialLayout;

mod ground;
pub use ground::install_ground;
mod textures;
use uoc_runtime::BoardTerrain;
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
        mesh: meshes.add(uoc_rendering::diagnostic::cell_mesh()),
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

fn synchronize_board(
    mut commands: Commands,
    frame: Res<VisibleFrame>,
    layout: Res<RenderSpatialLayout>,
    assets: Res<BoardAssets>,
    surface: Res<BoardSurface>,
    mut tiles: Local<BoardTiles>,
    ground: Option<Res<ground::Ground>>,
    skin: Option<Res<crate::art::BoardSkin>>,
    relief: Option<Res<crate::relief::Relief>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let layout_changed = layout.is_changed() || surface.is_changed();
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
        let patch = ground.as_ref().and_then(|g| g.0.get(&hex));
        let mesh = if let Some(terrain) = &relief {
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
        let entity = commands
            .spawn((
                Mesh3d(mesh),
                MeshMaterial3d(
                    patch
                        .map(|p| &p.material)
                        .or_else(|| surface.0.get(&hex).and_then(|kind| assets.palette.get(kind)))
                        .unwrap_or(&assets.unknown)
                        .clone(),
                ),
                Transform::from_translation(at),
                Pickable::IGNORE,
            ))
            .id();
        if let Some(w) = &skin {
            w.0.attach(&mut commands, entity, hex);
        }
        tiles.entities.insert(hex, entity);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uoc_domain::FactionId;
    use uoc_observation::{PlayerObservation, VisibleParts};
    use uoc_presentation::PresentationPlugin;

    #[test]
    fn board_shares_assets_and_removes_concealed_tiles() {
        let mut app = App::new();
        let (first, second, unknown) = (HexId(1), HexId(2), HexId(3));
        app.init_resource::<Assets<Image>>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .insert_resource(
                RenderSpatialLayout::from_positions([(first, Vec3::ZERO), (second, Vec3::X)])
                    .unwrap(),
            )
            .add_plugins((PresentationPlugin, PreviewBoard));
        let observation = |revision, visible_hexes| {
            PlayerObservation::from_filtered_parts(
                FactionId(1),
                revision,
                VisibleParts {
                    visible_hexes,
                    ..default()
                },
            )
        };
        app.world_mut()
            .resource_mut::<VisibleFrame>()
            .accept(observation(0, [first, second, unknown].into()))
            .unwrap();
        app.update();
        let mut tiles = app.world_mut().query::<(
            Entity,
            &Mesh3d,
            &MeshMaterial3d<StandardMaterial>,
            &Transform,
        )>();
        let mut shown = tiles.iter(app.world());
        let one = shown.next().unwrap();
        let two = shown.next().unwrap();
        assert_eq!(one.1.0, two.1.0);
        assert_eq!(one.2.0, two.2.0);
        assert!(shown.next().is_none());
        let retained = if one.3.translation.x == 0. {
            one.0
        } else {
            two.0
        };

        app.world_mut()
            .resource_mut::<VisibleFrame>()
            .accept(observation(1, [first].into()))
            .unwrap();
        app.update();
        assert_eq!(
            tiles
                .iter(app.world())
                .map(|tile| tile.0)
                .collect::<Vec<_>>(),
            [retained]
        );
        for kind in [BoardTerrain::Sea, BoardTerrain::Forest, BoardTerrain::City] {
            app.insert_resource(BoardSurface(BTreeMap::from([(first, kind)])));
            app.update();
            let assets = app.world().resource::<BoardAssets>();
            let tile = tiles.single(app.world()).unwrap();
            assert_eq!(tile.2.0, assets.palette[&kind]);
        }
        app.world_mut().resource_mut::<VisibleFrame>().clear();
        app.update();
        assert_eq!(tiles.iter(app.world()).count(), 0);
    }
}
