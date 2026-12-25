//! Original combat model, UNVERIFIED against legacy gameplay. Only enabled by
//! with_combat_seed. Preparation never advances the live stream.
mod march;
pub(crate) use march::{route_to, tactical_options};
pub(super) use march::move_unit;
pub(crate) mod refresh;
use crate::{
    CombatMap, GameState, RecoveryLoss, RuleRejection as Reject, SimulationError as Error,
    StragglersState, UnitState,
    rules::ProposedAction,
    session::IssuedCommand,
    transition::{Change, StatePatch as Patch},
};
use ActionKind::*;
use uoc_domain::*;

type ResultOf<T> = Result<T, Error>;

/// Draw from the original battle model's SplitMix64 stream on a staged copy.
pub(super) fn rolls<const N: usize>(
    rng: &mut crate::DeterministicRandomState,
    kind: ActionKind,
) -> ResultOf<[u32; N]> {
    if rng.algorithm_tag != crate::state::COMBAT_STREAM {
        return Err(Error::MissingActionInputs(kind));
    }
    let mut x = u64::from_le_bytes(
        rng.state_bytes.as_slice().try_into().map_err(|_| Error::InvalidPatch("combat seed"))?,
    );
    let values = std::array::from_fn(|_| {
        x = x.wrapping_add(0x9e3779b97f4a7c15);
        let z = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) >> 32) as u32
    });
    rng.state_bytes.copy_from_slice(&x.to_le_bytes());
    Ok(values)
}

/// Fixed slots even for support fire, misses and blocked retreats.
fn draws(s: &GameState, kind: ActionKind) -> ResultOf<([u32; 4], Patch)> {
    let mut after = s.rng.clone();
    let rolls = rolls::<4>(&mut after, kind)?;
    Ok((
        rolls,
        Patch::Rng(Change {
            before: s.rng.clone(),
            after,
        }),
    ))
}

fn strength(u: &UnitState, cover: u8) -> i64 {
    let grade = u.experience.clamp(0, 399) / 100;
    let specialists = u
        .specialists
        .iter()
        .filter(|x| x.active && !x.captured)
        .count() as i64;
    (i64::from(u.active_steps) * i64::from(6 + grade + u.supply_level.clamp(0, 3))
        + specialists * 3)
        * (10 + i64::from(cover) + i64::from(u.entrenchment.clamp(0, 2)))
        / 10
}

/// (kills, suppression) by effective odds and quartile.
fn damage(power: i64, resistance: i64, roll: u32) -> (i32, i32) {
    const TABLE: [[(i32, i32); 4]; 4] = [
        [(0, 0), (0, 0), (0, 1), (1, 0)],
        [(0, 0), (0, 1), (0, 1), (1, 1)],
        [(0, 1), (0, 1), (1, 0), (1, 1)],
        [(0, 1), (1, 1), (1, 1), (2, 1)],
    ];
    let row = if power * 2 < resistance {
        0
    } else if power < resistance {
        1
    } else if power < 2 * resistance {
        2
    } else {
        3
    };
    TABLE[row][(roll >> 30) as usize]
}

fn add(a: i32, b: i32) -> ResultOf<i32> {
    a.checked_add(b)
        .ok_or(Error::InvalidPatch("combat counter overflow"))
}

