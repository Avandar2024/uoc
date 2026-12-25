#![forbid(unsafe_code)]
//! ONLY trusted composition layer. No UI, AI or rendering crate can borrow `Authority`.
#[cfg(feature = "ai-support")]
mod ai_contract;
mod battle_preview;
pub use battle_preview::{BattlePreview, BattlePreviewError, BoardTerrain};
pub mod error;
#[cfg(feature = "save-support")]
mod save_bridge;
use bevy::prelude::*;
pub use error::*;
use std::sync::Mutex;
use uoc_domain::{ActionIntent, FactionId, HexId, UnitId};
use uoc_observation::PlayerObservation;
use uoc_presentation::{
    ActionOutcome, ActionRequest, BridgeStage, CommandStatus, PresentationPlugin, RouteOutcome,
    RouteRequest, UiRejectCode, ViewAvailability, VisibleFrame,
};
use uoc_simulation::{ObservationError, SimulationError, SimulationSession};

/// The trusted adapter surface is private to this crate. Bevy-side crates can
/// neither import this trait nor bypass SimulationSession's validated entry points.
trait TrustedSimulationPort: Send + Sync {
    fn revision(&self) -> u64;
    fn submit_player(
        &mut self,
        faction: FactionId,
        intent: ActionIntent,
    ) -> Result<u64, SimulationError>;
    fn observe_player(&self, faction: FactionId) -> Result<PlayerObservation, ObservationError>;
    fn movement_route(
        &self,
        _faction: FactionId,
        _unit: UnitId,
        _destination: HexId,
    ) -> Result<Option<Vec<HexId>>, SimulationError> {
        Err(SimulationError::NotImplemented("movement_route"))
    }
}
impl TrustedSimulationPort for SimulationSession {
    fn revision(&self) -> u64 {
        SimulationSession::revision(self)
    }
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
    fn movement_route(
        &self,
        faction: FactionId,
        unit: UnitId,
        destination: HexId,
    ) -> Result<Option<Vec<HexId>>, SimulationError> {
        SimulationSession::movement_route(self, faction, unit, destination)
    }
}

