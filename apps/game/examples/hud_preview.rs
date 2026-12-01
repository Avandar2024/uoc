//! Read-only HUD workbench. These are authored display fixtures, not a scenario.
use bevy::prelude::*;
use uoc_domain::{FactionId, HexId, HqId, ObjectiveId, UnitId};
use uoc_interface::{CommandHudPlugin, InterfacePlugin, ReadOnlyHud};
use uoc_observation::{
    EnemyContact, OwnUnitView, PlayerObservation, VisibleHq, VisibleObjective, VisibleParts,
};
use uoc_presentation::{BridgeStage, PresentationPlugin, VisibleFrame};
use uoc_rendering::{DiagnosticRenderingPlugin, RenderSpatialLayout, RenderingPlugin};

fn main() {
    App::new()
        .add_plugins((DefaultPlugins, MeshPickingPlugin))
        .add_plugins((
            PresentationPlugin,
            RenderingPlugin,
            DiagnosticRenderingPlugin,
            InterfacePlugin,
            CommandHudPlugin,
        ))
        .init_resource::<ReadOnlyHud>()
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            switch_sample.in_set(BridgeStage::PublishObservation),
        )
        .run();
}

fn setup(mut commands: Commands, mut frame: ResMut<VisibleFrame>) {
    commands.insert_resource(
        RenderSpatialLayout::from_positions([
            (HexId(10), Vec3::new(-3., 0., 0.)),
            (HexId(20), Vec3::new(3., 0., 0.)),
            (HexId(30), Vec3::new(-3., 0., 3.)),
            (HexId(40), Vec3::new(3., 0., 3.)),
        ])
        .expect("fixture coordinates are finite and distinct"),
    );
    frame
        .accept(sample(1, true))
        .expect("valid initial fixture");
    commands.spawn((Node { position_type: PositionType::Absolute, left: px(16), bottom: px(16), padding: UiRect::all(px(10)), ..default() },
        BackgroundColor(Color::srgb(0.05,0.09,0.11)),
        children![Text::new("READ-ONLY PREVIEW  |  Synthetic data\nClick a marker to inspect it\nArrows: pan   Wheel: zoom   F: center selection   Home: reset\n[1] All objects   [2] Contact concealed   [3] No view")],
    ));
}

fn switch_sample(keys: Res<ButtonInput<KeyCode>>, mut frame: ResMut<VisibleFrame>) {
    if keys.just_pressed(KeyCode::Digit3) {
        frame.clear();
        return;
    }
    let contact = if keys.just_pressed(KeyCode::Digit1) {
        true
    } else if keys.just_pressed(KeyCode::Digit2) {
        false
    } else {
        return;
    };
    let revision = frame.scope().map_or(1, |s| s.revision().saturating_add(1));
    if frame.accept(sample(revision, contact)).is_err() {
        frame.clear();
    }
}

fn sample(revision: u64, contact: bool) -> PlayerObservation {
    let mut parts = VisibleParts {
        visible_hexes: [HexId(10), HexId(30), HexId(40)].into(),
        own_units: vec![OwnUnitView {
            id: UnitId(1),
            at: Some(HexId(10)),
            active_steps: 4,
            suppressed_steps: 1,
            supply_level: 3,
            move_points: 2,
            action_points: 1,
        }],
        visible_hqs: vec![VisibleHq {
            id: HqId(3),
            at: Some(HexId(30)),
        }],
        visible_objectives: vec![VisibleObjective {
            id: ObjectiveId(4),
            at: Some(HexId(40)),
        }],
        ..default()
    };
    if contact {
        parts.visible_hexes.insert(HexId(20));
        parts.enemy_contacts.push(EnemyContact {
            id: UnitId(2),
            last_seen_at: HexId(20),
        });
    }
    PlayerObservation::from_filtered_parts(FactionId(1), revision, parts)
}
