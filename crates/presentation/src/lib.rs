#![forbid(unsafe_code)]
//! Unprivileged ECS adapter: no dependency on simulation, no mutation of game rules.
//! Public messages are NOT a security boundary against arbitrary in-process plugins.
pub mod error;
pub mod frame;
pub mod ports;
pub mod projection;
use bevy::prelude::*;
pub use error::*;
pub use frame::*;
pub use ports::*;
pub use projection::{
    InspectedObject, PresentationCue, ProjectedObject, ProjectionReset, ViewDetails, VisibleHex,
    VisibleKey,
};

/// The complete bridge pipeline. Cross-crate systems bind to these ordered sets,
/// not to incidental insertion order or arbitrary `Update` systems.
#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone, Copy)]
pub enum BridgeStage {
    CollectInput,
    Commit,
    PublishObservation,
    Project,
    Animate,
}

pub struct PresentationPlugin;
impl Plugin for PresentationPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ActionRequest>()
            .add_message::<ActionOutcome>()
            .add_message::<RouteRequest>()
            .add_message::<RouteOutcome>()
            .add_message::<ViewAvailability>()
            .init_resource::<VisibleFrame>()
            .configure_sets(
                Update,
                (
                    BridgeStage::CollectInput,
                    BridgeStage::Commit,
                    BridgeStage::PublishObservation,
                    BridgeStage::Project,
                    BridgeStage::Animate,
                )
                    .chain(),
            );
        projection::install(app);
    }
}

/// ```compile_fail
/// use uoc_presentation::Authority; // private resource in uoc-runtime
/// ```
pub fn no_authority_in_view_layer() {}
