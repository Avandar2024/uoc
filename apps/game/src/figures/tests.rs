use super::*;
use std::path::Path;
use uoc_domain::HexId;
use uoc_interface::{CommandHudPlugin, InterfacePlugin};
use uoc_observation::{EnemyContact, OwnUnitView, PlayerObservation, VisibleParts};
use uoc_presentation::{InspectedObject, PresentationPlugin};
use uoc_rendering::{RenderSpatialLayout, RenderingPlugin, VisualAssetCatalog};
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
    let source =
        crate::art::installed::Installed::open(&battle.map_root, Path::new("_packages/dlc10"))
            .unwrap();
    install(&mut app, battle.viewer, &battle.own_model_tags, &[&source]).unwrap();
    let figures = app.world().resource::<Figures>();
    assert_eq!(figures.tags.len(), 17);
    assert_eq!(figures.catalog.len(), 4);
    let tank = &figures.catalog["ger_pz_dlc10"];
    let mesh = app
        .world()
        .resource::<Assets<Mesh>>()
        .get(&tank.mesh)
        .unwrap();
    assert!(mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT));
    let paint = app
        .world()
        .resource::<Assets<StandardMaterial>>()
        .get(&tank.paint)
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
    assert_eq!(mesh.count_vertices(), 660 + 4197);
    assert_eq!(mesh.indices().unwrap().len(), 3 * (569 + 3190));
    let id_for = |tag: &str| *figures.tags.iter().find(|(_, t)| *t == tag).unwrap().0;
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

struct TestSource {
    calls: std::cell::Cell<usize>,
    result: Result<Option<&'static str>, &'static str>,
}

impl TestSource {
    fn new(result: Result<Option<&'static str>, &'static str>) -> Self {
        Self {
            calls: default(),
            result,
        }
    }
}

impl FigureSource for TestSource {
    fn load(&self, _: &str) -> Result<Option<crate::art::FigureAsset>, Error> {
        self.calls.set(self.calls.get() + 1);
        Ok(self
            .result
            .map_err(Error::Format)?
            .map(|name| crate::art::FigureAsset {
                name: name.into(),
                mesh: Cuboid::default().into(),
                material: default(),
                diffuse: None,
                normal_specular: None,
                poses: vec![Transform::IDENTITY],
            }))
    }
}

#[test]
fn ordered_sources_decode_each_type_once_and_share_handles() {
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>();
    let first = TestSource::new(Ok(None));
    let second = TestSource::new(Ok(Some("model")));
    let unused = TestSource::new(Err("unexpected source"));
    let tags = BTreeMap::from([
        (UnitId(1), "same".to_string()),
        (UnitId(2), "same".to_string()),
    ]);
    install(&mut app, FactionId(1), &tags, &[&first, &second, &unused]).unwrap();
    assert_eq!(
        (first.calls.get(), second.calls.get(), unused.calls.get()),
        (1, 1, 0)
    );
    assert_eq!(app.world().resource::<Figures>().catalog.len(), 1);
    assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 1);
    assert_eq!(
        app.world()
            .resource::<uoc_interface::OwnUnitLabels>()
            .names
            .len(),
        2
    );
}

#[test]
fn corrupt_source_does_not_silently_substitute_art() {
    let failed = TestSource::new(Err("bad metadata"));
    let unused = TestSource::new(Ok(Some("wrong")));
    let tags = BTreeMap::from([(UnitId(1), "unit".to_string())]);
    let result = install(&mut App::new(), FactionId(1), &tags, &[&failed, &unused]);
    assert!(matches!(result, Err(Error::Format("bad metadata"))));
    assert_eq!(unused.calls.get(), 0);
}
