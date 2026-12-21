#![forbid(unsafe_code)]
//! The ONLY view model allowed to cross into AI/UI crates.
//! Never import `uoc-simulation` here. This type is intentionally NOT a GameState wrapper.
pub mod error;
mod update;
pub use error::*;
use std::collections::BTreeSet;
use uoc_domain::{FactionId, HexId, HqId, ObjectiveId, UnitId};
pub use update::{ObservationUpdate, OrderedObservation};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnUnitView {
    pub id: UnitId,
    pub at: Option<HexId>,
    pub active_steps: i32,
    pub suppressed_steps: i32,
    pub supply_level: i32,
    pub move_points: i32,
    pub action_points: i32,
}

/// Enemy contact deliberately lacks hidden internals, e.g. supply, orders, action points.
/// Future source evidence may justify explicit visible fields; never expose UnitState.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnemyContact {
    pub id: UnitId,
    pub last_seen_at: HexId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisibleHq {
    pub id: HqId,
    pub at: Option<HexId>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisibleObjective {
    pub id: ObjectiveId,
    pub at: Option<HexId>,
}

/// A sanitized, owned snapshot. No `&GameState`, mutable world handle, or hidden enemy fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerObservation {
    viewer: FactionId,
    state_revision: u64,
    visible_hexes: BTreeSet<HexId>,
    own_units: Vec<OwnUnitView>,
    enemy_contacts: Vec<EnemyContact>,
    visible_hqs: Vec<VisibleHq>,
    visible_objectives: Vec<VisibleObjective>,
    intel_markers: BTreeSet<HexId>,
}

/// This constructor accepts *already filtered* data. The authoritative fog policy belongs
/// only to `uoc-simulation`. Visibility correctness additionally requires runtime tests.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VisibleParts {
    pub visible_hexes: BTreeSet<HexId>,
    pub own_units: Vec<OwnUnitView>,
    pub enemy_contacts: Vec<EnemyContact>,
    pub visible_hqs: Vec<VisibleHq>,
    pub visible_objectives: Vec<VisibleObjective>,
    pub intel_markers: BTreeSet<HexId>,
}
impl PlayerObservation {
    pub fn from_filtered_parts(viewer: FactionId, revision: u64, parts: VisibleParts) -> Self {
        Self {
            viewer,
            state_revision: revision,
            visible_hexes: parts.visible_hexes,
            own_units: parts.own_units,
            enemy_contacts: parts.enemy_contacts,
            visible_hqs: parts.visible_hqs,
            visible_objectives: parts.visible_objectives,
            intel_markers: parts.intel_markers,
        }
    }
    pub fn viewer(&self) -> FactionId {
        self.viewer
    }
    pub fn revision(&self) -> u64 {
        self.state_revision
    }
    pub fn visible_hexes(&self) -> &BTreeSet<HexId> {
        &self.visible_hexes
    }
    pub fn own_units(&self) -> &[OwnUnitView] {
        &self.own_units
    }
    pub fn enemy_contacts(&self) -> &[EnemyContact] {
        &self.enemy_contacts
    }
    pub fn visible_hqs(&self) -> &[VisibleHq] {
        &self.visible_hqs
    }
    pub fn visible_objectives(&self) -> &[VisibleObjective] {
        &self.visible_objectives
    }
    pub fn intel_markers(&self) -> &BTreeSet<HexId> {
        &self.intel_markers
    }
}

/// Only a filtered view is accepted by the planning interface. A full `GameState`
/// cannot be substituted for this type.
/// ```compile_fail
/// use uoc_observation::PlayerObservation;
/// fn plan(_: &PlayerObservation) {}
/// let game_state: uoc_simulation::GameState = todo!();
/// plan(&game_state);
/// ```
pub fn observation_api_boundary(_view: &PlayerObservation) {}
