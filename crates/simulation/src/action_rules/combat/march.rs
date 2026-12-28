//! Original movement policy. Planning and submission use identical edge costs.
//! A route includes its origin. All intermediate cells must be visible.
use super::*;
use std::collections::BTreeSet;

mod eligibility;
mod route;
pub(crate) use route::route_to;

struct March<'a> {
    field: Field<'a>,
    unit: &'a UnitState,
    start: HexId,
    fog: &'a BTreeSet<HexId>,
    occupied: BTreeSet<HexId>,
    danger: BTreeSet<HexId>,
}

pub(in crate::rules::action_rules) fn move_unit(
    s: &GameState,
    id: UnitId,
    route: &[HexId],
) -> ResultOf<ProposedAction> {
    March::new(s, id)?.validate(route)?.propose()
}

/// Project only one-step choices. Never consult the hidden occupant of a fogged
/// destination or simulate a combat outcome while enumerating these choices.
pub(crate) fn tactical_options(
    state: &GameState,
    view: &uoc_observation::PlayerObservation,
) -> ResultOf<uoc_observation::TacticalOptions> {
    let mut out = uoc_observation::TacticalOptions::default();
    let missing = || Error::MissingActionInputs(Move);
    let orders = state
        .battle_resources
        .orders
        .inputs
        .as_deref()
        .ok_or_else(missing)?;
    let map = orders.combat.as_ref().ok_or_else(missing)?;
    let field = Field {
        s: state,
        orders,
        map,
        kind: Combat,
    };
    let visible = view.visible_hexes();
    for h in visible
        .iter()
        .copied()
        .chain(view.visible_objectives().iter().filter_map(|o| o.at))
    {
        let coord = state.map().cells().get(&h).ok_or_else(missing)?.coord;
        out.coordinates.insert(h, (coord.u, coord.v));
    }
    for unit in view.own_units() {
        let Some(at) = unit.at else { continue };
        if unit.active_steps <= 0 || !matches!(unit.action_points, 1 | 3) {
            continue;
        }
        let march = if unit.move_points > 0 {
            Some(March::new(state, unit.id)?)
        } else {
            None
        };
        for (to, edge) in map.topology.neighbors(at).ok_or_else(missing)? {
            if !visible.contains(&to) || !field.open(edge) {
                continue;
            }
            // Pair contacts without consulting private defender strength.
            // Field::defender checks active steps during combat preparation.
            for enemy in view
                .enemy_contacts()
                .iter()
                .filter(|e| e.last_seen_at == to)
            {
                out.attacks.insert((unit.id, enemy.id));
            }
            if let Some(m) = &march
                && m.step(at, to, edge, unit.move_points)?.is_some()
            {
                out.moves.insert((unit.id, to));
            }
        }
    }
    Ok(out)
}
