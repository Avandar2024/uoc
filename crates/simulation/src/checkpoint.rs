//! Sealed authoritative snapshot payload minted only by SimulationSession.
//! Serialization details belong inside simulation, NOT persistence or Bevy.

/// External callers cannot forge checkpoints with struct literals.
/// ```compile_fail
/// use uoc_simulation::CommittedCheckpoint;
/// let forged = CommittedCheckpoint { revision: 0, format_version: 1, bytes: vec![] };
/// ```
#[derive(Clone)]
pub struct CommittedCheckpoint {
    revision: u64,
    format_version: u32,
    bytes: Vec<u8>,
}
impl std::fmt::Debug for CommittedCheckpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommittedCheckpoint")
            .field("revision", &self.revision)
            .field("payload_len", &self.bytes.len())
            .finish_non_exhaustive()
    }
}
impl CommittedCheckpoint {
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn format_version(&self) -> u32 {
        self.format_version
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

/// Revision-zero anchor for deterministic replay. Only the trusted save
/// boundary may consume these fields. This is never a live state constructor.
pub struct ReplayOrigin<'a>(&'a crate::GameState);
impl<'a> ReplayOrigin<'a> {
    pub(crate) fn new(state: &'a crate::GameState) -> Result<Self, crate::SimulationError> {
        use uoc_domain::{ActionActor, GameAction, PhaseKind};
        // bootstrap.rs consumes ordinal zero before any player commit.
        let initial = matches!(state.action_history(), [record]
            if record.ordinal() == 0 && record.actor() == &ActionActor::System
            && matches!((state.turn().phase_kind, record.action()),
                (PhaseKind::Deployment, GameAction::DeploymentStart)
                | (PhaseKind::Playing, GameAction::StartTurn { complete: false })));
        if state.revision() != 0 || state.turn().action_ordinal != 1 || !initial {
            return Err(crate::SimulationError::InvalidPhase);
        }
        Ok(Self(state))
    }
    pub fn rng(&self) -> &crate::DeterministicRandomState {
        self.0.rng()
    }
    pub fn turn(&self) -> &crate::TurnState {
        self.0.turn()
    }
    pub fn seats(&self) -> &[uoc_domain::FactionId] {
        self.0.turn_sequence()
    }
    pub fn fog(
        &self,
    ) -> [&std::collections::BTreeMap<
        uoc_domain::FactionId,
        std::collections::BTreeSet<uoc_domain::HexId>,
    >; 3] {
        let fog = self.0.visibility();
        [&fog.hidden_hexes, &fog.intel_markers, &fog.intel_positions]
    }
}
