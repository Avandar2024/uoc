use bevy::prelude::*;
use std::collections::BTreeMap;
use uoc_domain::FactionId;
use uoc_domain::{BoardTerrain, HexId};
use uoc_observation::{PlayerObservation, VisibleParts};
use uoc_presentation::{PresentationPlugin, VisibleFrame};
use uoc_rendering::{
    RenderSpatialLayout,
    preview_board::{BoardSurface, PreviewBoard},
};

#[test]
fn board_shares_assets_and_removes_concealed_tiles() {
    let mut app = App::new();
    let (first, second, unknown) = (HexId(1), HexId(2), HexId(3));
    app.init_resource::<Assets<Image>>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .insert_resource(
            RenderSpatialLayout::from_positions([(first, Vec3::ZERO), (second, Vec3::X)]).unwrap(),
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
    let mut seen = std::collections::HashSet::new();
    for kind in [BoardTerrain::Sea, BoardTerrain::Forest, BoardTerrain::City] {
        app.insert_resource(BoardSurface(BTreeMap::from([(first, kind)])));
        app.update();

        let tile = tiles.single(app.world()).unwrap();
        assert!(seen.insert(tile.2.0.id()));
        assert!(
            app.world()
                .resource::<Assets<StandardMaterial>>()
                .contains(tile.2.0.id())
        );
    }
    app.world_mut().resource_mut::<VisibleFrame>().clear();
    app.update();
    assert_eq!(tiles.iter(app.world()).count(), 0);
}
