//! Original combat model, UNVERIFIED against legacy gameplay. Only enabled by
//! with_combat_seed. Preparation never advances the live stream.
mod eligibility;
mod engagement;
mod march;
mod resolution;
pub(super) use march::move_unit;
pub(crate) use march::{route_to, tactical_options};
pub(crate) mod refresh;
use crate::{
    CombatMap, GameState, RuleRejection as Reject, SimulationError as Error, StragglersState,
    UnitState,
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
        rng.state_bytes
            .as_slice()
            .try_into()
            .map_err(|_| Error::InvalidPatch("combat seed"))?,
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

fn add(a: i32, b: i32) -> ResultOf<i32> {
    a.checked_add(b)
        .ok_or(Error::InvalidPatch("combat counter overflow"))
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
    // Callers select origins according to their own visibility policy.
    fn controlled_from(&self, origin: HexId) -> ResultOf<impl Iterator<Item = HexId> + '_> {
        Ok(self
            .map
            .topology
            .neighbors(origin)
            .ok_or(Error::MissingActionInputs(self.kind))?
            .filter_map(|(to, edge)| self.open(edge).then_some(to)))
    }

    /// Control follows outgoing arcs from each enemy, including on directed maps.
    /// The result stays inside Simulation. A rejection never identifies a unit.
    fn threatened(&self, faction: FactionId, target: HexId) -> ResultOf<bool> {
        for origin in self
            .s
            .units
            .values()
            .filter(|u| u.faction != faction && u.has_active_steps())
            .filter_map(|u| u.at)
        {
            if self.controlled_from(origin)?.any(|to| to == target) {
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

enum AttackSource {
    Unit { attacker: UnitId, hq: Option<HqId> },
    Support,
}

pub(super) fn support(
    s: &GameState,
    c: &IssuedCommand,
    defender: UnitId,
) -> ResultOf<ProposedAction> {
    engagement::ValidatedCombat::validate(s, c, AttackSource::Support, defender)?.propose()
}

fn unit_attack(
    s: &GameState,
    c: &IssuedCommand,
    attacker: UnitId,
    hq: Option<HqId>,
    defender: UnitId,
) -> ResultOf<ProposedAction> {
    let source = AttackSource::Unit { attacker, hq };
    engagement::ValidatedCombat::validate(s, c, source, defender)?.propose()
}

pub(crate) fn action_combat(
    s: &GameState,
    c: &IssuedCommand,
    att_id: &UnitId,
    dfe_id: &UnitId,
) -> Result<ProposedAction, Error> {
    unit_attack(s, c, *att_id, None, *dfe_id)
}

pub(crate) fn action_assault_crossing(
    s: &GameState,
    c: &IssuedCommand,
    hq_id: &HqId,
    att_id: &UnitId,
    dfe_id: &UnitId,
) -> Result<ProposedAction, Error> {
    unit_attack(s, c, *att_id, Some(*hq_id), *dfe_id)
}

pub(crate) fn action_pindown(
    s: &GameState,
    c: &IssuedCommand,
    hq_id: &HqId,
    att_id: &UnitId,
    dfe_id: &UnitId,
) -> Result<ProposedAction, Error> {
    unit_attack(s, c, *att_id, Some(*hq_id), *dfe_id)
}

pub(crate) fn action_set_piece_attack(
    s: &GameState,
    c: &IssuedCommand,
    hq_id: &HqId,
    att_id: &UnitId,
    dfe_id: &UnitId,
) -> Result<ProposedAction, Error> {
    unit_attack(s, c, *att_id, Some(*hq_id), *dfe_id)
}

pub(crate) fn action_suppressive_fire(
    s: &GameState,
    c: &IssuedCommand,
    hq_id: &HqId,
    att_id: &UnitId,
    dfe_id: &UnitId,
) -> Result<ProposedAction, Error> {
    unit_attack(s, c, *att_id, Some(*hq_id), *dfe_id)
}

pub(crate) fn action_naval_assault(
    s: &GameState,
    c: &IssuedCommand,
    att_id: &UnitId,
    dfe_id: &UnitId,
) -> Result<ProposedAction, Error> {
    unit_attack(s, c, *att_id, None, *dfe_id)
}
