//! Read-only targeting checks. Resource authorization follows these checks.
use super::super::orders;
use super::{Error, Field, IssuedCommand, Reject, ResultOf, UnitState};
use uoc_domain::{ActionKind::*, HexId, UnitId};

impl<'a> Field<'a> {
    pub(super) fn defender(
        &self,
        c: &IssuedCommand,
        id: UnitId,
    ) -> ResultOf<(&'a UnitState, HexId, u8)> {
        let s = self.s;
        let faction = s.turn().active_faction;
        let missing = || Error::MissingActionInputs(self.kind);
        let fog = s
            .visibility
            .hidden_hexes
            .get(&faction)
            .ok_or_else(missing)?;
        let defender = s
            .units
            .get(&id)
            .filter(|d| {
                d.faction != faction
                    && d.has_active_steps()
                    && d.at.is_some_and(|h| !fog.contains(&h))
            })
            .ok_or(Reject::UnitIneligible)?;
        let at = defender.at.ok_or(Reject::UnitIneligible)?;
        if !orders::positionable(s, c, at)? {
            return Err(Reject::UnitIneligible.into());
        }
        if defender.recovery_queue.is_none() {
            return Err(missing());
        }
        let cover = *self.map.cover.get(&at).ok_or_else(missing)?;
        Ok((defender, at, cover))
    }

    pub(super) fn attacker(
        &self,
        c: &IssuedCommand,
        aid: UnitId,
        at: HexId,
    ) -> ResultOf<(&'a UnitState, HexId)> {
        let s = self.s;
        let map = self.map;
        let kind = self.kind;
        let faction = s.turn().active_faction;
        let missing = || Error::MissingActionInputs(kind);
        let a = s
            .units
            .get(&aid)
            .filter(|a| {
                a.faction == faction && a.has_active_steps() && matches!(a.action_points, 1 | 3)
            })
            .ok_or(Reject::UnitIneligible)?;
        let from = a.at.ok_or(Reject::UnitIneligible)?;
        if a.recovery_queue.is_none() {
            return Err(missing());
        }
        if !orders::positionable(s, c, from)? {
            return Err(Reject::IllegalRoute.into());
        }
        let (_, edge) = map
            .topology
            .neighbors(from)
            .ok_or_else(missing)?
            .find(|(h, _)| *h == at)
            .ok_or(Reject::IllegalRoute)?;
        if map.blocked.contains(&edge)
            || (kind == AssaultCrossing) != (!self.open(edge))
            || (kind == NavalAssault && !(map.coast.contains(&from) && map.coast.contains(&at)))
        {
            return Err(Reject::IllegalRoute.into());
        }
        Ok((a, from))
    }
}
