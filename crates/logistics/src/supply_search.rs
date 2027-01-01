//! Bounded, caller-configured multi-label traversal of the typed CSR topology.
//!
//! This does not determine game supply sources, terrain costs, ownership or
//! visibility. Callers must provide those inputs and a deterministic policy.

use std::collections::{BTreeMap, VecDeque};
use uoc_domain::{HexEdge, HexId};
use uoc_spatial::topology::CsrTopology;

use crate::LogisticsError;
use crate::supply_frontier::{InsertOutcome, SupplyFrontier};
use crate::supply_label::{SupplyLabel, SupplyStep};
use uoc_kernel::supply::{field_rank_prefers, field_reach};
use uoc_numerics::scalar::{Disruption, MovementPoints};

/// `Ok(None)` means impassable; an error stops the search rather than returning
/// a partial result. Policies must be deterministic for fixed inputs.
pub trait SupplyStepPolicy {
    fn step(
        &self,
        from: HexId,
        to: HexId,
        edge: HexEdge,
    ) -> Result<Option<SupplyStep>, LogisticsError>;
}

/// Explicit destination-cost policy for callers that have already resolved all
/// relevant rules. `None` means deliberately blocked; an absent entry is an
/// error. It does not calculate weather, ownership, roads, rivers or bridges.
#[derive(Clone, Debug, Default)]
pub struct DestinationSupplyPolicy {
    costs: BTreeMap<HexId, Option<SupplyStep>>,
}

impl DestinationSupplyPolicy {
    pub fn new(costs: BTreeMap<HexId, Option<SupplyStep>>) -> Self {
        Self { costs }
    }
}

impl SupplyStepPolicy for DestinationSupplyPolicy {
    fn step(
        &self,
        _from: HexId,
        to: HexId,
        _edge: HexEdge,
    ) -> Result<Option<SupplyStep>, LogisticsError> {
        self.costs
            .get(&to)
            .copied()
            .ok_or(LogisticsError::InvalidNetwork {
                reason: "destination supply cost is missing",
            })
    }
}

/// Check a proposed path from a trusted seed to the requested goal.
///
/// Each hop supplies its destination and resulting label. The topology and
/// policy must describe the same inputs for which the witness is being checked.
/// Missing arcs, blocked steps and incorrect claims return false. Policy
/// failures and numerical overflow are propagated.
pub fn check_supply_path(
    topology: &CsrTopology,
    policy: &dyn SupplyStepPolicy,
    seed: (HexId, SupplyLabel),
    goal: HexId,
    hops: &[(HexId, SupplyLabel)],
) -> Result<bool, LogisticsError> {
    if !topology.contains(seed.0) || hops.last().map_or(seed.0, |hop| hop.0) != goal {
        return Ok(false);
    }
    let (mut from, mut before) = seed;
    for &(to, claimed) in hops {
        let Some(edge) = topology
            .neighbors(from)
            .and_then(|mut row| row.find_map(|(target, edge)| (target == to).then_some(edge)))
        else {
            return Ok(false);
        };
        let Some(step) = policy.step(from, to, edge)? else {
            return Ok(false);
        };
        if !before.check_path_step(step, claimed)? {
            return Ok(false);
        }
        from = to;
        before = claimed;
    }
    Ok(true)
}

/// A complete nondominated frontier or an error. Every popped candidate,
/// including dominated and terminal candidates, consumes one unit of budget.
/// Zero remaining movement is terminal as in `SupplyNode.is_end_position`.
/// Equal labels keep the first encountered; no path guarantees are made.
/// This generic search is not the authoritative game supply router.
pub fn search_supply_frontier(
    topology: &CsrTopology,
    seeds: &[(HexId, SupplyLabel)],
    policy: &dyn SupplyStepPolicy,
    max_candidates: usize,
) -> Result<SupplyFrontier, LogisticsError> {
    if seeds.iter().any(|(hex, _)| !topology.contains(*hex)) {
        return Err(LogisticsError::InvalidInput);
    }
    let mut pending: VecDeque<_> = seeds.iter().copied().collect();
    let mut frontier = SupplyFrontier::default();
    let mut remaining_budget = max_candidates;
    while let Some((hex, label)) = pending.pop_front() {
        if remaining_budget == 0 {
            return Err(LogisticsError::SupplySearchBudgetExceeded);
        }
        remaining_budget -= 1;
        if frontier.insert(hex, label) == InsertOutcome::Dominated || label.remaining.0 == 0 {
            continue;
        }
        let neighbors = topology
            .neighbors(hex)
            .ok_or(LogisticsError::InvalidNetwork {
                reason: "frontier position is not in topology",
            })?;
        for (next, edge) in neighbors {
            if let Some(step) = policy.step(hex, next, edge)?
                && let Some(next_label) = label.advance(step)?
            {
                pending.push_back((next, next_label));
            }
        }
    }
    Ok(frontier)
}

