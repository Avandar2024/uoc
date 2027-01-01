use bevy::{prelude::*, window::PrimaryWindow};
use uoc_domain::{ActionIntent, GameAction, HexId};
use uoc_presentation::{
    ActionOutcome, ActionRequest, BridgeStage, InspectedObject, ProjectedObject, RequestId,
    RouteOutcome, RouteRequest, VisibleFrame, VisibleKey,
};
use uoc_rendering::RenderSpatialLayout;

#[derive(Resource, Default)]
struct Preview {
    sequence: u64,
    request: Option<RouteRequest>,
    route: Vec<HexId>,
    submitted: Option<RequestId>,
}

pub struct BattleControls;
impl Plugin for BattleControls {
    fn build(&self, app: &mut App) {
        app.init_resource::<Preview>()
            .add_systems(Update, collect.in_set(BridgeStage::CollectInput))
            .add_systems(Update, (receive, draw).chain().after(BridgeStage::Animate));
    }
}

fn current(frame: &VisibleFrame, request: &RouteRequest) -> bool {
    frame.epoch() == request.epoch
        && frame
            .scope()
            .is_some_and(|scope| scope.revision() == request.revision)
}

#[allow(clippy::too_many_arguments)]
fn collect(
    relief: Option<Res<uoc_rendering::relief::Relief>>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    frame: Res<VisibleFrame>,
    layout: Res<RenderSpatialLayout>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    selected: Query<&ProjectedObject, With<InspectedObject>>,
    mut preview: ResMut<Preview>,
    mut queries: MessageWriter<RouteRequest>,
    mut actions: MessageWriter<ActionRequest>,
) {
    let unit = selected.single().ok().and_then(|object| match object.0 {
        VisibleKey::OwnUnit(unit) => Some(unit),
        _ => None,
    });
    if preview
        .request
        .as_ref()
        .is_some_and(|request| !current(&frame, request) || Some(request.unit) != unit)
        || keys.just_pressed(KeyCode::Escape)
    {
        preview.request = None;
        preview.route.clear();
    }
    if mouse.just_pressed(MouseButton::Right) {
        preview.request = None;
        preview.route.clear();
        let (Some(scope), Some(unit), Some(cursor)) =
            (frame.scope(), unit, window.cursor_position())
        else {
            return;
        };
        let (camera, transform) = *camera;
        let Ok(ray) = camera.viewport_to_world(transform, cursor) else {
            return;
        };
        let Some(distance) = ray.intersect_plane(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y)) else {
            return;
        };
        let point = ray.get_point(distance);
        let Some(destination) = scope
            .visible_hexes()
            .iter()
            .filter_map(|&hex| {
                let at = layout.position(hex)?;
                if let Some(terrain) = &relief {
                    return terrain.hit(hex, at, ray).map(|d| (hex, d));
                }
                let delta = point - at;
                uoc_rendering::diagnostic::inside_cell(delta)
                    .then_some((hex, delta.length_squared()))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(hex, _)| hex)
        else {
            return;
        };
        preview.sequence = preview.sequence.wrapping_add(1);
        let request = RouteRequest {
            id: RequestId(preview.sequence),
            epoch: frame.epoch(),
            revision: scope.revision(),
            unit,
            destination,
        };
        queries.write(request.clone());
        preview.request = Some(request);
    }
    if keys.just_pressed(KeyCode::Enter)
        && !preview.route.is_empty()
        && let Some(request) = preview.request.take()
    {
        preview.submitted = Some(request.id);
        actions.write(ActionRequest {
            id: request.id,
            intent: ActionIntent::new(
                request.revision,
                GameAction::Move {
                    unit_id: request.unit,
                    route: std::mem::take(&mut preview.route),
                },
            ),
        });
    }
}

fn receive(
    frame: Res<VisibleFrame>,
    mut outcomes: MessageReader<RouteOutcome>,
    mut preview: ResMut<Preview>,
    mut outcomes_actions: MessageReader<ActionOutcome>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    for outcome in outcomes.read() {
        if preview
            .request
            .as_ref()
            .is_some_and(|r| r.id == outcome.request.id && current(&frame, r))
        {
            match &outcome.route {
                Ok(route) => {
                    preview.route.clone_from(route);
                    window.title = "UOC Preview · Enter to move".into();
                }
                Err(_) => {
                    preview.request = None;
                    window.title = "UOC Preview · No available route".into();
                }
            }
        }
    }
    for outcome in outcomes_actions
        .read()
        .filter(|outcome| Some(outcome.id) == preview.submitted)
    {
        window.title = match outcome.status {
            uoc_presentation::CommandStatus::Accepted { .. } => "UOC Preview · Unit moved",
            uoc_presentation::CommandStatus::Rejected { .. } => "UOC Preview · Move rejected",
        }
        .into();
    }
    preview.submitted = None;
}

