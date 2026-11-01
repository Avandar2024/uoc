#![forbid(unsafe_code)]
//! Source-informed AI orchestration for UOC2, explicitly *not* a rules engine.
//!
//! The only input is a sanitized `PlayerObservation`. We never borrow GameState,
//! Bevy World, a raw SimulationSession, or an omniscient enemy map.
//! "Future" is a hypothesis about visible and owned units, NOT authoritative simulation.
//!
//! Legacy flow: AI.tick -> GameData.tick_start -> Board.clear -> ordered Mission.find_future_state
//! -> FutureStateActions.get_next_action -> action-record -> check result -> next tick.
//! See docs/AI_BEHAVIOR_SOURCE_MAP.md before implementing any algorithm.
pub mod error;
pub mod catalog;
pub mod config;
pub mod board;
pub mod future;
pub mod actions;
pub mod missions;
pub mod playbook;
pub mod routers;
pub mod evaluation;
pub mod coordinator;
pub mod strategy;
pub use error::{PlanningError, PlanningResult, EvaluationError, EvaluationResult};
pub use catalog::{MissionKind, MissionDescriptor};
pub use config::{MissionConfig, MissionRegistration, RunPolicy};
pub use board::{BoardQuery, ChangeSet, ChangeTag, ObservedBoard};
pub use future::{FutureOverlay, Hypothesis};
pub use actions::{Plan, PlannedStep, SearchBudget, PreflightCheck, PostconditionCheck, GuardProvenance};
pub use missions::{Mission, MissionContext, MissionPipeline, MissionSearchOutcome};
pub use coordinator::{AiCoordinator, AiPulse, ActionCommitFeedback, ActionCommitStatus, ProposalId, ProposedAction};

/// The architecture forbids this import even if the implementation agent tries it:
/// ```compile_fail
/// use uoc_simulation::GameState;
/// fn inspect(_: &GameState) {}
/// ```
pub fn restricted_to_observations() {}
