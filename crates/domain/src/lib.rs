#![forbid(unsafe_code)]
//! Stable identifiers and game commands. This crate knows no engine or rules.
mod counters;
pub use counters::{
    MAX_ENTRENCHMENT, MAX_HQ_BRANCH_LEVEL, SupplyLevel, UnitExperience, full_branch_level,
};
pub mod error;
pub use error::*;
pub mod action_catalog;
pub mod action_payloads;
pub mod actions;
pub mod events;
pub mod ids;
pub use action_catalog::*;
pub use action_payloads::*;
pub use actions::*;
pub use events::*;
pub use ids::*;

/// Static display categories from the selected terrain catalog.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum BoardTerrain {
    Sea,
    Open,
    Forest,
    Hills,
    Mountain,
    City,
    Marsh,
    Desert,
    Tundra,
    Bocage,
}
