use bevy::prelude::*;
use std::path::Path;
use uoc_domain::HexId;
use uoc_interface::{CommandHudPlugin, InterfacePlugin};
use uoc_observation::{EnemyContact, OwnUnitView, PlayerObservation, VisibleParts};
use uoc_presentation::{InspectedObject, PresentationPlugin};
use uoc_presentation::{ProjectedObject, VisibleFrame, VisibleKey};
use uoc_rendering::{RenderSpatialLayout, RenderingPlugin, VisualAssetCatalog};
use uoc_rendering::{
    art::{FigureSource, Installed},
    figures::install,
};
use uoc_runtime::BattlePreview;

#[test]
#[ignore = "requires the installed DLC10 roster, models and textures"]
fn installed_figures_follow_projected_units_only() {
    let battle = BattlePreview::load(Path::new(
        "_packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith",
    ))
    .unwrap();
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<Image>>()
        .init_resource::<Assets<StandardMaterial>>()
        .add_plugins((
            PresentationPlugin,
            RenderingPlugin,
            InterfacePlugin,
            CommandHudPlugin,
        ))
        .insert_resource(VisualAssetCatalog::new(
            default(),
            default(),
            default(),
            default(),
            default(),
        ))
        .insert_resource(
            RenderSpatialLayout::from_positions([
                (HexId(1), Vec3::X),
                (HexId(2), Vec3::Z),
                (HexId(3), Vec3::ZERO),
            ])
            .unwrap(),
        );
    let map =
        uoc_rendering::scene::MapAssets::open(&battle.map_root, battle.ground_weather).unwrap();
    let source = Installed::open(&map, Path::new("_packages/dlc10")).unwrap();
    let names = install(&mut app, battle.viewer, &battle.own_model_tags, &[&source]).unwrap();
    assert_eq!(names.len(), 17);
    assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 4);
    app.insert_resource(uoc_interface::OwnUnitLabels {
        viewer: battle.viewer,
        names,
    });
    let tank = source.load("ger_pz_dlc10").unwrap().unwrap();
    let mesh = &tank.mesh;
    assert!(mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT));
    let materials = app.world().resource::<Assets<StandardMaterial>>();
    let paint = materials
        .iter()
        .map(|(_, m)| m)
        .find(|m| m.base_color_texture.is_some() && m.normal_map_texture.is_some())
        .unwrap();
    assert_eq!(paint.normal_map_texture, paint.specular_texture);
    let map = app
        .world()
        .resource::<Assets<Image>>()
        .get(paint.normal_map_texture.as_ref().unwrap())
        .unwrap();
    assert_eq!(
        map.texture_descriptor.format,
        bevy::render::render_resource::TextureFormat::Rgba8Unorm
    );
    assert!(tank.normal_specular.is_some());
    assert_eq!(mesh.count_vertices(), 660 + 4197);
    assert_eq!(mesh.indices().unwrap().len(), 3 * (569 + 3190));
    let id_for = |tag: &str| {
        *battle
            .own_model_tags
            .iter()
            .find(|(_, t)| *t == tag)
            .unwrap()
            .0
    };
    let infantry = id_for("ger_wvg_dlc10");
    let vehicle = id_for("ger_pzgr_dlc10");
    // Even a contact whose numeric ID matches a catalog entry cannot bind it.
    let contact = id_for("ger_pz_dlc10");
    let publish = |app: &mut App, revision, hex| {
        let own = |id, at| OwnUnitView {
            id,
            at: Some(at),
            active_steps: 1,
            suppressed_steps: 0,
            supply_level: 1,
            move_points: 1,
            action_points: 1,
        };
        app.world_mut()
            .resource_mut::<VisibleFrame>()
            .accept(PlayerObservation::from_filtered_parts(
                battle.viewer,
                revision,
                VisibleParts {
                    own_units: vec![own(infantry, hex), own(vehicle, HexId(3))],
                    enemy_contacts: vec![EnemyContact {
                        id: contact,
                        last_seen_at: HexId(4),
                    }],
                    visible_hexes: [HexId(1), HexId(2), HexId(3), HexId(4)].into(),
                    ..default()
                },
            ))
            .unwrap();
        app.update();
    };
    publish(&mut app, 1, HexId(1));
    let mut children = app
        .world_mut()
        .query::<(Entity, &ProjectedObject, Option<&Children>)>();
    let (parent, _, soldiers) = children
        .iter(app.world())
        .find(|(_, o, _)| o.0 == VisibleKey::OwnUnit(infantry))
        .unwrap();
    assert!(app.world().get::<Mesh3d>(parent).is_none());
    assert!(
        app.world()
            .get::<MeshMaterial3d<StandardMaterial>>(parent)
            .is_none()
    );
    assert_eq!(soldiers.unwrap().len(), 3);
    let soldier = soldiers.unwrap()[0];
    assert!(
        children
            .iter(app.world())
            .any(|(_, o, c)| o.0 == VisibleKey::EnemyContact(contact) && c.is_none())
    );
    assert!(
        children
            .iter(app.world())
            .any(|(_, o, c)| o.0 == VisibleKey::OwnUnit(vehicle) && c.unwrap().len() == 1)
    );
    app.world_mut().trigger(PointerClick {
        entity: soldier,
        pointer: Pointer::new(
            bevy::picking::pointer::PointerId::Mouse,
            bevy::picking::pointer::Location {
                target: bevy::camera::NormalizedRenderTarget::None {
                    width: 1,
                    height: 1,
                },
                position: Vec2::ZERO,
            },
        ),
        button: PointerButton::Primary,
        hit: bevy::picking::backend::HitData::new(Entity::PLACEHOLDER, 1., None, None),
        duration: default(),
        count: 1,
    });
    app.update();
    assert!(app.world().get::<InspectedObject>(parent).is_some());
    assert!(
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .any(|t| t.0.contains("German Volksgrenadier"))
    );
    publish(&mut app, 2, HexId(2));
    assert_eq!(
        app.world().get::<Transform>(parent).unwrap().translation,
        Vec3::Z
    );
    assert_eq!(app.world().get::<Children>(parent).unwrap()[0], soldier);
    app.world_mut().resource_mut::<VisibleFrame>().clear();
    app.update();
    assert_eq!(
        app.world_mut().query::<&Mesh3d>().iter(app.world()).count(),
        0
    );
}
