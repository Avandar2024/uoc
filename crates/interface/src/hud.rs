//! Window HUD. Install alongside InterfacePlugin in the interactive app only.
use super::inspector::{InspectorLabel, PickedObject, inspect_objects, pick_object};
use super::{UiActionQueue, UiFeedback, capture_outcomes};
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button, observe};
use uoc_domain::{FactionId, GameAction};
use uoc_presentation::{BridgeStage, CommandStatus, UiRejectCode, VisibleFrame};

/// Reads only the published viewer scope and sanitized command feedback.
pub struct CommandHudPlugin;

/// Opt-in display-only mode for observation previews with no command consumer.
#[derive(Resource, Default)]
pub struct ReadOnlyHud;

#[derive(Component)]
struct Summary;
#[derive(Component)]
struct EndTurn;
#[derive(Component)]
struct FeedbackLabel;

impl Plugin for CommandHudPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PickedObject>()
            .add_observer(pick_object)
            .add_systems(Startup, spawn_panel)
            .add_systems(
                Update,
                (refresh_scope, show_feedback, inspect_objects)
                    .after(capture_outcomes)
                    .in_set(BridgeStage::Animate),
            );
    }
}

fn spawn_panel(mut commands: Commands) {
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            top: px(16),
            left: px(16),
            padding: UiRect::all(px(16)),
            flex_direction: FlexDirection::Column,
            row_gap: px(8),
            ..default()
        },
        BackgroundColor(Color::srgba(0.05, 0.09, 0.11, 0.95)),
        children![
            (
                Text::new("COMMAND POST"),
                TextColor(Color::srgb(0.79, 0.86, 0.61))
            ),
            (Summary, Text::new("Waiting for player view")),
            (InspectorLabel, Text::default()),
            (
                EndTurn,
                Button,
                Visibility::Hidden,
                Node {
                    padding: UiRect::all(px(8)),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.18, 0.32, 0.29)),
                children![Text::new("End turn")],
                observe(request_end_turn),
            ),
            (FeedbackLabel, Text::default()),
        ],
    ));
}

fn request_end_turn(
    _: On<Activate>,
    frame: Res<VisibleFrame>,
    read_only: Option<Res<ReadOnlyHud>>,
    mut queue: ResMut<UiActionQueue>,
) {
    if read_only.is_none() && frame.scope().is_some() {
        queue.request(GameAction::EndTurn);
    }
}

fn refresh_scope(
    frame: Res<VisibleFrame>,
    read_only: Option<Res<ReadOnlyHud>>,
    mut summary: Single<&mut Text, With<Summary>>,
    mut button: Single<&mut Visibility, With<EndTurn>>,
    mut last_read_only: Local<bool>,
) {
    if !frame.is_changed() && *last_read_only == read_only.is_some() {
        return;
    }
    *last_read_only = read_only.is_some();
    if let Some(scope) = frame.scope() {
        summary.0 = format!(
            "Revision {}  |  {} visible hexes",
            scope.revision(),
            scope.visible_hexes().len()
        );
        **button = if read_only.is_some() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    } else {
        summary.0 = "Waiting for player view".into();
        **button = Visibility::Hidden;
    }
}

fn rejection_message(code: UiRejectCode) -> &'static str {
    match code {
        UiRejectCode::NotInitialized => "Game not ready. Wait for a session to start.",
        UiRejectCode::NotImplemented => "This action is not supported yet.",
        UiRejectCode::StaleRevision => "The view has changed. Review it before trying again.",
        UiRejectCode::Unauthorized => "You do not have permission for this action.",
        UiRejectCode::InvalidAction => "This action is not available in the current game state.",
        UiRejectCode::VisibilityUnavailable => "No player view available. Wait for it to return.",
        UiRejectCode::InternalFailure => "The game could not process the request.",
    }
}

fn show_feedback(
    frame: Res<VisibleFrame>,
    mut feedback: ResMut<UiFeedback>,
    mut label: Single<&mut Text, With<FeedbackLabel>>,
    mut previous_viewer: Local<Option<FactionId>>,
) {
    let latest = feedback.take_all().pop_back();
    let viewer = frame.viewer();
    // Outcomes are not tagged with a viewer. Discard the handover frame's batch.
    let switched = previous_viewer.is_some() && *previous_viewer != viewer;
    *previous_viewer = viewer;
    if viewer.is_none() || switched {
        if !label.0.is_empty() {
            label.0.clear();
        }
    } else if let Some(outcome) = latest {
        label.0 = match outcome.status {
            CommandStatus::Accepted { committed_revision } => {
                format!("Accepted at revision {committed_revision}")
            }
            CommandStatus::Rejected { code } => rejection_message(code).into(),
        };
    }
}