/// One selected label's output. An absent hex has no retained reachable label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupplyFieldValue {
    pub reach: MovementPoints,
    pub disruption: Disruption,
}

/// Convert the retained frontier into a field, choosing least disruption and
/// then greatest distance, as described by `router_supply.py:117-123`.
/// Selection only considers retained labels; dominance and equal-label order
/// affect ties. The result does not contain paths or claim game-rule validity.
pub fn supply_field_from_frontier(
    frontier: &SupplyFrontier,
) -> Result<BTreeMap<HexId, SupplyFieldValue>, LogisticsError> {
    let mut result = BTreeMap::new();
    for (hex, labels) in frontier.positions() {
        let best = labels
            .iter()
            .reduce(|current, candidate| {
                if field_rank_prefers(
                    (candidate.disruption.0, candidate.distance),
                    (current.disruption.0, current.distance),
                ) {
                    candidate
                } else {
                    current
                }
            })
            .ok_or(LogisticsError::InvalidNetwork {
                reason: "empty supply frontier entry",
            })?;
        let reach = field_reach(best.remaining.0).ok_or(LogisticsError::SupplyLabelOverflow)?;
        result.insert(
            hex,
            SupplyFieldValue {
                reach: MovementPoints(reach),
                disruption: best.disruption,
            },
        );
    }
    Ok(result)
}

