//! Untrusted UI errors: no access to privileged simulation errors.
use thiserror::Error;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum InterfaceError {
    #[error("selection is invalid")]
    InvalidSelection,
    #[error("requested action is unavailable in this UI state")]
    ActionUnavailable,
    #[error("visible game state has not arrived")]
    MissingVisibleFrame,
    #[error("interface feature is not implemented")]
    NotImplemented,
}
pub type InterfaceResult<T> = Result<T, InterfaceError>;
