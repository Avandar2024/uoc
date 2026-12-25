//! Composition-layer integration tests: this is deliberately NOT inside uoc-rendering,
//! because rendering must not depend directly on the observation crate.
use bevy::prelude::*;
use uoc_domain::{FactionId, HexId, UnitId};
use uoc_observation::{EnemyContact, OwnUnitView, PlayerObservation, VisibleParts};
use uoc_presentation::{PresentationPlugin, ProjectedObject, VisibleFrame, VisibleKey};
use uoc_rendering::{
    OverlayError, OverlayLayer, OverlayRegistry, RenderPose, RenderSpatialLayout, RenderingPlugin,
    VisualCue, VisualCueQueue,
};

fn observation(
    revision: u64,
    at: Option<HexId>,
    visible: impl IntoIterator<Item = HexId>,
) -> PlayerObservation {
    PlayerObservation::from_filtered_parts(
        FactionId(1),
        revision,
        VisibleParts {
            visible_hexes: visible.into_iter().collect(),
            own_units: vec![OwnUnitView {
                id: UnitId(8),
                at,
                active_steps: 1,
                suppressed_steps: 0,
                supply_level: 1,
                move_points: 2,
                action_points: 1,
            }],
            ..Default::default()
        },
    )
}

#[test]
fn visible_overlay_requires_a_current_authorized_frame() {
    let mut frame = VisibleFrame::default();
    let mut overlay = OverlayRegistry::default();
    assert_eq!(
        overlay.set(&frame, OverlayLayer::Selection, [HexId(1)]),
        Err(OverlayError::VisibilityUnavailable)
    );
    frame.accept(observation(4, None, [HexId(1)])).unwrap();
    assert_eq!(
        overlay.set(&frame, OverlayLayer::Selection, [HexId(1), HexId(2)]),
        Err(OverlayError::HexNotVisible)
    );
    overlay
        .set(&frame, OverlayLayer::Selection, [HexId(1)])
        .unwrap();
    assert_eq!(overlay.cells(OverlayLayer::Selection).unwrap().len(), 1);
    frame.clear();
    assert_eq!(
        overlay.set(&frame, OverlayLayer::Selection, [HexId(1)]),
        Err(OverlayError::VisibilityUnavailable)
    );
    assert!(overlay.cells(OverlayLayer::Selection).is_none());
}

#[test]
fn headless_projection_locates_only_approved_coordinates() {
    let mut app = App::new();
    app.add_plugins((PresentationPlugin, RenderingPlugin));
    app.insert_resource(
        RenderSpatialLayout::from_positions([(HexId(2), Vec3::new(3.0, 0.0, 4.0))]).unwrap(),
    );
    app.world_mut()
        .resource_mut::<VisibleFrame>()
        .accept(observation(0, Some(HexId(2)), []))
        .unwrap();
    app.update();
    let mut q = app.world_mut().query::<(&ProjectedObject, &RenderPose)>();
    let values: Vec<_> = q.iter(app.world()).map(|(_, pose)| *pose).collect();
    assert_eq!(values, vec![RenderPose::Located(Vec3::new(3.0, 0.0, 4.0))]);
    app.world_mut()
        .resource_mut::<VisibleFrame>()
        .accept(observation(1, Some(HexId(99)), []))
        .unwrap();
    app.update();
    let values: Vec<_> = q.iter(app.world()).map(|(_, pose)| *pose).collect();
    assert_eq!(values, vec![RenderPose::Unresolved]);
    app.world_mut().resource_mut::<VisibleFrame>().clear();
    app.update();
    assert_eq!(q.iter(app.world()).count(), 0);
}

#[test]
fn movement_and_fog_update_markers_cues_and_route_scope_in_one_frame() {
    let mut app = App::new();
    app.add_plugins((PresentationPlugin, RenderingPlugin));
    let (start, destination, contact_hex) = (HexId(1), HexId(2), HexId(3));
    let destination_pose = Vec3::new(4.0, 0.0, 0.0);
    let contact_pose = Vec3::new(7.0, 0.0, 0.0);
    app.insert_resource(
        RenderSpatialLayout::from_positions([
            (start, Vec3::ZERO),
            (destination, destination_pose),
            (contact_hex, contact_pose),
        ])
        .unwrap(),
    );

    let own = VisibleKey::OwnUnit(UnitId(8));
    let enemy_id = UnitId(9);
    let enemy = VisibleKey::EnemyContact(enemy_id);
    let start_frame = observation(0, Some(start), [start, destination, contact_hex]);
    let revealed = PlayerObservation::from_filtered_parts(
        start_frame.viewer(),
        start_frame.revision(),
        VisibleParts {
            visible_hexes: start_frame.visible_hexes().clone(),
            own_units: start_frame.own_units().to_vec(),
            enemy_contacts: vec![EnemyContact {
                id: enemy_id,
                last_seen_at: contact_hex,
            }],
            ..Default::default()
        },
    );
    let mut route = OverlayRegistry::default();
    {
        let mut frame = app.world_mut().resource_mut::<VisibleFrame>();
        frame.accept(revealed).unwrap();
        route
            .set(&frame, OverlayLayer::MovementPreview, [start, destination])
            .unwrap();
    }
    app.insert_resource(route);
    app.update();
    let mut markers = app
        .world_mut()
        .query::<(Entity, &ProjectedObject, &RenderPose)>();
    let own_entity = markers
        .iter(app.world())
        .find(|(_, object, _)| object.0 == own)
        .map(|(entity, _, _)| entity)
        .unwrap();
    assert!(markers.iter(app.world()).any(|(_, object, pose)| {
        object.0 == enemy && *pose == RenderPose::Located(contact_pose)
    }));
    let mut cues = app.world_mut().resource_mut::<VisualCueQueue>();
    assert!(cues.drain().any(|cue| cue
        == VisualCue::Enter {
            key: enemy,
            at: contact_hex,
        }));

    app.world_mut()
        .resource_mut::<VisibleFrame>()
        .accept(observation(1, Some(destination), [start, destination]))
        .unwrap();
    app.update();
    let markers: Vec<_> = markers
        .iter(app.world())
        .map(|(entity, object, pose)| (entity, object.0, *pose))
        .collect();
    assert_eq!(
        markers,
        [(own_entity, own, RenderPose::Located(destination_pose))]
    );
    assert!(
        app.world()
            .resource::<OverlayRegistry>()
            .cells(OverlayLayer::MovementPreview)
            .is_none()
    );
    let cues: Vec<_> = app
        .world_mut()
        .resource_mut::<VisualCueQueue>()
        .drain()
        .collect();
    assert_eq!(cues.len(), 2);
    assert!(cues.contains(&VisualCue::Move {
        key: own,
        from: start,
        to: destination,
    }));
    assert!(cues.contains(&VisualCue::Exit { key: enemy }));
}