/// Active specialists absorb hits in roster order, then ordinary steps.
/// Remove killed slots and remap both inactive and tow references.
fn hit(u: &mut UnitState, (kills, suppression): (i32, i32), roll: u32) -> ResultOf<i32> {
    let q = u
        .recovery_queue
        .as_mut()
        .ok_or(Error::InvalidPatch("missing combat queue"))?;
    if !q.matches(u.suppressed_steps as usize, &u.specialists) {
        return Err(Error::InvalidPatch("invalid combat queue"));
    }
    let mut strays = 0;
    for i in 0..kills + suppression {
        let lethal = i < kills;
        if let Some(slot) = u.specialists.iter().position(|x| x.active && !x.captured) {
            if lethal {
                u.specialists.remove(slot);
                for entry in &mut q.inactive {
                    if let RecoveryLoss::Specialist(j) = entry
                        && *j > slot
                    {
                        *j -= 1
                    }
                }
                q.tow_blocked = q
                    .tow_blocked
                    .iter()
                    .copied()
                    .filter(|j| *j != slot)
                    .map(|j| j - usize::from(j > slot))
                    .collect();
            } else {
                u.specialists[slot].active = false;
                q.inactive.push(RecoveryLoss::Specialist(slot));
            }
        } else if u.active_steps > 0 {
            u.active_steps -= 1;
            if lethal {
                u.losses = add(u.losses, 1)?;
                strays += ((roll >> i) & 1) as i32;
            } else {
                u.suppressed_steps = add(u.suppressed_steps, 1)?;
                q.inactive.push(RecoveryLoss::Step);
            }
        } else {
            break;
        }
    }
    if u.active_steps == 0 {
        u.action_points = 0;
        u.move_points = 0;
        if u.suppressed_steps == 0 {
            u.at = None;
        }
    }
    Ok(strays)
}

struct Field<'a> {
    s: &'a GameState,
    map: &'a CombatMap,
    orders: &'a crate::OrderInputs,
    kind: ActionKind,
}

/// The opt-in combat model can derive control without retaining a projection
/// across revisions. Other sessions still require a supplied classification.
pub(super) fn both_banks_threatened(
    s: &GameState,
    orders: &crate::OrderInputs,
    kind: ActionKind,
    banks: [HexId; 2],
) -> ResultOf<bool> {
    let faction = s.turn().active_faction;
    let missing = || Error::MissingActionInputs(kind);
    if s.rng.algorithm_tag != crate::state::COMBAT_STREAM {
        let area = orders.enemy_zoc.get(&faction).ok_or_else(missing)?;
        return Ok(banks.iter().all(|h| area.contains(h)));
    }
    let field = Field {
        s,
        orders,
        kind,
        map: orders.combat.as_ref().ok_or_else(missing)?,
    };
    Ok(field.threatened(faction, banks[0])? && field.threatened(faction, banks[1])?)
}

