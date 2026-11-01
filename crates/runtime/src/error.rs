//! Trusted composition-boundary errors; do not directly expose these to Bevy UI.
use thiserror::Error;
#[derive(Debug, Error)]
pub enum RuntimeError {
    #[error("authoritative session is not initialized")]
    NotInitialized,
    #[error("required ECS resource is unavailable: {name}")]
    MissingResource { name: &'static str },
    #[error("command commit failed: {0}")]
    Simulation(#[from] uoc_simulation::SimulationError),
    #[error("faction observation failed: {0}")]
    Observation(#[from] uoc_simulation::ObservationError),
}
pub type RuntimeResult<T> = Result<T, RuntimeError>;
