//! Source-derived supply-route label arithmetic, independent of route search.
//! See `state/game/decompiled_router_supply.py:96-116` and
//! `state/decompiled_constants.py:21`. Cost selection and topology are separate.

use crate::LogisticsError;
use uoc_kernel::supply::{self as arithmetic, AdvanceOutcome, LabelValues, PathStepCheck};
use uoc_numerics::scalar::{Disruption, MovementPoints};

/// Special terminal edges retain separate names even though both require three
/// points in the examined source. An impassable edge is represented by callers
/// not supplying a step at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupplyMovementCost {
    Points(MovementPoints),
    ExhaustA,
    ExhaustA3,
}

impl SupplyMovementCost {
    pub fn points(value: u32) -> Self {
        Self::Points(MovementPoints(value))
    }
}

/// Extend a railway label once the caller has resolved that the edge is traversable.
#[inline]
pub fn advance_rail_label(
    disruption: u32,
    distance: u32,
    edge_cost: u32,
) -> Result<(u32, u32), LogisticsError> {
    arithmetic::advance_rail(disruption, distance, edge_cost)
        .ok_or(LogisticsError::SupplyLabelOverflow)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupplyStep {
    pub movement: SupplyMovementCost,
    pub disruption: Disruption,
}

impl SupplyStep {
    pub fn new(movement: SupplyMovementCost, disruption: u32) -> Self {
        Self {
            movement,
            disruption: Disruption(disruption),
        }
    }

    fn point_cost(self) -> Option<u32> {
        match self.movement {
            SupplyMovementCost::Points(MovementPoints(points)) => Some(points),
            SupplyMovementCost::ExhaustA | SupplyMovementCost::ExhaustA3 => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupplyLabel {
    pub remaining: MovementPoints,
    pub disruption: Disruption,
    pub distance: u32,
    pub route_length: u32,
}

impl SupplyLabel {
    /// Start a new label with zero travelled distance and route length.
    pub fn start(remaining: u32, disruption: u32) -> Self {
        Self {
            remaining: MovementPoints(remaining),
            disruption: Disruption(disruption),
            distance: 0,
            route_length: 0,
        }
    }
    /// `None` means insufficient movement; errors mean the bounded Rust
    /// representation cannot hold a result. Neither mutates the input.
    pub fn advance(self, step: SupplyStep) -> Result<Option<Self>, LogisticsError> {
        match arithmetic::advance(self.values(), step.point_cost(), step.disruption.0) {
            AdvanceOutcome::InsufficientMovement => Ok(None),
            AdvanceOutcome::Overflow => Err(LogisticsError::SupplyLabelOverflow),
            AdvanceOutcome::Advanced(output) => Ok(Some(Self {
                remaining: MovementPoints(output.remaining),
                disruption: Disruption(output.disruption),
                distance: output.distance,
                route_length: output.route_length,
            })),
        }
    }

    pub(super) fn check_path_step(
        self,
        step: SupplyStep,
        claimed: Self,
    ) -> Result<bool, LogisticsError> {
        match arithmetic::check_path_step(
            self.values(),
            step.point_cost(),
            step.disruption.0,
            claimed.values(),
        ) {
            PathStepCheck::Accepted => Ok(true),
            PathStepCheck::Rejected => Ok(false),
            PathStepCheck::Overflow => Err(LogisticsError::SupplyLabelOverflow),
        }
    }

    pub(super) fn prefers_certified_field(self, other: Self) -> bool {
        arithmetic::certified_field_prefers(self.values(), other.values())
    }

    /// Partial dominance, not a lexicographic total order.
    pub fn dominates_or_equals(self, other: Self) -> bool {
        arithmetic::dominates_movement_and_disruption(self.values(), other.values())
    }

    /// Conservative dominance for field projection: keep candidates that may
    /// win the distance tie-break, including after disruption reaches its cap.
    pub fn dominates_for_field(self, other: Self) -> bool {
        arithmetic::dominates_for_field(self.values(), other.values())
    }

    fn values(self) -> LabelValues {
        LabelValues {
            remaining: self.remaining.0,
            disruption: self.disruption.0,
            distance: self.distance,
            route_length: self.route_length,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(remaining: u32, disruption: u32) -> SupplyLabel {
        SupplyLabel {
            remaining: MovementPoints(remaining),
            disruption: Disruption(disruption),
            distance: 2,
            route_length: 1,
        }
    }

    #[test]
    fn ordinary_steps_consume_budget_and_cap_disruption() {
        let step = SupplyStep {
            movement: SupplyMovementCost::Points(MovementPoints(2)),
            disruption: Disruption(30),
        };
        assert_eq!(
            label(5, 80).advance(step).unwrap(),
            Some(SupplyLabel {
                remaining: MovementPoints(3),
                disruption: Disruption(100),
                distance: 4,
                route_length: 2,
            })
        );
        assert_eq!(label(1, 0).advance(step).unwrap(), None);
    }

    #[test]
    fn special_edges_require_three_and_consume_all_remaining_points() {
        for movement in [SupplyMovementCost::ExhaustA, SupplyMovementCost::ExhaustA3] {
            let step = SupplyStep {
                movement,
                disruption: Disruption(4),
            };
            assert_eq!(label(2, 1).advance(step).unwrap(), None);
            assert_eq!(
                label(5, 1).advance(step).unwrap(),
                Some(SupplyLabel {
                    remaining: MovementPoints(0),
                    disruption: Disruption(5),
                    distance: 7,
                    route_length: 2,
                })
            );
            assert_eq!(
                label(3, 1).advance(step).unwrap().unwrap().remaining,
                MovementPoints(0)
            );
        }
    }

    #[test]
    fn dominance_is_partial_and_overflow_is_reported() {
        assert!(label(5, 2).dominates_or_equals(label(4, 3)));
        assert!(!label(5, 4).dominates_or_equals(label(4, 3)));
        assert!(!label(4, 3).dominates_or_equals(label(5, 4)));
        let mut farther = label(4, 2);
        farther.distance = 9;
        assert!(label(5, 2).dominates_or_equals(farther));
        assert!(!label(5, 2).dominates_for_field(farther));
        let mut input = label(5, 1);
        input.distance = u32::MAX;
        let step = SupplyStep {
            movement: SupplyMovementCost::Points(MovementPoints(1)),
            disruption: Disruption(0),
        };
        assert_eq!(
            input.advance(step),
            Err(LogisticsError::SupplyLabelOverflow)
        );
        input.distance = 0;
        input.route_length = u32::MAX;
        assert_eq!(
            input.advance(step),
            Err(LogisticsError::SupplyLabelOverflow)
        );
    }
}
