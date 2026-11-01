#[cfg(test)]
mod tests {
    use std::{error::Error as _, io, path::PathBuf};
    use crate::ScenarioImportError;
    #[test]
    fn io_error_keeps_source() {
        let error = ScenarioImportError::Io {
            path: PathBuf::from("example.scenario"),
            source: io::Error::from(io::ErrorKind::NotFound),
        };
        assert!(error.source().is_some());
    }
}
