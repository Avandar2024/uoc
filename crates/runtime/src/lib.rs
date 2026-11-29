#![forbid(unsafe_code)]
//! ONLY trusted composition layer. No UI, AI or rendering crate can borrow `Authority`.
#[cfg(feature = "ai-support")]
mod ai_contract;
pub mod error;
#[cfg(feature = "save-support")]
mod save_bridge;
use bevy::prelude::*;
pub use error::*;
use std::sync::Mutex;
use uoc_domain::{ActionIntent, FactionId};
use uoc_observation::PlayerObservation;
use uoc_presentation::{
    ActionOutcome, ActionRequest, BridgeStage, CommandStatus, PresentationPlugin, UiRejectCode,
    ViewAvailability, VisibleFrame,
};
use uoc_simulation::{ObservationError, SimulationError, SimulationSession};

/// The trusted adapter surface is private to this crate. Bevy-side crates can
/// neither import this trait nor bypass SimulationSession's validated entry points.
trait TrustedSimulationPort: Send + Sync {
    fn submit_player(
        &mut self,
        faction: FactionId,
        intent: ActionIntent,
    ) -> Result<u64, SimulationError>;
    fn observe_player(&self, faction: FactionId) -> Result<PlayerObservation, ObservationError>;
}
impl TrustedSimulationPort for SimulationSession {
    fn submit_player(
        &mut self,
        faction: FactionId,
        intent: ActionIntent,
    ) -> Result<u64, SimulationError> {
        self.player_seat(faction)
            .submit(intent)
            .map(|transition| transition.delta().after_revision())
    }
    fn observe_player(&self, faction: FactionId) -> Result<PlayerObservation, ObservationError> {
        self.observe(faction)
    }
}

#[derive(Resource)]
struct Authority {
    session: Box<dyn TrustedSimulationPort>,
    local_faction: FactionId,
    visibility_failed: bool,
}

/// A compatibility alias for the new centralized schedule, not a second set hierarchy.
pub type RuntimeStage = BridgeStage;

pub struct RuntimePlugin {
    authority: Mutex<Option<Authority>>,
}
impl RuntimePlugin {
    pub fn without_session() -> Self {
        Self {
            authority: Mutex::new(None),
        }
    }
    pub fn with_session(session: SimulationSession, local_faction: FactionId) -> Self {
        Self {
            authority: Mutex::new(Some(Authority {
                session: Box::new(session),
                local_faction,
                visibility_failed: false,
            })),
        }
    }
}
impl Default for RuntimePlugin {
    fn default() -> Self {
        Self::without_session()
    }
}

fn public_error_code(error: &SimulationError) -> UiRejectCode {
    match error {
        SimulationError::NotImplemented(_) => UiRejectCode::NotImplemented,
        SimulationError::StaleCommand { .. } => UiRejectCode::StaleRevision,
        SimulationError::PermissionDenied => UiRejectCode::Unauthorized,
        SimulationError::InvalidPhase
        | SimulationError::UnsupportedAction(_)
        | SimulationError::Rejected(_) => UiRejectCode::InvalidAction,
        SimulationError::InvalidPatch(_)
        | SimulationError::InvariantViolation { .. }
        | SimulationError::RevisionOverflow
        | SimulationError::Logistics(_)
        | SimulationError::Spatial(_)
        | SimulationError::InvalidScenario(_) => UiRejectCode::InternalFailure,
    }
}

fn commit_requests(
    mut authority: Option<ResMut<Authority>>,
    mut requests: MessageReader<ActionRequest>,
    mut results: MessageWriter<ActionOutcome>,
) {
    for request in requests.read() {
        let status = match authority.as_mut() {
            Some(authority) => {
                let faction = authority.local_faction;
                match authority
                    .session
                    .submit_player(faction, request.intent.clone())
                {
                    Ok(committed_revision) => CommandStatus::Accepted { committed_revision },
                    Err(error) => CommandStatus::Rejected {
                        code: public_error_code(&error),
                    },
                }
            }
            None => CommandStatus::Rejected {
                code: UiRejectCode::NotInitialized,
            },
        };
        results.write(ActionOutcome {
            id: request.id,
            status,
        });
    }
}

fn publish_observation(
    mut authority: Option<ResMut<Authority>>,
    mut visible: ResMut<VisibleFrame>,
    mut notices: MessageWriter<ViewAvailability>,
) {
    let Some(authority) = authority.as_mut() else {
        visible.clear();
        return;
    };
    // A successful command can change fog. Never render a raw Transition/StateDelta.
    match authority.session.observe_player(authority.local_faction) {
        Ok(observation) => {
            if visible.accept(observation).is_ok() {
                if authority.visibility_failed {
                    notices.write(ViewAvailability { available: true });
                    authority.visibility_failed = false;
                }
            } else {
                visible.clear();
                if !authority.visibility_failed {
                    notices.write(ViewAvailability { available: false });
                    authority.visibility_failed = true;
                }
            }
        }
        Err(_) => {
            visible.clear();
            if !authority.visibility_failed {
                notices.write(ViewAvailability { available: false });
                authority.visibility_failed = true;
            }
        }
    }
}