/// Run the configured search and project its completed frontier into a field.
pub fn search_supply_field(
    topology: &CsrTopology,
    seeds: &[(HexId, SupplyLabel)],
    policy: &dyn SupplyStepPolicy,
    max_candidates: usize,
) -> Result<BTreeMap<HexId, SupplyFieldValue>, LogisticsError> {
    let frontier = search_supply_frontier(topology, seeds, policy, max_candidates)?;
    supply_field_from_frontier(&frontier)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::supply_label::SupplyMovementCost;
    use uoc_numerics::scalar::{Disruption, MovementPoints};

    struct Costs;
    impl SupplyStepPolicy for Costs {
        fn step(
            &self,
            from: HexId,
            to: HexId,
            _edge: HexEdge,
        ) -> Result<Option<SupplyStep>, LogisticsError> {
            let (cost, disruption) = match (from.0, to.0) {
                (1, 2) => (1, 6),
                (1, 3) => (2, 0),
                (2, 4) | (3, 4) => (1, 0),
                _ => return Ok(None),
            };
            Ok(Some(SupplyStep {
                movement: SupplyMovementCost::Points(MovementPoints(cost)),
                disruption: Disruption(disruption),
            }))
        }
    }

    fn graph() -> CsrTopology {
        let nodes = vec![HexId(1), HexId(2), HexId(3), HexId(4)];
        let edge = |a, b| HexEdge::new(HexId(a), HexId(b)).unwrap();
        CsrTopology::from_parts(
            nodes,
            vec![0, 2, 3, 4, 4],
            vec![
                (1, edge(1, 2)),
                (2, edge(1, 3)),
                (3, edge(2, 4)),
                (3, edge(3, 4)),
            ],
        )
        .unwrap()
    }

    fn start() -> SupplyLabel {
        SupplyLabel {
            remaining: MovementPoints(4),
            disruption: Disruption(0),
            distance: 0,
            route_length: 0,
        }
    }

    #[test]
    fn checks_directed_path_witness_and_every_claim() {
        let topology = graph();
        let seed = (HexId(1), start());
        let first = SupplyLabel {
            remaining: MovementPoints(3),
            disruption: Disruption(6),
            distance: 1,
            route_length: 1,
        };
        let last = SupplyLabel {
            remaining: MovementPoints(2),
            disruption: Disruption(6),
            distance: 2,
            route_length: 2,
        };
        let valid = [(HexId(2), first), (HexId(4), last)];
        assert_eq!(
            check_supply_path(&topology, &Costs, seed, HexId(4), &valid),
            Ok(true)
        );
        assert_eq!(
            check_supply_path(&topology, &Costs, seed, HexId(3), &valid),
            Ok(false)
        );
        assert_eq!(
            check_supply_path(&topology, &Costs, seed, HexId(1), &[]),
            Ok(true)
        );

        let forged_first = SupplyLabel {
            distance: 0,
            ..first
        };
        let forged = [(HexId(2), forged_first), (HexId(4), last)];
        assert_eq!(
            check_supply_path(&topology, &Costs, seed, HexId(4), &forged),
            Ok(false)
        );
        assert_eq!(
            check_supply_path(&topology, &Costs, (HexId(2), first), HexId(1), &[seed]),
            Ok(false)
        );
        let blocked = DestinationSupplyPolicy::new(BTreeMap::from([(HexId(2), None)]));
        assert_eq!(
            check_supply_path(&topology, &blocked, seed, HexId(2), &valid[..1]),
            Ok(false)
        );
    }

    #[test]
    fn path_witness_stops_at_zero_and_propagates_overflow() {
        let topology = graph();
        let seed = (HexId(1), SupplyLabel::start(0, 0));
        let zero_cost = DestinationSupplyPolicy::new(BTreeMap::from([(
            HexId(2),
            Some(SupplyStep::new(SupplyMovementCost::points(0), 0)),
        )]));
        let claimed = SupplyLabel {
            route_length: 1,
            ..seed.1
        };
        assert_eq!(
            check_supply_path(
                &topology,
                &zero_cost,
                seed,
                HexId(2),
                &[(HexId(2), claimed)]
            ),
            Ok(false)
        );

        let overflowing = (
            HexId(1),
            SupplyLabel {
                distance: u32::MAX,
                ..start()
            },
        );
        assert_eq!(
            check_supply_path(
                &topology,
                &Costs,
                overflowing,
                HexId(2),
                &[(HexId(2), claimed)]
            ),
            Err(LogisticsError::SupplyLabelOverflow)
        );
    }

    #[test]
    fn preserves_incomparable_paths_and_repeats_deterministically() {
        let graph = graph();
        let a = search_supply_frontier(&graph, &[(HexId(1), start())], &Costs, 10).unwrap();
        let b = search_supply_frontier(&graph, &[(HexId(1), start())], &Costs, 10).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.at(HexId(4)).len(), 2);
        assert!(
            a.at(HexId(4))
                .iter()
                .any(|x| x.remaining == MovementPoints(2) && x.disruption == Disruption(6))
        );
        assert!(
            a.at(HexId(4))
                .iter()
                .any(|x| x.remaining == MovementPoints(1) && x.disruption == Disruption(0))
        );
    }

    #[test]
    fn budget_unknown_seed_and_terminal_state_are_explicit() {
        let graph = graph();
        assert_eq!(
            search_supply_frontier(&graph, &[(HexId(1), start())], &Costs, 1),
            Err(LogisticsError::SupplySearchBudgetExceeded)
        );
        assert_eq!(
            search_supply_frontier(&graph, &[(HexId(99), start())], &Costs, 10),
            Err(LogisticsError::InvalidInput)
        );
        let mut empty = start();
        empty.remaining = MovementPoints(0);
        let result = search_supply_frontier(&graph, &[(HexId(1), empty)], &Costs, 1).unwrap();
        assert_eq!(result.at(HexId(1)), &[empty]);
        assert!(result.at(HexId(2)).is_empty());
    }

    #[test]
    fn frontier_skips_blocked_and_unaffordable_edges_but_propagates_overflow() {
        let topology = graph();
        let label = SupplyLabel {
            remaining: MovementPoints(1),
            distance: u32::MAX,
            ..start()
        };
        let seeds = [(HexId(1), label)];
        let expensive = SupplyStep::new(SupplyMovementCost::points(2), 0);
        let blocked =
            DestinationSupplyPolicy::new([(HexId(2), None), (HexId(3), Some(expensive))].into());
        let frontier = search_supply_frontier(&topology, &seeds, &blocked, 1).unwrap();
        assert_eq!(frontier.at(HexId(1)), &[label]);
        assert!(frontier.at(HexId(2)).is_empty());
        assert!(frontier.at(HexId(3)).is_empty());

        // With the one-point edge open, advancing the distance must fail.
        assert_eq!(
            search_supply_frontier(&topology, &seeds, &Costs, 1),
            Err(LogisticsError::SupplyLabelOverflow)
        );
    }

    #[test]
    fn field_selects_lowest_disruption_from_completed_search() {
        let field = search_supply_field(&graph(), &[(HexId(1), start())], &Costs, 10).unwrap();
        assert_eq!(
            field[&HexId(4)],
            SupplyFieldValue {
                reach: MovementPoints(2),
                disruption: Disruption(0)
            }
        );
        assert_eq!(
            search_supply_field(&graph(), &[(HexId(1), start())], &Costs, 1),
            Err(LogisticsError::SupplySearchBudgetExceeded)
        );
    }

    #[test]
    fn field_projection_checks_reach_overflow_and_empty_frontier() {
        let empty = SupplyFrontier::default();
        assert!(supply_field_from_frontier(&empty).unwrap().is_empty());
        let mut frontier = SupplyFrontier::default();
        let mut huge = start();
        huge.remaining = MovementPoints(u32::MAX);
        frontier.insert(HexId(1), huge);
        assert_eq!(
            supply_field_from_frontier(&frontier),
            Err(LogisticsError::SupplyLabelOverflow)
        );
    }

    #[test]
    fn field_tie_break_preserves_farther_lower_budget_label() {
        let mut frontier = SupplyFrontier::default();
        let mut near = start();
        near.remaining = MovementPoints(5);
        near.distance = 1;
        let mut far = start();
        far.remaining = MovementPoints(4);
        far.distance = 9;
        frontier.insert(HexId(1), near);
        frontier.insert(HexId(1), far);
        let field = supply_field_from_frontier(&frontier).unwrap();
        assert_eq!(
            field[&HexId(1)],
            SupplyFieldValue {
                reach: MovementPoints(5),
                disruption: Disruption(0)
            }
        );
    }

    #[test]
    fn legacy_grid_topology_runs_explicit_destination_cost_search() {
        use uoc_spatial::legacy_grid::{LegacyGrid, LegacyUv};
        let grid = LegacyGrid::new(3, 2, 6).unwrap();
        let graph = grid.topology().unwrap();
        let origin = grid.id(LegacyUv { u: 0, v: 0 }).unwrap();
        let blocked = grid.id(LegacyUv { u: 1, v: 0 }).unwrap();
        let target = grid.id(LegacyUv { u: 2, v: 1 }).unwrap();
        let step = SupplyStep {
            movement: SupplyMovementCost::Points(MovementPoints(1)),
            disruption: Disruption(0),
        };
        let mut costs = BTreeMap::new();
        for u in 0..3 {
            for v in 0..2 {
                let id = grid.id(LegacyUv { u, v }).unwrap();
                costs.insert(id, if id == blocked { None } else { Some(step) });
            }
        }
        let policy = DestinationSupplyPolicy::new(costs.clone());
        let result = search_supply_field(&graph, &[(origin, start())], &policy, 100).unwrap();
        assert!(!result.contains_key(&blocked));
        assert!(result.contains_key(&target));
        costs.remove(&blocked);
        assert!(matches!(
            search_supply_field(
                &graph,
                &[(origin, start())],
                &DestinationSupplyPolicy::new(costs),
                100
            ),
            Err(LogisticsError::InvalidNetwork {
                reason: "destination supply cost is missing"
            })
        ));
    }
}
