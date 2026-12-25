use super::*;
#[test]
#[ignore = "requires the installed Ardennes winter map"]
fn installed_winter_features_follow_visibility() {
    use std::path::Path;
    use uoc_presentation::{PresentationPlugin, VisibleFrame};
    let battle = BattlePreview::load(Path::new(
        "_packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith",
    ))
    .unwrap();
    let mut battle = split(battle).unwrap().1;
    let relief = Relief::load(&mut battle).unwrap();
    let hits = |battle: &StaticBoard, terrain: &Relief| {
        battle
            .positions
            .iter()
            .map(|&(id, at)| {
                let ray = Ray3d::new(Vec3::new(at.x + 0.01, 3., at.z), Dir3::NEG_Y);
                terrain.hit(id, at, ray).unwrap()
            })
            .collect::<Vec<_>>()
    };
    let original = hits(&battle, &relief);
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<Image>>()
        .init_resource::<Assets<StandardMaterial>>();
    let winter = uoc_rendering::scenery::Scenery::load(app.world_mut(), &battle)
        .unwrap()
        .unwrap();
    for (before, after) in original.into_iter().zip(hits(&battle, &relief)) {
        assert!((before - after).abs() < 1e-5);
    }

    let (id, count) = winter.placements().next().unwrap();
    let layout = uoc_rendering::RenderSpatialLayout::from_positions(battle.positions).unwrap();
    app.insert_resource(uoc_rendering::art::BoardSkin(Box::new(winter)))
        .insert_resource(layout)
        .insert_resource(relief)
        .add_plugins((
            PresentationPlugin,
            uoc_rendering::preview_board::PreviewBoard,
        ));
    app.world_mut()
        .resource_mut::<VisibleFrame>()
        .accept(uoc_observation::PlayerObservation::from_filtered_parts(
            uoc_domain::FactionId(1),
            0,
            uoc_observation::VisibleParts {
                visible_hexes: [id].into(),
                ..default()
            },
        ))
        .unwrap();
    app.update();
    let mut q = app.world_mut().query::<&Mesh3d>();
    assert_eq!(q.iter(app.world()).count(), count + 1);
    app.world_mut().resource_mut::<VisibleFrame>().clear();
    app.update();
    assert_eq!(q.iter(app.world()).count(), 0);
}