fn draw(
    frame: Res<VisibleFrame>,
    layout: Res<RenderSpatialLayout>,
    preview: Res<Preview>,
    inspected: Query<&ProjectedObject, With<InspectedObject>>,
    mut gizmos: Gizmos,
) {
    let Some(scope) = frame.scope() else { return };
    if !preview.request.as_ref().is_some_and(|r| {
        current(&frame, r)
            && inspected
                .single()
                .is_ok_and(|object| object.0 == VisibleKey::OwnUnit(r.unit))
    }) || preview
        .route
        .iter()
        .any(|hex| !scope.visible_hexes().contains(hex) || layout.position(*hex).is_none())
    {
        return;
    }
    for &hex in &preview.route {
        if let Some(at) = layout.position(hex) {
            uoc_rendering::diagnostic::outline_cell(
                &mut gizmos,
                at,
                uoc_rendering::OverlayLayer::MovementPreview,
            );
        }
    }
    for pair in preview.route.windows(2) {
        if let (Some(from), Some(to)) = (layout.position(pair[0]), layout.position(pair[1])) {
            let lift = Vec3::Y * 0.28;
            gizmos.line(from + lift, to + lift, Color::srgb(0.2, 0.92, 0.8));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::{ComputedCameraValues, RenderTargetInfo};
    use uoc_domain::{FactionId, UnitId};
    use uoc_observation::{OwnUnitView, PlayerObservation, VisibleParts};
    use uoc_presentation::PresentationPlugin;

    #[test]
    fn board_click_requests_visible_route_and_enter_confirms_preview() {
        let mut app = App::new();
        app.add_plugins(PresentationPlugin)
            .init_resource::<Preview>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, collect.in_set(BridgeStage::CollectInput));
        let origin = HexId(10);
        let destination = HexId(11);
        let unit = UnitId(3);
        app.insert_resource(
            RenderSpatialLayout::from_positions([(origin, Vec3::X), (destination, Vec3::ZERO)])
                .unwrap(),
        );
        app.world_mut()
            .resource_mut::<VisibleFrame>()
            .accept(PlayerObservation::from_filtered_parts(
                FactionId(1),
                3,
                VisibleParts {
                    visible_hexes: [origin, destination].into(),
                    own_units: vec![OwnUnitView {
                        id: unit,
                        at: Some(origin),
                        active_steps: 1,
                        suppressed_steps: 0,
                        supply_level: 1,
                        move_points: 2,
                        action_points: 3,
                    }],
                    ..Default::default()
                },
            ))
            .unwrap();
        let mut window = Window {
            resolution: (800, 600).into(),
            ..Default::default()
        };
        window.set_cursor_position(Some(Vec2::new(400., 300.)));
        app.world_mut().spawn((window, PrimaryWindow));
        app.world_mut().spawn((
            Camera3d::default(),
            Camera {
                computed: ComputedCameraValues {
                    clip_from_view: bevy::math::proj::perspective_infinite_reverse(
                        1.,
                        4. / 3.,
                        0.1,
                    ),
                    target_info: Some(RenderTargetInfo {
                        physical_size: UVec2::new(800, 600),
                        scale_factor: 1.,
                    }),
                    ..Default::default()
                },
                ..Default::default()
            },
            GlobalTransform::from(
                Transform::from_xyz(0., 10., 10.).looking_at(Vec3::ZERO, Vec3::Y),
            ),
        ));
        app.world_mut()
            .spawn((ProjectedObject(VisibleKey::OwnUnit(unit)), InspectedObject));
        let mut routes = app
            .world()
            .resource::<Messages<RouteRequest>>()
            .get_cursor();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);
        app.update();
        let request = routes
            .read(app.world().resource::<Messages<RouteRequest>>())
            .next()
            .unwrap();
        assert_eq!(
            (request.revision, request.unit, request.destination),
            (3, unit, destination)
        );

        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .reset_all();
        app.world_mut().resource_mut::<Preview>().route = vec![origin, destination];
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Enter);
        let mut actions = app
            .world()
            .resource::<Messages<ActionRequest>>()
            .get_cursor();
        app.update();
        let action = actions
            .read(app.world().resource::<Messages<ActionRequest>>())
            .next()
            .unwrap();
        assert_eq!(
            action.intent,
            ActionIntent::new(
                3,
                GameAction::Move {
                    unit_id: unit,
                    route: vec![origin, destination],
                }
            )
        );
    }
}
