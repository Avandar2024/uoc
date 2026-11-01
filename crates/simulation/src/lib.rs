#![forbid(unsafe_code)]
//! The ONLY authoritative mutable state crate. There is no public state-mutation API.
pub mod error;
mod state;
mod transition;
mod rules;
mod observation;
mod session;
mod checkpoint;
pub use state::{UnitState, HqState, ObjectiveState, GameState, TurnState, SupplyHubState,
    SupplySourceState, StragglersState, WeatherState, BattleResources, DeterministicRandomState};
pub use transition::{StateDelta, Transition};
pub use error::{SimulationError, RuleRejection, ObservationError, SimulationResult, ViewResult};

pub use session::{SimulationSession, PlayerSeat, IssuedCommand};
pub use checkpoint::CommittedCheckpoint;

#[cfg(test)]
mod error_tests;