#[derive(Resource)]
struct Authority {
    session: Box<dyn TrustedSimulationPort>,
    local_faction: FactionId,
    visibility_failed: bool,
    // Session-local stamp; a replacement Authority never inherits it.
    published: Option<(FactionId, u64, u64)>, // viewer, revision, frame generation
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
                published: None,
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
        | SimulationError::MissingActionInputs(_)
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
        if visible.viewer().is_some() {
            visible.clear();
        }
        return;
    };
    let viewer = authority.local_faction;
    let revision = authority.session.revision();
    if authority.published == Some((viewer, revision, visible.generation()))
        && visible
            .scope()
            .is_some_and(|s| s.viewer() == viewer && s.revision() == revision)
    {
        return;
    }
    if authority.published.is_none() || visible.viewer() != Some(viewer) {
        visible.clear();
    }
    authority.published = None;
    // A successful command can change fog. Never render a raw Transition/StateDelta.
    match authority.session.observe_player(authority.local_faction) {
        Ok(observation) => {
            if observation.viewer() == viewer
                && observation.revision() == revision
                && visible.accept(observation).is_ok()
            {
                authority.published = Some((viewer, revision, visible.generation()));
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

fn preview_routes(
    authority: Option<Res<Authority>>,
    frame: Res<VisibleFrame>,
    mut requests: MessageReader<RouteRequest>,
    mut outcomes: MessageWriter<RouteOutcome>,
) {
    for request in requests.read() {
        let route = (|| {
            let authority = authority.as_ref().ok_or(UiRejectCode::NotInitialized)?;
            let view = frame.scope().ok_or(UiRejectCode::VisibilityUnavailable)?;
            if authority.published != Some((view.viewer(), view.revision(), frame.generation())) {
                return Err(UiRejectCode::VisibilityUnavailable);
            }
            if request.epoch != frame.epoch() || request.revision != view.revision() {
                return Err(UiRejectCode::StaleRevision);
            }
            let visible = view.visible_hexes();
            if !visible.contains(&request.destination)
                || frame.visible_own_unit_hex(request.unit).is_none()
            {
                return Err(UiRejectCode::InvalidAction);
            }
            let route = authority
                .session
                .movement_route(authority.local_faction, request.unit, request.destination)
                .map_err(|error| public_error_code(&error))?
                .ok_or(UiRejectCode::InvalidAction)?;
            if route.iter().any(|at| !visible.contains(at)) {
                return Err(UiRejectCode::VisibilityUnavailable);
            }
            Ok(route)
        })();
        outcomes.write(RouteOutcome {
            request: request.clone(),
            route,
        });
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
                (publish_observation, preview_routes)
                    .chain()
                    .in_set(BridgeStage::PublishObservation),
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
    #[derive(Default)]
    struct FakePort {
        revision: u64,
        calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    }
    impl TrustedSimulationPort for FakePort {
        fn revision(&self) -> u64 {
            self.revision
        }
        fn submit_player(
            &mut self,
            _faction: FactionId,
            intent: ActionIntent,
        ) -> Result<u64, SimulationError> {
            if intent.expected_revision() != self.revision {
                return Err(SimulationError::StaleCommand {
                    expected: intent.expected_revision(),
                    actual: self.revision,
                });
            }
            self.revision += 1;
            Ok(self.revision)
        }
        fn observe_player(
            &self,
            faction: FactionId,
        ) -> Result<PlayerObservation, ObservationError> {
            use uoc_observation::{OwnUnitView, VisibleParts};
            self.calls
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if faction == FactionId(99) {
                return Err(ObservationError::UnknownFaction);
            }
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
        use std::sync::atomic::Ordering::Relaxed;
        use uoc_presentation::{ProjectedObject, VisibleHex};
        let fake = FakePort::default();
        let calls = fake.calls.clone();
        let authority = Authority {
            published: None,
            session: Box::new(fake),
            local_faction: FactionId(1),
            visibility_failed: false,
        };
        let mut app = App::new();
        app.add_plugins(RuntimePlugin {
            authority: Mutex::new(Some(authority)),
        });
        app.update();
        for _ in 0..600 {
            app.update();
        }
        assert_eq!(calls.load(Relaxed), 1);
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
        assert_eq!(calls.load(Relaxed), 2);
        app.world_mut()
            .resource_mut::<Messages<ActionRequest>>()
            .write(ActionRequest {
                id: uoc_presentation::RequestId(8),
                intent: ActionIntent::new(0, uoc_domain::GameAction::EndTurn),
            });
        app.update();
        assert_eq!(calls.load(Relaxed), 2);
        app.world_mut().resource_mut::<Authority>().local_faction = FactionId(99);
        app.update();
        assert!(app.world().resource::<VisibleFrame>().scope().is_none());
        assert!(app.world().get::<ProjectedObject>(old_entity).is_none());
        assert!(
            app.world()
                .resource::<Messages<uoc_presentation::PresentationCue>>()
                .is_empty()
        );
        app.update();
        assert_eq!(calls.load(Relaxed), 4);
        app.world_mut().resource_mut::<Authority>().local_faction = FactionId(2);
        app.update();
        assert_eq!(
            app.world().resource::<VisibleFrame>().viewer(),
            Some(FactionId(2))
        );
        assert_eq!(calls.load(Relaxed), 5);
        let replacement = FakePort {
            revision: 1,
            ..Default::default()
        };
        let replacement_calls = replacement.calls.clone();
        app.world_mut().insert_resource(Authority {
            published: None,
            session: Box::new(replacement),
            local_faction: FactionId(2),
            visibility_failed: false,
        });
        let previous = app
            .world_mut()
            .query::<(Entity, &ProjectedObject)>()
            .iter(app.world())
            .next()
            .unwrap()
            .0;
        let generation = app.world().resource::<VisibleFrame>().generation();
        app.update();
        assert_eq!(replacement_calls.load(Relaxed), 1);
        assert!(app.world().get::<ProjectedObject>(previous).is_none());
        assert_ne!(
            app.world().resource::<VisibleFrame>().generation(),
            generation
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
