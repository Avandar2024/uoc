//! Route search and validation use the same directed step policy.
use super::*;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// Dijkstra over the host's typed CSR. Equal costs retain the first predecessor
/// in deterministic heap and adjacency order. Entering enemy control ends a move.
pub(crate) fn route_to(s: &GameState, id: UnitId, goal: HexId) -> ResultOf<Option<Vec<HexId>>> {
    let m = March::new(s, id)?;
    if goal == m.start {
        return Ok(None);
    }
    let mut best = BTreeMap::from([(m.start, 0i32)]);
    let mut parent = BTreeMap::new();
    let mut heap = BinaryHeap::from([Reverse((0i32, m.start))]);
    while let Some(Reverse((spent, at))) = heap.pop() {
        if best.get(&at) != Some(&spent) {
            continue;
        }
        if at == goal {
            let mut path = vec![at];
            let mut cur = at;
            while cur != m.start {
                cur = *parent
                    .get(&cur)
                    .ok_or(Error::InvalidPatch("missing route predecessor"))?;
                path.push(cur);
            }
            path.reverse();
            return Ok(Some(path));
        }
        if at != m.start && m.danger.contains(&at) {
            continue;
        }
        for (next, edge) in m
            .field
            .map
            .topology
            .neighbors(at)
            .ok_or(Error::MissingActionInputs(Move))?
        {
            let Some(cost) = m.step(at, next, edge, m.unit.move_points - spent)? else {
                continue;
            };
            let total = cost + spent;
            if best.get(&next).is_none_or(|&v| total < v) {
                best.insert(next, total);
                parent.insert(next, at);
                heap.push(Reverse((total, next)));
            }
        }
    }
    Ok(None)
}

// Own the exact checked context. Consumption takes no replacement state or unit.
pub(super) struct ValidatedRoute<'a> {
    field: Field<'a>,
    unit: &'a UnitState,
    destination: HexId,
    remaining: i32,
    captures: Vec<HexId>,
}

impl<'a> March<'a> {
    /// Validate the entire submitted route before staging any captures.
    pub(super) fn validate(self, route: &[HexId]) -> ResultOf<ValidatedRoute<'a>> {
        let s = self.field.s;
        if route.len() < 2
            || route.first() != Some(&self.start)
            || route.len() > s.playable_hexes.len()
        {
            return Err(Reject::IllegalRoute.into());
        }
        let mut visited = BTreeSet::from([self.start]);
        let mut remaining = self.unit.move_points;
        let mut captures = Vec::new();
        for pair in route.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            let (_, edge) = self
                .field
                .map
                .topology
                .neighbors(from)
                .and_then(|mut row| row.find(|(h, _)| *h == to))
                .ok_or(Reject::IllegalRoute)?;
            let cost = self
                .step(from, to, edge, remaining)?
                .ok_or(Reject::IllegalRoute)?;
            if !visited.insert(to) {
                return Err(Reject::IllegalRoute.into());
            }
            remaining -= cost;
            if self.danger.contains(&to) {
                remaining = 0;
            }
            if s.ownership.hex_owner.get(&to) != Some(&Some(self.unit.faction)) {
                captures.push(to);
            }
        }
        Ok(ValidatedRoute {
            field: self.field,
            unit: self.unit,
            destination: *route.last().ok_or(Reject::IllegalRoute)?,
            remaining,
            captures,
        })
    }
}

impl ValidatedRoute<'_> {
    pub(super) fn propose(self) -> ResultOf<ProposedAction> {
        let s = self.field.s;
        let unit = self.unit;
        let id = unit.id;
        let mut patches = Vec::new();
        for hex in self.captures {
            capture(s, &mut patches, hex, unit.faction);
        }
        let mut next = unit.clone();
        next.at = Some(self.destination);
        next.move_points = self.remaining;
        next.entrenchment = 0;
        next.ap_start_turn = false;
        next.action_points = 1;
        let to = self.destination;
        patches.push(Patch::Unit {
            id,
            value: changed(unit, next),
        });
        let events = vec![
            DomainEvent::UnitMoved { unit: id, to },
            DomainEvent::SupplyInvalidated,
            DomainEvent::VisibilityInvalidated,
        ];
        refresh::prepare(
            s,
            self.field.map,
            super::super::super::propose_patches(s, patches, events)?,
        )
    }
}