impl Field<'_> {
    fn open(&self, e: HexEdge) -> bool {
        let i = &self.s.infrastructure;
        !self.map.blocked.contains(&e)
            && (!self.orders.rivers.contains(&e)
                || i.pontoon_bridges.get(&e) == Some(&false)
                || (self
                    .s
                    .map_object_baseline
                    .as_ref()
                    .is_some_and(|b| b.permanent_bridges.contains(&e))
                    && !i.destroyed_bridges.contains(&e)))
    }
    /// Control follows outgoing arcs from each enemy, including on directed maps.
    /// The result stays inside Simulation. A rejection never identifies a unit.
    fn threatened(&self, faction: FactionId, target: HexId) -> ResultOf<bool> {
        for origin in self
            .s
            .units
            .values()
            .filter(|u| u.faction != faction && u.active_steps > 0)
            .filter_map(|u| u.at)
        {
            let mut arcs = self
                .map
                .topology
                .neighbors(origin)
                .ok_or(Error::MissingActionInputs(self.kind))?;
            if arcs.any(|(to, edge)| to == target && self.open(edge)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn retreat(&self, u: &UnitState, from: HexId, guard: bool) -> ResultOf<Option<HexId>> {
        let s = self.s;
        let missing = || Error::MissingActionInputs(self.kind);
        let mut best = None;
        for (h, e) in self.map.topology.neighbors(from).ok_or_else(missing)? {
            if !self.open(e)
                || !s.playable_hexes.contains(&h)
                || s.ownership.hex_owner.get(&h) != Some(&Some(u.faction))
                || s.units.values().any(|x| x.at == Some(h))
                || s.hqs.values().any(|x| x.at == Some(h))
                || s.stragglers.get(&h).is_some_and(|x| x.faction != u.faction)
                || s.map().land_sea(h).ok_or_else(missing)? != uoc_spatial::LandSea::Land
            {
                continue;
            }
            let threatened = self.threatened(u.faction, h)?;
            if threatened && !guard {
                continue;
            }
            let key = (threatened, !self.map.roads.contains(&e), h);
            if best.is_none_or(|b| key < b) {
                best = Some(key)
            }
        }
        Ok(best.map(|(_, _, h)| h))
    }
}

fn changed<T: Clone>(old: &T, new: T) -> Change<Option<T>> {
    Change {
        before: Some(old.clone()),
        after: Some(new),
    }
}
fn strays(
    s: &GameState,
    p: &mut Vec<Patch>,
    hex: HexId,
    faction: FactionId,
    n: i32,
) -> ResultOf<()> {
    if n == 0 {
        return Ok(());
    }
    let before = s.stragglers.get(&hex).cloned();
    if before.as_ref().is_some_and(|x| x.faction != faction) {
        return Err(Reject::UnitIneligible.into());
    }
    let steps = add(before.as_ref().map_or(0, |x| x.steps), n)?.min(3);
    p.push(Patch::Stragglers {
        hex,
        value: Change {
            before,
            after: Some(StragglersState {
                at: hex,
                faction,
                steps,
            }),
        },
    });
    Ok(())
}
fn capture(s: &GameState, p: &mut Vec<Patch>, at: HexId, f: FactionId) {
    p.push(Patch::Owner {
        hex: at,
        value: Change {
            before: s.ownership.hex_owner.get(&at).copied(),
            after: Some(Some(f)),
        },
    });
    for obj in s.objectives.values().filter(|o| o.at == Some(at)) {
        let mut next = obj.clone();
        next.controlling_faction = Some(f);
        p.push(Patch::Objective {
            id: obj.id,
            value: changed(obj, next),
        });
    }
    for hub in s.supply_hubs.values().filter(|x| x.at == at) {
        let mut next = hub.clone();
        next.faction = f;
        next.in_supply = Some(false);
        p.push(Patch::SupplyHub {
            id: hub.id,
            value: changed(hub, next),
        });
    }
    if let Some(x) = s.stragglers.get(&at).filter(|x| x.faction != f) {
        p.push(Patch::Stragglers {
            hex: at,
            value: Change {
                before: Some(x.clone()),
                after: None,
            },
        });
    }
}

pub(super) fn resolve(
    s: &GameState,
    c: &IssuedCommand,
    att: Option<UnitId>,
    hq: Option<HqId>,
    id: UnitId,
) -> ResultOf<ProposedAction> {
    let kind = c.action().kind();
    let missing = || Error::MissingActionInputs(kind);
    let orders = super::orders::inputs(s, c)?;
    let map = orders.combat.as_ref().ok_or_else(missing)?;
    let field = Field {
        s,
        map,
        orders,
        kind,
    };
    let faction = s.turn().active_faction;
    let fog = s
        .visibility
        .hidden_hexes
        .get(&faction)
        .ok_or_else(missing)?;
    let defender = s
        .units
        .get(&id)
        .filter(|d| {
            d.faction != faction && d.active_steps > 0 && d.at.is_some_and(|h| !fog.contains(&h))
        })
        .ok_or(Reject::UnitIneligible)?;
    let at = defender.at.ok_or(Reject::UnitIneligible)?;
    if !super::orders::positionable(s, c, at)? {
        return Err(Reject::UnitIneligible.into());
    }
    if defender.recovery_queue.is_none() {
        return Err(missing());
    }
    let mut d = defender.clone();
    let defense = strength(&d, *map.cover.get(&at).ok_or_else(missing)?);
    let ([strike, counter, d_roll, a_roll], rng) = draws(s, kind)?;
    let mut patches = vec![rng];
    let mut events = vec![
        DomainEvent::VisibilityInvalidated,
        DomainEvent::SupplyInvalidated,
    ];
    let mut attacker = None;
    let power = if let Some(aid) = att {
        let a = s
            .units
            .get(&aid)
            .filter(|a| a.faction == faction && a.active_steps > 0 && matches!(a.action_points, 1 | 3))
            .ok_or(Reject::UnitIneligible)?;
        let from = a.at.ok_or(Reject::UnitIneligible)?;
        if a.recovery_queue.is_none() {
            return Err(missing());
        }
        if !super::orders::positionable(s, c, from)? {
            return Err(Reject::IllegalRoute.into());
        }
        let (_, edge) = map
            .topology
            .neighbors(from)
            .ok_or_else(missing)?
            .find(|(h, _)| *h == at)
            .ok_or(Reject::IllegalRoute)?;
        if map.blocked.contains(&edge)
            || (kind == AssaultCrossing) != (!field.open(edge))
            || (kind == NavalAssault && !(map.coast.contains(&from) && map.coast.contains(&at)))
        {
            return Err(Reject::IllegalRoute.into());
        }
        if let Some(h) = hq {
            if a.hq != Some(h) {
                return Err(Reject::UnitIneligible.into());
            }
            let debit = super::orders::authorize(s, c, h, &[from])?;
            if !debit.is_empty() {
                events.push(DomainEvent::HqChanged { hq: h });
            }
            patches.extend(debit);
        }
        if kind == NavalAssault {
            patches.push(super::theater_asset::available(s, "naval_assault", missing)?.spend()?);
        }
        events.push(DomainEvent::CombatOccurred {
            attacker: aid,
            defender: id,
        });
        attacker = Some((a, from));
        strength(a, 0)
            * match kind {
                SetPieceAttack => 15,
                AssaultCrossing => 7,
                NavalAssault => 12,
                Pindown => 8,
                _ => 10,
            }
            / 10
    } else {
        let (tag, power) = match kind {
            AirAttack => ("air_attack", 30),
            SaturationStrike => ("saturation_strike", 50),
            FlyingArtillery => ("flying_artillery", 25),
            NavalBombardment if map.coast.contains(&at) => ("naval_bombardment", 40),
            _ => return Err(Reject::UnitIneligible.into()),
        };
        patches.push(super::theater_asset::available(s, tag, missing)?.spend()?);
        power
    };
    let (k, sup) = damage(power, defense, strike);
    let impacts = match kind {
        SuppressiveFire | FlyingArtillery => (0, k + sup + 1),
        Pindown => {
            d.move_points = 0;
            (0, k + sup)
        }
        SaturationStrike => (k, sup + 1),
        _ => (k, sup),
    };
    let scattered = hit(&mut d, impacts, d_roll)?;
    let stance = s.battle_resources.orders.defenses.get(&id);
    let guard = stance == Some(&Rearguard);
    let assault = matches!(
        kind,
        Combat | SetPieceAttack | NavalAssault | AssaultCrossing
    );
    if assault
        && d.at.is_some()
        && d.active_steps <= d.suppressed_steps
        && stance != Some(&NoRetreat)
        && let Some(to) = field.retreat(&d, at, guard)?
    {
        d.at = Some(to);
        d.retreated = add(d.retreated, 1)?;
        d.entrenchment = 0;
        d.action_points = 0;
        d.move_points = 0;
    }
    if let Some((a, from)) = attacker {
        let mut next = a.clone();
        next.action_points = 0;
        if assault {
            let losses = damage(defense, power, counter);
            let n = hit(&mut next, losses, a_roll)?;
            strays(s, &mut patches, from, faction, n)?;
            if d.at != Some(at)
                && next.active_steps > 0
                && !(guard && d.at.is_some())
                && !s.hqs.values().any(|x| x.at == Some(at))
                && !s.units.values().any(|x| x.id != id && x.at == Some(at))
            {
                next.at = Some(at);
                next.entrenchment = 0;
                next.move_points = 0;
                capture(s, &mut patches, at, faction);
                events.push(DomainEvent::UnitMoved { unit: a.id, to: at });
            }
        }
        patches.push(Patch::Unit {
            id: a.id,
            value: changed(a, next),
        });
    }
    // Survivors regroup at the fallback hex. Those overrun are captured.
    let overrun = patches
        .iter()
        .any(|p| matches!(p,Patch::Owner{hex,..} if *hex==at));
    if !overrun || d.at.is_some() {
        strays(s, &mut patches, d.at.unwrap_or(at), d.faction, scattered)?;
    }
    patches.push(Patch::Unit {
        id,
        value: changed(defender, d),
    });
    refresh::prepare(s, map, super::propose_patches(s, patches, events)?)
}

pub(crate) fn action_combat(
    s: &GameState,
    c: &IssuedCommand,
    att_id: &UnitId,
    dfe_id: &UnitId,
) -> Result<ProposedAction, Error> {
    resolve(s, c, Some(*att_id), None, *dfe_id)
}

pub(crate) fn action_assault_crossing(
    s: &GameState,
    c: &IssuedCommand,
    hq_id: &HqId,
    att_id: &UnitId,
    dfe_id: &UnitId,
) -> Result<ProposedAction, Error> {
    resolve(s, c, Some(*att_id), Some(*hq_id), *dfe_id)
}

pub(crate) fn action_pindown(
    s: &GameState,
    c: &IssuedCommand,
    hq_id: &HqId,
    att_id: &UnitId,
    dfe_id: &UnitId,
) -> Result<ProposedAction, Error> {
    resolve(s, c, Some(*att_id), Some(*hq_id), *dfe_id)
}

pub(crate) fn action_set_piece_attack(
    s: &GameState,
    c: &IssuedCommand,
    hq_id: &HqId,
    att_id: &UnitId,
    dfe_id: &UnitId,
) -> Result<ProposedAction, Error> {
    resolve(s, c, Some(*att_id), Some(*hq_id), *dfe_id)
}

pub(crate) fn action_suppressive_fire(
    s: &GameState,
    c: &IssuedCommand,
    hq_id: &HqId,
    att_id: &UnitId,
    dfe_id: &UnitId,
) -> Result<ProposedAction, Error> {
    resolve(s, c, Some(*att_id), Some(*hq_id), *dfe_id)
}

pub(crate) fn action_naval_assault(
    s: &GameState,
    c: &IssuedCommand,
    att_id: &UnitId,
    dfe_id: &UnitId,
) -> Result<ProposedAction, Error> {
    resolve(s, c, Some(*att_id), None, *dfe_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn specialist_removal_remaps_inactive_and_tow_slots() {
        let mut u =
            crate::bootstrap::state_from_scenario(&uoc_scenario::fixtures::synthetic_duel())
                .unwrap()
                .units
                .remove(&UnitId(1))
                .unwrap();
        u.active_steps = 3;
        u.specialists = [true, false, true]
            .map(|active| crate::SpecialistState {
                active,
                captured: false,
                type_tag: "test".into(),
            })
            .into();
        u.recovery_queue = Some(crate::RecoveryQueue {
            inactive: vec![RecoveryLoss::Specialist(1)],
            tow_blocked: [1].into(),
        });
        assert_eq!(hit(&mut u, (1, 1), 0).unwrap(), 0);
        let q = u.recovery_queue.as_ref().unwrap();
        assert_eq!(q.tow_blocked, [0].into());
        assert_eq!(
            q.inactive,
            [RecoveryLoss::Specialist(0), RecoveryLoss::Specialist(1)]
        );
        assert!(q.matches(0, &u.specialists));
    }
}
