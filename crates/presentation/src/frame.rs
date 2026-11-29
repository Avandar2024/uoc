//! The ECS-facing snapshot is sanitized, owned and explicitly replaceable.
//! This is *not* an authority capability. Only the runtime can acquire truth.
use crate::ProjectionError;
use bevy::prelude::Resource;
use std::collections::BTreeSet;
use uoc_domain::{FactionId, HexId};
use uoc_observation::PlayerObservation;

/// Read-only render-facing scope. Carries only fog-approved geometry metadata,
/// never a full observation or an authoritative simulation capability.
#[derive(Clone, Copy, Debug)]
pub struct VisibleScope<'a> {
    viewer: FactionId,
    revision: u64,
    visible_hexes: &'a BTreeSet<HexId>,
}
impl<'a> VisibleScope<'a> {
    pub fn viewer(self) -> FactionId {
        self.viewer
    }
    pub fn revision(self) -> u64 {
        self.revision
    }
    pub fn visible_hexes(self) -> &'a BTreeSet<HexId> {
        self.visible_hexes
    }
}

#[derive(Resource, Default)]
pub struct VisibleFrame {
    current: Option<PlayerObservation>,
    generation: u64,
}
impl VisibleFrame {
    pub(crate) fn current(&self) -> Option<&PlayerObservation> {
        self.current.as_ref()
    }

    /// Rendering and UI should consume this narrow view rather than PlayerObservation.
    pub fn scope(&self) -> Option<VisibleScope<'_>> {
        self.current.as_ref().map(|observation| VisibleScope {
            viewer: observation.viewer(),
            revision: observation.revision(),
            visible_hexes: observation.visible_hexes(),
        })
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Reject out-of-order revisions and accidental faction switches.
    /// Changing viewer requires explicitly clearing the old frame first.
    pub fn accept(&mut self, next: PlayerObservation) -> Result<bool, ProjectionError> {
        if let Some(old) = &self.current {
            if old.viewer() != next.viewer() {
                return Err(ProjectionError::ViewerChanged);
            }
            if next.revision() < old.revision() {
                return Err(ProjectionError::StaleFrame {
                    incoming: next.revision(),
                    current: old.revision(),
                });
            }
            if old == &next {
                return Ok(false);
            }
            if next.revision() == old.revision() {
                return Err(ProjectionError::SameRevisionChanged);
            }
        }
        // Check the visible collection before publication: malformed snapshots must
        // never be installed, even temporarily.
        crate::projection::collect(&next)?;
        self.current = Some(next);
        self.generation = self.generation.wrapping_add(1);
        Ok(true)
    }

    /// Fail closed: hide all projected objects if a new observation cannot be published.
    pub fn clear(&mut self) {
        if self.current.take().is_some() {
            self.generation = self.generation.wrapping_add(1);
        }
    }

    pub fn viewer(&self) -> Option<FactionId> {
        self.current.as_ref().map(PlayerObservation::viewer)
    }
}
