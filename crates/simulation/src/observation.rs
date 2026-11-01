//! Authoritative visibility policy. Fails closed until exact legacy fog rules are ported.
use crate::{GameState, ObservationError};
use uoc_domain::FactionId;
use uoc_observation::PlayerObservation;



/// It is deliberately impossible to obtain an omniscient view through this API.
/// TODO: implement faction filtering based on verified legacy visibility semantics.
pub(crate) fn observe(_state: &GameState, _viewer: FactionId) -> Result<PlayerObservation, ObservationError> {
    Err(ObservationError::VisibilityRulesNotImplemented)
}
