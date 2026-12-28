//! Build the moving faction’s view of occupancy and control once per request.
use super::*;

impl<'a> March<'a> {
    pub(super) fn new(s: &'a GameState, id: UnitId) -> ResultOf<Self> {
        if s.rng.algorithm_tag != crate::state::COMBAT_STREAM {
            return Err(Error::NotImplemented("action_move"));
        }
        if s.turn().phase_kind != PhaseKind::Playing {
            return Err(Error::InvalidPhase);
        }
        let missing = || Error::MissingActionInputs(Move);
        let faction = s.turn().active_faction;
        let unit = s
            .units
            .get(&id)
            .filter(|u| {
                u.faction == faction
                    && u.has_active_steps()
                    && u.move_points > 0
                    && matches!(u.action_points, 1 | 3)
            })
            .ok_or(Reject::UnitIneligible)?;
        let start = unit.at.ok_or(Reject::UnitIneligible)?;
        let orders = s
            .battle_resources
            .orders
            .inputs
            .as_deref()
            .ok_or_else(missing)?;
        let map = orders.combat.as_ref().ok_or_else(missing)?;
        let field = Field {
            s,
            map,
            orders,
            kind: Move,
        };
        let fog = s
            .visibility
            .hidden_hexes
            .get(&faction)
            .ok_or_else(missing)?;
        if !s.playable_hexes.contains(&start)
            || s.map().land_sea(start).ok_or_else(missing)? != uoc_spatial::LandSea::Land
        {
            return Err(Reject::UnitIneligible.into());
        }
        let mut occupied = BTreeSet::new();
        let mut danger = BTreeSet::new();
        for other in s.units.values() {
            let Some(at) = other.at else { continue };
            if other.faction != faction && fog.contains(&at) {
                continue;
            }
            occupied.insert(at);
            if other.faction != faction && other.has_active_steps() {
                danger.extend(field.controlled_from(at)?);
            }
        }
        occupied.extend(
            s.hqs
                .values()
                .filter(|h| h.faction != faction)
                .filter_map(|h| h.at),
        );
        Ok(Self {
            field,
            unit,
            start,
            fog,
            occupied,
            danger,
        })
    }

    /// None means blocked or unaffordable. Missing terrain remains an input error.
    pub(super) fn step(
        &self,
        from: HexId,
        to: HexId,
        edge: HexEdge,
        remaining: i32,
    ) -> ResultOf<Option<i32>> {
        let s = self.field.s;
        if self.fog.contains(&to)
            || !s.playable_hexes.contains(&to)
            || self.occupied.contains(&to)
            || !self.field.open(edge)
            || (self.danger.contains(&from) && self.danger.contains(&to))
        {
            return Ok(None);
        }
        let missing = || Error::MissingActionInputs(Move);
        if s.map().land_sea(to).ok_or_else(missing)? != uoc_spatial::LandSea::Land {
            return Ok(None);
        }
        if !s.ownership.hex_owner.contains_key(&to) {
            return Err(missing());
        }
        let map = self.field.map;
        let cost = if map.roads.contains(&edge) {
            1
        } else {
            1 + i32::from(*map.cover.get(&to).ok_or_else(missing)?)
        };
        Ok((cost <= remaining).then_some(cost))
    }
}
