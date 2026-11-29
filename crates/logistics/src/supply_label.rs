//! Source-derived supply-route label arithmetic, independent of route search.
//! See `state/game/decompiled_router_supply.py:96-116` and
//! `state/decompiled_constants.py:21`. Cost selection and topology are separate.

use crate::LogisticsError;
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
        let spent = match step.movement {
            SupplyMovementCost::Points(MovementPoints(cost)) => cost,
            SupplyMovementCost::ExhaustA | SupplyMovementCost::ExhaustA3 => {
                if self.remaining.0 < 3 {
                    return Ok(None);
                }
                self.remaining.0
            }
        };
        if spent > self.remaining.0 {
            return Ok(None);
        }
        let distance = self
            .distance
            .checked_add(spent)
            .ok_or(LogisticsError::SupplyLabelOverflow)?;
        let route_length = self
            .route_length
            .checked_add(1)
            .ok_or(LogisticsError::SupplyLabelOverflow)?;
        Ok(Some(Self {
            remaining: MovementPoints(self.remaining.0 - spent),
            disruption: Disruption(self.disruption.0.saturating_add(step.disruption.0).min(100)),
            distance,
            route_length,
        }))
    }

    /// Partial dominance, not a lexicographic total order.
    pub fn dominates_or_equals(self, other: Self) -> bool {
        self.remaining.0 >= other.remaining.0 && self.disruption.0 <= other.disruption.0
    }

    /// Conservative dominance for field projection: keep candidates that may
    /// win the distance tie-break, including after disruption reaches its cap.
    pub fn dominates_for_field(self, other: Self) -> bool {
        self.dominates_or_equals(other) && self.distance >= other.distance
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