impl Plugin for RuntimePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(PresentationPlugin);
        let authority = self
            .authority
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(authority) = authority {
            app.insert_resource(authority);
        }
        app.add_systems(Update, commit_requests.in_set(BridgeStage::Commit))
            .add_systems(
                Update,
                publish_observation.in_set(BridgeStage::PublishObservation),
            );
    }
}

/// ```compile_fail
/// use uoc_runtime::Authority; // private in this crate
/// ```
pub fn capability_boundary() {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn internal_error_maps_to_safe_code() {
        assert_eq!(
            public_error_code(&SimulationError::InvalidPatch("hidden state")),
            UiRejectCode::InternalFailure
        );
    }
    /// A strictly test-only simulation port verifies the entire ECS pipeline
    /// without inventing gameplay rules or exposing authority to presentation.
    struct FakePort {
        revision: u64,
    }
    impl TrustedSimulationPort for FakePort {
        fn submit_player(
            &mut self,
            _faction: FactionId,
            _intent: ActionIntent,
        ) -> Result<u64, SimulationError> {
            self.revision += 1;
            Ok(self.revision)
        }
        fn observe_player(
            &self,
            faction: FactionId,
        ) -> Result<PlayerObservation, ObservationError> {
            use uoc_observation::{OwnUnitView, VisibleParts};
            Ok(PlayerObservation::from_filtered_parts(
                faction,
                self.revision,
                VisibleParts {
                    own_units: vec![OwnUnitView {
                        id: uoc_domain::UnitId(1),
                        at: Some(uoc_domain::HexId(self.revision as u32 + 2)),
                        active_steps: 1,
                        suppressed_steps: 0,
                        supply_level: 1,
                        move_points: 3,
                        action_points: 1,
                    }],
                    ..Default::default()
                },
            ))
        }
    }
    #[test]
    fn bridge_commands_observation_projection_and_revisions() {
        use uoc_presentation::{ProjectedObject, VisibleHex};
        let authority = Authority {
            session: Box::new(FakePort { revision: 0 }),
            local_faction: FactionId(1),
            visibility_failed: false,
        };
        let mut app = App::new();
        app.add_plugins(RuntimePlugin {
            authority: Mutex::new(Some(authority)),
        });
        app.update();
        let old_entity = {
            let mut q = app
                .world_mut()
                .query::<(Entity, &VisibleHex, &ProjectedObject)>();
            let units: Vec<_> = q.iter(app.world()).map(|(e, at, _)| (e, at.0)).collect();
            assert_eq!(units.len(), 1);
            assert_eq!(units[0].1, uoc_domain::HexId(2));
            units[0].0
        };
        app.world_mut()
            .resource_mut::<Messages<ActionRequest>>()
            .write(ActionRequest {
                id: uoc_presentation::RequestId(7),
                intent: uoc_domain::ActionIntent::new(0, uoc_domain::GameAction::EndTurn),
            });
        app.update();
        assert_eq!(
            app.world().get::<VisibleHex>(old_entity),
            Some(&VisibleHex(uoc_domain::HexId(3)))
        );
        assert_eq!(
            app.world()
                .resource::<VisibleFrame>()
                .scope()
                .map(|scope| scope.revision()),
            Some(1)
        );
    }
    #[test]
    fn uninitialized_runtime_rejects_and_does_not_project() {
        #[derive(Resource, Default)]
        struct Feedback(Vec<ActionOutcome>);
        fn read(mut reader: MessageReader<ActionOutcome>, mut feedback: ResMut<Feedback>) {
            feedback.0.extend(reader.read().cloned());
        }
        let mut app = App::new();
        app.add_plugins(RuntimePlugin::default())
            .init_resource::<Feedback>()
            .add_systems(Update, read.after(BridgeStage::Commit));
        app.world_mut()
            .resource_mut::<Messages<ActionRequest>>()
            .write(ActionRequest {
                id: uoc_presentation::RequestId(42),
                intent: uoc_domain::ActionIntent::new(0, uoc_domain::GameAction::EndTurn),
            });
        app.update();
        let output = &app.world().resource::<Feedback>().0;
        assert_eq!(output.len(), 1);
        assert_eq!(
            output[0].status,
            CommandStatus::Rejected {
                code: UiRejectCode::NotInitialized
            }
        );
        assert!(app.world().resource::<VisibleFrame>().scope().is_none());
    }
}
