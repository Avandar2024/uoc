//! Original movement policy. Planning and submission use identical edge costs.
//! A route includes its origin. All intermediate cells must be visible.
use super::*;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

struct March<'a> {
    field: Field<'a>,
    unit: &'a UnitState,
    start: HexId,
    fog: &'a BTreeSet<HexId>,
    occupied: BTreeSet<HexId>,
    danger: BTreeSet<HexId>,
}

impl<'a> March<'a> {
    fn new(s: &'a GameState, id: UnitId) -> ResultOf<Self> {
        if s.rng.algorithm_tag != crate::state::COMBAT_STREAM {
            return Err(Error::NotImplemented("action_move"));
        }
        if s.turn().phase_kind != PhaseKind::Playing {
            return Err(Error::InvalidPhase);
        }
        let missing = || Error::MissingActionInputs(Move);
        let faction = s.turn().active_faction;
        let unit = s.units.get(&id).filter(|u| {
            u.faction == faction && u.active_steps > 0 && u.move_points > 0
                && matches!(u.action_points, 1 | 3)
        }).ok_or(Reject::UnitIneligible)?;
        let start = unit.at.ok_or(Reject::UnitIneligible)?;
        let orders = s.battle_resources.orders.inputs.as_deref().ok_or_else(missing)?;
        let map = orders.combat.as_ref().ok_or_else(missing)?;
        let field = Field { s, map, orders, kind: Move };
        let fog = s.visibility.hidden_hexes.get(&faction).ok_or_else(missing)?;
        if !s.playable_hexes.contains(&start)
            || s.map().land_sea(start).ok_or_else(missing)? != uoc_spatial::LandSea::Land
        {
            return Err(Reject::UnitIneligible.into());
        }
        let mut occupied = BTreeSet::new();
        let mut danger = BTreeSet::new();
        for other in s.units.values() {
            let Some(at) = other.at else { continue };
            if other.faction != faction && fog.contains(&at) { continue; }
            occupied.insert(at);
            if other.faction != faction && other.active_steps > 0 {
                for (h, edge) in map.topology.neighbors(at).ok_or_else(missing)? {
                    if field.open(edge) { danger.insert(h); }
                }
            }
        }
        occupied.extend(s.hqs.values().filter(|h| h.faction != faction).filter_map(|h| h.at));
        Ok(Self { field, unit, start, fog, occupied, danger })
    }

    fn step(&self, from: HexId, to: HexId, edge: HexEdge) -> ResultOf<Option<i32>> {
        let s = self.field.s;
        if self.fog.contains(&to) || !s.playable_hexes.contains(&to)
            || self.occupied.contains(&to) || !self.field.open(edge)
            || (self.danger.contains(&from) && self.danger.contains(&to))
        {
            return Ok(None);
        }
        let missing = || Error::MissingActionInputs(Move);
        if s.map().land_sea(to).ok_or_else(missing)? != uoc_spatial::LandSea::Land {
            return Ok(None);
        }
        if !s.ownership.hex_owner.contains_key(&to) { return Err(missing()); }
        let map = self.field.map;
        let cost = if map.roads.contains(&edge) {
            1
        } else {
            1 + i32::from(*map.cover.get(&to).ok_or_else(missing)?)
        };
        Ok(Some(cost))
    }
}

