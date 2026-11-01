//! Session owns the sole authoritative state. No `read(&GameState)` public escape hatch.
use crate::{GameState, ObservationError, SimulationError, Transition};
use crate::observation::observe;
use crate::rules::{execute_with, LegacyRulesUnderReconstruction};
use uoc_domain::{ActionActor, ActionIntent, FactionId, GameAction};
use uoc_observation::PlayerObservation;

/// A COMMITTED command. Its actor and action are minted within the trusted session.
/// External callers cannot construct or edit one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssuedCommand {
    expected_revision: u64,
    actor: ActionActor,
    action: GameAction,
}
impl IssuedCommand {
    #[cfg(test)]
    pub(crate) fn for_tests(expected_revision: u64, actor: ActionActor, action: GameAction) -> Self {
        Self { expected_revision, actor, action }
    }
    pub fn expected_revision(&self) -> u64 { self.expected_revision }
    pub fn actor(&self) -> &ActionActor { &self.actor }
    pub fn action(&self) -> &GameAction { &self.action }
    pub(crate) fn faction(&self) -> FactionId {
        match &self.actor { ActionActor::Human(f) | ActionActor::Ai(f) => *f,
            ActionActor::System => unreachable!("system actions have distinct internal dispatch") }
    }
}

pub struct SimulationSession { state: GameState }

/// A borrowed, scoped authority capability. It cannot outlive the mutable session loan.
/// Cannot be created by user-facing crates because its fields are private.
pub struct PlayerSeat<'a> {
    session: &'a mut SimulationSession,
    actor: ActionActor,
}
impl PlayerSeat<'_> {
    pub fn submit(&mut self, intent: ActionIntent) -> Result<Transition, SimulationError> {
        let command = IssuedCommand {
            expected_revision: intent.expected_revision(),
            actor: self.actor.clone(),
            action: intent.into_action(),
        };
        execute_with(&mut self.session.state, command, &LegacyRulesUnderReconstruction)
    }
}
impl SimulationSession {
    /// An actual playable constructor must validate a ScenarioDefinition first.
    /// No public `from_state` or `new_unvalidated_fixture` constructor is offered.
    pub fn from_scenario(_scenario: &uoc_scenario::ScenarioDefinition) -> Result<Self, SimulationError> {
        Err(SimulationError::NotImplemented("validated scenario bootstrap"))
    }
    pub fn revision(&self) -> u64 { self.state.revision() }
    pub fn observe(&self, viewer: FactionId) -> Result<PlayerObservation, ObservationError> {
        observe(&self.state, viewer)
    }
    /// The authority layer authenticates the connection and binds its faction once.
    /// `PlayerSeat` checks active faction at commit; faction enrollment remains TODO.
    pub fn player_seat(&mut self, faction: FactionId) -> PlayerSeat<'_> {
        PlayerSeat { session: self, actor: ActionActor::Human(faction) }
    }
    /// Trusted runtime only; never expose this from UI or networking crates.
    pub fn ai_seat(&mut self, faction: FactionId) -> PlayerSeat<'_> {
        PlayerSeat { session: self, actor: ActionActor::Ai(faction) }
    }
}

/// ```compile_fail
/// use uoc_simulation::IssuedCommand;
/// let cmd = IssuedCommand { expected_revision: 0, actor: uoc_domain::ActionActor::System,
///                           action: uoc_domain::GameAction::EndTurn };
/// ```
///
/// ```compile_fail
/// use uoc_simulation::SimulationSession;
/// fn steal_truth(s: &SimulationSession) { let _ = s.read(); }
/// ```
pub fn authority_boundary() {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use uoc_domain::{PhaseKind, HexId};
    use uoc_spatial::HexMap;
    #[test]
    fn unauthorized_faction_is_rejected_before_unimplemented_rules() {
        let state = GameState::empty_for_tests(Arc::new(HexMap::empty_for_tests()), crate::TurnState {
            turn: 1, phase_index: 0, active_faction: FactionId(1),
            phase_kind: PhaseKind::Playing, action_ordinal: 0,
        });
        let mut session = SimulationSession { state };
        let result = session.player_seat(FactionId(2)).submit(ActionIntent::new(0, GameAction::Move { unit_id: uoc_domain::UnitId(1), route: vec![HexId(1)] }));
        assert_eq!(result, Err(SimulationError::PermissionDenied));
        assert_eq!(session.revision(), 0);
    }
    #[test]
    fn fog_policy_fails_closed() {
        let state = GameState::empty_for_tests(Arc::new(HexMap::empty_for_tests()), crate::TurnState {
            turn: 1, phase_index: 0, active_faction: FactionId(1),
            phase_kind: PhaseKind::Playing, action_ordinal: 0,
        });
        let session = SimulationSession { state };
        assert_eq!(session.observe(FactionId(1)), Err(ObservationError::VisibilityRulesNotImplemented));
    }
}

impl SimulationSession {
    /// Trusted persistence export. Must serialize ALL authority fields, RNG, and revision,
    /// using an explicit stable versioned DTO; do not derive Serialize on GameState.
    pub fn export_checkpoint(&self) -> Result<crate::CommittedCheckpoint, SimulationError> {
        Err(SimulationError::NotImplemented("authoritative checkpoint export"))
    }
    /// Restore accepts UNTRUSTED data and MUST validate schema, scenario/ruleset hash,
    /// foreign references, deterministic RNG state and domain invariants before returning.
    /// There is no public unchecked from_state constructor.
    pub fn restore_checkpoint(
        _scenario: &uoc_scenario::ScenarioDefinition,
        _snapshot_format: u32,
        _snapshot_bytes: &[u8],
        _ruleset_digest: [u8; 32],
    ) -> Result<Self, SimulationError> {
        Err(SimulationError::NotImplemented("validated authoritative checkpoint restore"))
    }
}
