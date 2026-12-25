#![forbid(unsafe_code)]
//! ECS-only renderer. The only game-related inputs are sanitized presentation
//! components, `VisibleFrame`, and approved static rendering metadata.
//! GPU materials/meshes are shared asset handles; core simulation is never imported.
pub mod animation;
pub mod campaign;
mod colorgrade;
pub mod art;
pub mod figures;
pub mod preview_board;
pub mod relief;
pub mod scene;
pub mod scenery;
pub mod diagnostic;
pub mod error;
pub mod layout;
pub mod overlay;
pub mod terrain;
pub mod texture;
pub mod visuals;
pub use animation::{VisualCue, VisualCueQueue};
use bevy::prelude::*;
pub use diagnostic::DiagnosticRenderingPlugin;
pub use error::*;
pub use layout::RenderSpatialLayout;
pub use overlay::{OverlayError, OverlayLayer, OverlayRegistry};
use uoc_presentation::BridgeStage;
pub use visuals::{RenderBound, RenderPose, VisualAssetCatalog, VisualKind};

/// Explicit ordering: projection's deferred spawns must be visible before binding.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RenderStage {
    AttachPose,
    BindMesh,
    Position,
    Visibility,
    Overlays,
    CollectCues,
}

pub struct RenderingPlugin;
impl Plugin for RenderingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RenderSpatialLayout>()
            .init_resource::<terrain::TerrainRenderManifest>()
            .init_resource::<VisualCueQueue>()
            .add_observer(animation::reset_cues)
            .init_resource::<OverlayRegistry>()
            .configure_sets(
                Update,
                (
                    RenderStage::AttachPose,
                    RenderStage::BindMesh,
                    RenderStage::Position,
                    RenderStage::Visibility,
                    RenderStage::Overlays,
                    RenderStage::CollectCues,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                visuals::attach_poses
                    .in_set(BridgeStage::Animate)
                    .in_set(RenderStage::AttachPose),
            )
            .add_systems(
                Update,
                visuals::attach_meshes
                    .in_set(BridgeStage::Animate)
                    .in_set(RenderStage::BindMesh),
            )
            .add_systems(
                Update,
                visuals::synchronize_poses
                    .in_set(BridgeStage::Animate)
                    .in_set(RenderStage::Position),
            )
            .add_systems(
                Update,
                terrain::synchronize_chunk_visibility
                    .in_set(BridgeStage::Animate)
                    .in_set(RenderStage::Visibility),
            )
            .add_systems(
                Update,
                overlay::prune_stale_overlays
                    .in_set(BridgeStage::Animate)
                    .in_set(RenderStage::Overlays),
            )
            .add_systems(
                Update,
                animation::collect_projection_cues
                    .in_set(BridgeStage::Animate)
                    .in_set(RenderStage::CollectCues),
            );
    }
}
