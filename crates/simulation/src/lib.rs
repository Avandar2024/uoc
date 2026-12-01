#![forbid(unsafe_code)]
//! The ONLY authoritative mutable state crate. There is no public state-mutation API.
mod bootstrap;
mod checkpoint;
pub mod error;
mod observation;
mod rules;
mod session;
mod state;
mod supply_search;
mod transition;
pub use error::{ObservationError, RuleRejection, SimulationError, SimulationResult, ViewResult};
pub use state::{
    BattleResources, DeterministicRandomState, FactionState, GameState, HqState, ObjectiveState,
    StragglersState, SupplyHubState, SupplySourceState, TurnState, UnitState, WeatherKind,
    WeatherState,
};
pub use transition::{StateDelta, Transition};

pub use checkpoint::CommittedCheckpoint;
pub use session::{IssuedCommand, PlayerSeat, SimulationSession};

#[cfg(test)]
mod error_tests;
#[cfg(test)]
mod legacy_terrain_search_tests;
