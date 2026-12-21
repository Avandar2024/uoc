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
pub mod actions;
pub mod board;
pub mod basic;
pub mod catalog;
pub mod config;
pub mod coordinator;
pub mod error;
pub mod evaluation;
pub mod future;
pub mod missions;
pub mod playbook;
pub mod routers;
pub mod strategy;
pub use actions::{
    GuardProvenance, Plan, PlannedStep, PostconditionCheck, PreflightCheck, SearchBudget,
};
pub use board::{BoardQuery, ChangeSet, ChangeTag, ObservedBoard};
pub use catalog::{MissionDescriptor, MissionKind};
pub use config::{MissionConfig, MissionRegistration, RunPolicy};
pub use coordinator::{
    ActionCommitFeedback, ActionCommitStatus, AiCoordinator, AiPulse, ProposalId, ProposedAction,
};
pub use error::{EvaluationError, EvaluationResult, PlanningError, PlanningResult};
pub use future::{FutureOverlay, Hypothesis};
pub use missions::{Mission, MissionContext, MissionPipeline, MissionSearchOutcome};

/// The architecture forbids this import even if the implementation agent tries it:
/// ```compile_fail
/// use uoc_simulation::GameState;
/// fn inspect(_: &GameState) {}
/// ```
pub fn restricted_to_observations() {}
