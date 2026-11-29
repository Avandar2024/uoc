//! `FutureState` in the decompiled AI is a derived overlay over `GameData` or a parent.
//! It models owned entity changes, path occupancy, bridge assumptions, truck use and
//! committed-to-plan actions; it is not a second complete authoritative simulation.
use crate::error::{PlanningError, PlanningResult};
use std::collections::{BTreeMap, BTreeSet};
use uoc_domain::{GameAction, HexEdge, HexId, HqId, UnitId};
use uoc_observation::OwnUnitView;

/// Hypothesis types cannot contain hidden authoritative enemy units.
#[derive(Clone, Debug)]
pub enum Hypothesis {
    OwnUnitAt { unit: UnitId, at: HexId },
    OwnHeadquartersAt { hq: HqId, at: HexId },
    BridgeDestroyed { bridge: HexEdge },
    TruckChange { hub: HexId, delta: i32 },
    OwnControlAssumed { hex: HexId },
}
#[derive(Clone, Debug, Default)]
pub struct FutureOverlay {
    own_units: BTreeMap<UnitId, Option<OwnUnitView>>,
    hq_positions: BTreeMap<HqId, Option<HexId>>,
    overrun_positions: BTreeSet<HexId>,
    destroyed_bridges: BTreeSet<HexEdge>,
    non_movable: BTreeSet<UnitId>,
    truck_adjustments: BTreeMap<HexId, i32>,
    proposals: Vec<GameAction>,
    hypotheses: Vec<Hypothesis>,
}
impl FutureOverlay {
    /// Cheap conceptual branch; actual copy-on-write / undo is a later optimization.
    pub fn fork(&self) -> Self {
        self.clone()
    }
    pub fn reserved_units(&self) -> &BTreeSet<UnitId> {
        &self.non_movable
    }
    pub fn proposed_actions(&self) -> &[GameAction] {
        &self.proposals
    }
    pub fn hypotheses(&self) -> &[Hypothesis] {
        &self.hypotheses
    }
    /// Should validate ownership, current visibility and the action's predicted effect.
    /// Until that policy exists, never accept arbitrary hypotheses as valid game facts.
    pub fn apply_hypothesis(&mut self, _hypothesis: Hypothesis) -> PlanningResult<()> {
        Err(PlanningError::NotImplemented(
            "FutureState.apply_hypothesis",
        ))
    }
}
