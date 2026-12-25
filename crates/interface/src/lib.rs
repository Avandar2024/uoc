#![forbid(unsafe_code)]
//! UI creates only GameAction. Revision is taken from a sanitized visible frame;
//! the runtime authenticates faction and binds actor at commit time.
pub mod error;
mod hud;
mod inspector;
use bevy::prelude::*;
pub use error::*;
pub use hud::{CommandHudPlugin, ReadOnlyHud};
pub use inspector::OwnUnitLabels;
use std::collections::VecDeque;
use uoc_domain::{ActionIntent, GameAction};
use uoc_presentation::{ActionOutcome, ActionRequest, BridgeStage, RequestId, VisibleFrame};

#[derive(Resource, Default)]
pub struct UiActionQueue(VecDeque<GameAction>);
impl UiActionQueue {
    pub fn request(&mut self, action: GameAction) {
        self.0.push_back(action);
    }
}

#[derive(Resource, Default)]
pub struct UiFeedback(VecDeque<ActionOutcome>);
impl UiFeedback {
    pub fn take_all(&mut self) -> VecDeque<ActionOutcome> {
        std::mem::take(&mut self.0)
    }
}

fn dispatch_actions(
    mut actions: ResMut<UiActionQueue>,
    frame: Res<VisibleFrame>,
    mut writer: MessageWriter<ActionRequest>,
    mut feedback: ResMut<UiFeedback>,
    mut next_id: Local<u64>,
) {
    let Some(action) = actions.0.pop_front() else {
        return;
    };
    let id = RequestId(*next_id);
    *next_id = next_id.wrapping_add(1);
    let Some(scope) = frame.scope() else {
        // Never replay stale actions after reconnect or visibility recovery.
        feedback.0.push_back(ActionOutcome {
            id,
            status: uoc_presentation::CommandStatus::Rejected {
                code: uoc_presentation::UiRejectCode::VisibilityUnavailable,
            },
        });
        return;
    };
    // One action per frame: subsequent intents use the revision after this commit.
    writer.write(ActionRequest {
        id,
        intent: ActionIntent::new(scope.revision(), action),
    });
}

fn capture_outcomes(mut reader: MessageReader<ActionOutcome>, mut feedback: ResMut<UiFeedback>) {
    feedback.0.extend(reader.read().cloned());
}

pub struct InterfacePlugin;
impl Plugin for InterfacePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UiActionQueue>()
            .init_resource::<UiFeedback>()
            .add_systems(Update, dispatch_actions.in_set(BridgeStage::CollectInput))
            .add_systems(Update, capture_outcomes.after(BridgeStage::Commit));
        // TODO: actual selection, route preview, player UI, outcome notifications.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uoc_presentation::{CommandStatus, PresentationPlugin, UiRejectCode};
    #[test]
    fn cannot_queue_an_action_for_later_execution_without_visibility() {
        let mut app = App::new();
        app.add_plugins((PresentationPlugin, InterfacePlugin));
        app.world_mut()
            .resource_mut::<UiActionQueue>()
            .request(GameAction::EndTurn);
        app.update();
        assert!(app.world().resource::<UiActionQueue>().0.is_empty());
        let feedback = &app.world().resource::<UiFeedback>().0;
        assert_eq!(feedback.len(), 1);
        assert_eq!(
            feedback[0].status,
            CommandStatus::Rejected {
                code: UiRejectCode::VisibilityUnavailable
            }
        );
    }
}
