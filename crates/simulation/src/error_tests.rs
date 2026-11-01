#[cfg(test)]
mod tests {
    use std::error::Error as _;
    use crate::{SimulationError, RuleRejection};
    #[test]
    fn source_chain_preserves_rejection() {
        let error: SimulationError = RuleRejection::IllegalRoute.into();
        assert!(error.source().is_some());
        assert!(matches!(error, SimulationError::Rejected(RuleRejection::IllegalRoute)));
    }
}
