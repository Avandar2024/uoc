//! Replay is authoritative reconstruction, not reapplying visual DomainEvent cues.
//! A replayed GameAction must be checked by Simulation; never deserialize a GameState directly.
use crate::codec::RestoreImage;
use crate::model::EncodedJournalEntry;
use crate::{PersistenceError, PersistenceResult};
use uoc_scenario::ScenarioDefinition;
use uoc_simulation::SimulationSession;

/// Monotonic chain verifier state; actual command decoding is pending stable action tags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayCursor {
    pub next_revision: u64,
    pub expected_ruleset_digest: [u8; 32],
}

/// Restore must fail closed on hash, ruleset, RNG or revision mismatch.
/// Never return a partially restored SimulationSession to Bevy.
pub fn restore_session(
    _scenario: &ScenarioDefinition,
    _image: &RestoreImage,
    _records: &[EncodedJournalEntry],
) -> PersistenceResult<SimulationSession> {
    Err(PersistenceError::NotImplemented(
        "strict ruleset validation + authoritative replay",
    ))
}