/// Dijkstra over the host's typed CSR. Equal costs retain the first predecessor
/// in deterministic heap and adjacency order. Entering enemy control ends a move.
pub(crate) fn route_to(s: &GameState, id: UnitId, goal: HexId) -> ResultOf<Option<Vec<HexId>>> {
    let m = March::new(s, id)?;
    if goal == m.start { return Ok(None); }
    let mut best = BTreeMap::from([(m.start, 0i32)]);
    let mut parent = BTreeMap::new();
    let mut heap = BinaryHeap::from([Reverse((0i32, m.start))]);
    while let Some(Reverse((spent, at))) = heap.pop() {
        if best.get(&at) != Some(&spent) { continue; }
        if at == goal {
            let mut path = vec![at];
            let mut cur = at;
            while cur != m.start {
                cur = *parent.get(&cur).ok_or(Error::InvalidPatch("missing route predecessor"))?;
                path.push(cur);
            }
            path.reverse();
            return Ok(Some(path));
        }
        if at != m.start && m.danger.contains(&at) { continue; }
        for (next, edge) in m.field.map.topology.neighbors(at).ok_or(Error::MissingActionInputs(Move))? {
            let Some(cost) = m.step(at, next, edge)? else { continue };
            if cost > m.unit.move_points - spent { continue; }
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

pub(in crate::rules::action_rules) fn move_unit(
    s: &GameState, id: UnitId, route: &[HexId],
) -> ResultOf<ProposedAction> {
    let m = March::new(s, id)?;
    if route.len() < 2 || route.first() != Some(&m.start) || route.len() > s.playable_hexes.len() {
        return Err(Reject::IllegalRoute.into());
    }
    let mut visited = BTreeSet::from([m.start]);
    let mut next = m.unit.clone();
    let mut patches = Vec::new();
    for pair in route.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let (_, edge) = m.field.map.topology.neighbors(from)
            .and_then(|mut row| row.find(|(h, _)| *h == to)).ok_or(Reject::IllegalRoute)?;
        let cost = m.step(from, to, edge)?.ok_or(Reject::IllegalRoute)?;
        if !visited.insert(to) || cost > next.move_points {
            return Err(Reject::IllegalRoute.into());
        }
        next.move_points -= cost;
        if m.danger.contains(&to) { next.move_points = 0; }
        next.at = Some(to);
        if s.ownership.hex_owner.get(&to) != Some(&Some(next.faction)) {
            capture(s, &mut patches, to, next.faction);
        }
    }
    next.entrenchment = 0;
    next.ap_start_turn = false;
    next.action_points = 1;
    let to = next.at.ok_or(Reject::IllegalRoute)?;
    patches.push(Patch::Unit { id, value: changed(m.unit, next) });
    let events = vec![DomainEvent::UnitMoved { unit: id, to },
        DomainEvent::SupplyInvalidated, DomainEvent::VisibilityInvalidated];
    refresh::prepare(s, m.field.map, super::super::propose_patches(s, patches, events)?)
}

/// Project only one-step choices. Never consult the hidden occupant of a fogged
/// destination or simulate a combat outcome while enumerating these choices.
pub(crate) fn tactical_options(
    state: &GameState,
    view: &uoc_observation::PlayerObservation,
) -> ResultOf<uoc_observation::TacticalOptions> {
    let mut out = uoc_observation::TacticalOptions::default();
    let missing = || Error::MissingActionInputs(Move);
    let orders = state.battle_resources.orders.inputs.as_deref().ok_or_else(missing)?;
    let map = orders.combat.as_ref().ok_or_else(missing)?;
    let field = Field { s: state, orders, map, kind: Combat };
    let visible = view.visible_hexes();
    for h in visible.iter().copied().chain(view.visible_objectives().iter().filter_map(|o| o.at)) {
        let coord = state.map().cells().get(&h).ok_or_else(missing)?.coord;
        out.coordinates.insert(h, (coord.u, coord.v));
    }
    for unit in view.own_units() {
        let Some(at) = unit.at else { continue };
        if unit.active_steps <= 0 || !matches!(unit.action_points, 1 | 3) { continue; }
        let march = if unit.move_points > 0 {
            Some(March::new(state, unit.id)?)
        } else { None };
        for (to, edge) in map.topology.neighbors(at).ok_or_else(missing)? {
            if !visible.contains(&to) || !field.open(edge) { continue; }
            for enemy in view.enemy_contacts().iter().filter(|e| e.last_seen_at == to) {
                out.attacks.insert((unit.id, enemy.id));
            }
            if let Some(m) = &march
                && m.step(at, to, edge)?.is_some_and(|cost| cost <= unit.move_points)
            {
                out.moves.insert((unit.id, to));
            }
        }
    }
    Ok(out)
}
