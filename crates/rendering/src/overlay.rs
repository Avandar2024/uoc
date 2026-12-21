//! Visibility-scoped map overlay contracts (selection, routes, supply, fronts).
//! There is no renderer implementation until map projection and overlay styles
//! are confirmed. These APIs do NOT compute reachability or other game rules.
use bevy::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;
use uoc_domain::{FactionId, HexId};
use uoc_presentation::VisibleFrame;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OverlayLayer {
    Selection,
    MovementPreview,
    AttackPreview,
    SupplyPreview,
    FrontlinePreview,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum OverlayError {
    #[error("overlay contains a hex outside the current visible observation")]
    HexNotVisible,
    #[error("overlay revision does not match current view")]
    StaleObservation,
    #[error("no visible frame is available")]
    VisibilityUnavailable,
}

#[derive(Resource, Default)]
pub struct OverlayRegistry {
    epoch: u64,
    revision: Option<u64>,
    viewer: Option<FactionId>,
    overlays: BTreeMap<OverlayLayer, BTreeSet<HexId>>,
}
impl OverlayRegistry {
    pub fn set(
        &mut self,
        frame: &VisibleFrame,
        layer: OverlayLayer,
        cells: impl IntoIterator<Item = HexId>,
    ) -> Result<(), OverlayError> {
        let Some(scope) = frame.scope() else {
            self.clear(); // fail closed if visibility is unavailable
            return Err(OverlayError::VisibilityUnavailable);
        };
        if self.revision.is_some()
            && (self.epoch != frame.epoch()
                || self.revision != Some(scope.revision())
                || self.viewer != Some(scope.viewer()))
        {
            self.clear();
        }
        let candidate: BTreeSet<_> = cells.into_iter().collect();
        if !candidate.is_subset(scope.visible_hexes()) {
            return Err(OverlayError::HexNotVisible);
        }
        self.epoch = frame.epoch();
        self.revision = Some(scope.revision());
        self.viewer = Some(scope.viewer());
        self.overlays.insert(layer, candidate);
        Ok(())
    }
    pub fn cells(&self, layer: OverlayLayer) -> Option<&BTreeSet<HexId>> {
        self.overlays.get(&layer)
    }
    pub fn clear(&mut self) {
        self.overlays.clear();
        self.revision = None;
        self.viewer = None;
    }
}

pub(crate) fn prune_stale_overlays(
    frame: Res<VisibleFrame>,
    mut overlays: ResMut<OverlayRegistry>,
) {
    if overlays.epoch != frame.epoch()
        || frame
            .scope()
            .map(|scope| (scope.viewer(), scope.revision()))
            != overlays.viewer.zip(overlays.revision)
    {
        overlays.clear();
        overlays.epoch = frame.epoch();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_frame_rejects_overlay_and_clears_old_scope() {
        let mut overlays = OverlayRegistry::default();
        let frame = VisibleFrame::default();
        assert_eq!(
            overlays.set(&frame, OverlayLayer::Selection, [HexId(1)]),
            Err(OverlayError::VisibilityUnavailable)
        );
        assert!(overlays.cells(OverlayLayer::Selection).is_none());
    }
}
