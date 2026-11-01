#![forbid(unsafe_code)]
//! Stable identifiers and game commands. This crate knows no engine or rules.
pub mod error;
pub use error::*;
pub mod ids;
pub mod actions;
pub mod action_payloads;
pub mod action_catalog;
pub mod events;
pub use actions::*;
pub use action_payloads::*;
pub use action_catalog::*;
pub use events::*;
pub use ids::*;
