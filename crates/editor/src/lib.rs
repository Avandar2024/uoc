#![forbid(unsafe_code)]
//! Authoring data is a ScenarioDefinition/Variant, not a mutable live battle session.
pub mod error;
use bevy::prelude::*;
pub use error::*;
pub struct EditorPlugin;
impl Plugin for EditorPlugin {
    fn build(&self, _app: &mut App) {
        // TODO: editable terrain/ownership/scenario variants with validation and export.
    }
}
