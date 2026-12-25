//! The ECS-facing snapshot is sanitized, owned and explicitly replaceable.
//! This is *not* an authority capability. Only the runtime can acquire truth.
use crate::ProjectionError;
use bevy::prelude::Resource;
use std::collections::BTreeSet;
use uoc_domain::{FactionId, HexId, UnitId};
use uoc_observation::{ObservationUpdate, OrderedObservation, PlayerObservation};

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
    current: Option<OrderedObservation>,
    pub(crate) update: Option<ObservationUpdate>,
    epoch: u64,
    generation: u64,
    mask_generation: u64,
}
impl VisibleFrame {
    pub(crate) fn current(&self) -> Option<&PlayerObservation> {
        self.current.as_ref().map(OrderedObservation::view)
    }

    /// Rendering and UI should consume this narrow view rather than PlayerObservation.
    pub fn scope(&self) -> Option<VisibleScope<'_>> {
        self.current().map(|observation| VisibleScope {
            viewer: observation.viewer(),
            revision: observation.revision(),
            visible_hexes: observation.visible_hexes(),
        })
    }
    /// Resolve an owned unit only when its position is visible in this frame.
    pub fn visible_own_unit_hex(&self, unit: UnitId) -> Option<HexId> {
        let view = self.current()?;
        view.own_units()
            .iter()
            .find(|row| row.id == unit)?
            .at
            .filter(|hex| view.visible_hexes().contains(hex))
    }

    /// Changes across clears and resynchronization, even for identical viewer/revision pairs.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    /// Changes only when terrain exposure may have changed.
    pub fn mask_generation(&self) -> u64 {
        self.mask_generation
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Reject out-of-order revisions and accidental faction switches.
    /// Changing viewer requires explicitly clearing the old frame first.
    pub fn accept(&mut self, next: PlayerObservation) -> Result<bool, ProjectionError> {
        let next =
            OrderedObservation::new(next).map_err(|_| ProjectionError::EntityMappingInvariant)?;
        let mut update = None;
        if let Some(previous) = &self.current {
            let old = previous.view();
            let next_view = next.view();
            if old.viewer() != next_view.viewer() {
                return Err(ProjectionError::ViewerChanged);
            }
            if next_view.revision() < old.revision() {
                return Err(ProjectionError::StaleFrame {
                    incoming: next_view.revision(),
                    current: old.revision(),
                });
            }
            if old == next_view {
                return Ok(false);
            }
            if next_view.revision() == old.revision() {
                return Err(ProjectionError::SameRevisionChanged);
            }
            if old.revision().checked_add(1) == Some(next_view.revision()) {
                update = Some(
                    previous
                        .update_to(&next)
                        .map_err(|_| ProjectionError::EntityMappingInvariant)?,
                );
            } else {
                // A complete snapshot can recover a gap, but cannot imply a movement path.
                self.epoch = self.epoch.wrapping_add(1);
            }
        }
        if update
            .as_ref()
            .is_none_or(|u| !u.concealed_hexes.is_empty() || !u.upserts.visible_hexes.is_empty())
        {
            self.mask_generation = self.mask_generation.wrapping_add(1);
        }
        self.update = update;
        self.current = Some(next);
        self.generation = self.generation.wrapping_add(1);
        Ok(true)
    }

    /// Fail closed: hide all projected objects if a new observation cannot be published.
    pub fn clear(&mut self) {
        self.update = None;
        if self.current.take().is_some() {
            self.mask_generation = self.mask_generation.wrapping_add(1);
            self.epoch = self.epoch.wrapping_add(1);
            self.generation = self.generation.wrapping_add(1);
        }
    }

    pub fn viewer(&self) -> Option<FactionId> {
        self.current().map(PlayerObservation::viewer)
    }
}
