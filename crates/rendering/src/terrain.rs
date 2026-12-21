//! Chunk-based terrain contract. No per-hex draw call assumption and no fake mesh.
//! A partially visible chunk cannot be rendered wholesale without a real fog mask.
pub use crate::error::TerrainError;
use bevy::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use uoc_domain::HexId;
use uoc_numerics::field::HeightField;
use uoc_presentation::VisibleFrame;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TerrainChunkId(pub u32);

#[derive(Clone, Debug, Default)]
pub struct TerrainChunkManifest {
    pub chunks: BTreeMap<TerrainChunkId, BTreeSet<HexId>>,
}

/// Conservative for now: an entirely visible chunk can be shown; partial chunks
/// require a genuine mask-aware mesh/material. Never expose hidden cells by default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChunkExposure {
    Hidden,
    FullyVisible,
    NeedsMask,
}
impl TerrainChunkManifest {
    pub fn exposure(&self, chunk: TerrainChunkId, visible: &BTreeSet<HexId>) -> ChunkExposure {
        let Some(cells) = self.chunks.get(&chunk) else {
            return ChunkExposure::Hidden;
        };
        if cells.is_empty() || cells.is_disjoint(visible) {
            return ChunkExposure::Hidden;
        }
        if cells.is_subset(visible) {
            ChunkExposure::FullyVisible
        } else {
            ChunkExposure::NeedsMask
        }
    }
}

/// Approved terrain metadata, not live simulation terrain ownership or hidden intel.
#[derive(Resource, Default)]
pub struct TerrainRenderManifest(pub TerrainChunkManifest);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerrainChunkView(pub TerrainChunkId);

/// Mesh-building is deliberately separate from simulation and deferred until the
/// map-to-world axis, legacy asset format and normals are verified.
pub trait TerrainMeshBuilder: Send + Sync {
    fn build(&self, heights: &HeightField) -> Result<Mesh, TerrainError>;
}

/// Only fail-closed visibility policy. Does not create any terrain geometry.
pub(crate) fn synchronize_chunk_visibility(
    manifest: Res<TerrainRenderManifest>,
    view: Res<VisibleFrame>,
    mut last_mask: Local<Option<u64>>,
    mut chunks: Query<(Ref<TerrainChunkView>, &mut Visibility)>,
) {
    let visible = view.scope().map(|scope| scope.visible_hexes());
    let refresh_all =
        manifest.is_changed() || view.is_added() || *last_mask != Some(view.mask_generation());
    *last_mask = Some(view.mask_generation());
    for (chunk, mut visibility) in &mut chunks {
        if !refresh_all && !chunk.is_changed() && !visibility.is_changed() {
            continue;
        }
        let exposure = visible
            .map(|visible| manifest.0.exposure(chunk.0, visible))
            .unwrap_or(ChunkExposure::Hidden);
        visibility.set_if_neq(if exposure == ChunkExposure::FullyVisible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_visibility_never_exposes_entire_chunk() {
        let mut manifest = TerrainChunkManifest::default();
        manifest.chunks.insert(
            TerrainChunkId(1),
            [HexId(1), HexId(2)].into_iter().collect(),
        );
        assert_eq!(
            manifest.exposure(TerrainChunkId(1), &[HexId(1)].into_iter().collect()),
            ChunkExposure::NeedsMask
        );
        assert_eq!(
            manifest.exposure(
                TerrainChunkId(1),
                &[HexId(1), HexId(2)].into_iter().collect()
            ),
            ChunkExposure::FullyVisible
        );
        assert_eq!(
            manifest.exposure(TerrainChunkId(1), &BTreeSet::new()),
            ChunkExposure::Hidden
        );
    }
}
