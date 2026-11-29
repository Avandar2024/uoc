#[cfg(test)]
mod tests {
    use crate::{RuleRejection, SimulationError};
    use std::error::Error as _;
    #[test]
    fn source_chain_preserves_rejection() {
        let error: SimulationError = RuleRejection::IllegalRoute.into();
        assert!(error.source().is_some());
        assert!(matches!(
            error,
            SimulationError::Rejected(RuleRejection::IllegalRoute)
        ));
    }
}