#[test]
#[ignore = "requires local St. Vith assets and matching parquet rasters"]
fn installed_st_vith_route_commit_updates_the_bevy_board() {
    use std::path::Path;
    use uoc_domain::{ActionIntent, GameAction};
    use uoc_presentation::{
        ActionOutcome, ActionRequest, CommandStatus, RequestId, RouteOutcome, RouteRequest,
        UiRejectCode,
    };
    use uoc_runtime::BattlePreview;

    let loaded = BattlePreview::load(Path::new(
        "_packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith",
    ))
    .unwrap();
    assert!(
        loaded
            .terrain_by_hex
            .values()
            .any(|kind| *kind == uoc_runtime::BoardTerrain::Forest)
    );
    assert!(
        loaded
            .terrain_by_hex
            .values()
            .any(|kind| *kind == uoc_runtime::BoardTerrain::Open)
    );
    let board_hexes: Vec<_> = loaded.positions.iter().map(|(hex, _)| *hex).collect();
    let layout = RenderSpatialLayout::from_positions(loaded.positions).unwrap();
    let mut app = App::new();
    app.add_plugins((loaded.runtime, RenderingPlugin))
        .insert_resource(layout);
    app.update();

    let unit = UnitId(5);
    let destination = HexId(3638);
    let frame = app.world().resource::<VisibleFrame>();
    let initial_mask = frame.scope().unwrap().visible_hexes().clone();
    let hidden_destination = board_hexes
        .into_iter()
        .find(|hex| !initial_mask.contains(hex))
        .unwrap();
    let request = RouteRequest {
        id: RequestId(1),
        epoch: frame.epoch(),
        revision: frame.scope().unwrap().revision(),
        unit,
        destination,
    };
    let mut route_reader = app
        .world()
        .resource::<Messages<RouteOutcome>>()
        .get_cursor();
    app.world_mut().write_message(request.clone());
    app.world_mut().write_message(RouteRequest {
        id: RequestId(2),
        destination: hidden_destination,
        ..request.clone()
    });
    app.update();

    let mut results = route_reader.read(app.world().resource::<Messages<RouteOutcome>>());
    let result = results.next().unwrap();
    let route = result.route.clone().unwrap();
    assert_eq!(route, [HexId(3568), destination]);
    assert!(route.iter().all(|hex| initial_mask.contains(hex)));
    assert_eq!(
        results.next().unwrap().route,
        Err(UiRejectCode::InvalidAction)
    );
    assert_eq!(
        app.world()
            .resource::<VisibleFrame>()
            .scope()
            .unwrap()
            .revision(),
        request.revision
    );

    let mut action_reader = app
        .world()
        .resource::<Messages<ActionOutcome>>()
        .get_cursor();
    app.world_mut().write_message(ActionRequest {
        id: request.id,
        intent: ActionIntent::new(
            request.revision,
            GameAction::Move {
                unit_id: unit,
                route,
            },
        ),
    });
    app.world_mut().write_message(request.clone());
    app.update();
    assert_eq!(
        action_reader
            .read(app.world().resource::<Messages<ActionOutcome>>())
            .next()
            .unwrap()
            .status,
        CommandStatus::Accepted {
            committed_revision: request.revision + 1
        },
    );
    assert_eq!(
        route_reader
            .read(app.world().resource::<Messages<RouteOutcome>>())
            .next()
            .unwrap()
            .route,
        Err(UiRejectCode::StaleRevision)
    );
    let scope = app.world().resource::<VisibleFrame>().scope().unwrap();
    assert_ne!(scope.visible_hexes(), &initial_mask);
    let position = app
        .world()
        .resource::<RenderSpatialLayout>()
        .position(destination)
        .unwrap();
    let mut markers = app.world_mut().query::<(&ProjectedObject, &RenderPose)>();
    assert!(markers.iter(app.world()).any(|(object, pose)| {
        object.0 == VisibleKey::OwnUnit(unit) && *pose == RenderPose::Located(position)
    }));
}
