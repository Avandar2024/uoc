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
