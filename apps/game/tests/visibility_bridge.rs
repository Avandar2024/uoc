//! Composition-layer integration tests: this is deliberately NOT inside uoc-rendering,
//! because rendering must not depend directly on the observation crate.
use bevy::prelude::*;
use uoc_domain::{FactionId, HexId, UnitId};
use uoc_observation::{OwnUnitView, PlayerObservation, VisibleParts};
use uoc_presentation::{PresentationPlugin, ProjectedObject, VisibleFrame};
use uoc_rendering::{
    OverlayError, OverlayLayer, OverlayRegistry, RenderPose, RenderSpatialLayout, RenderingPlugin,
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
