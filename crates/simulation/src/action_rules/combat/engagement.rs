//! Bind targeting, authorization and staged draws to one battle snapshot.
use super::super::{orders, propose_patches, theater_asset};
use super::{
    AttackSource, Error, Field, IssuedCommand, Patch, ProposedAction, Reject, ResultOf, UnitState,
    add, capture, changed, draws, refresh, resolution, strays,
};
use crate::GameState;
use uoc_domain::{ActionKind::*, DomainEvent, HexId, UnitId};

pub(super) struct ValidatedCombat<'a> {
    field: Field<'a>,
    defender: &'a UnitState,
    at: HexId,
    attacker: Option<(&'a UnitState, HexId)>,
    exchange: resolution::Exchange,
    patches: Vec<Patch>,
    events: Vec<DomainEvent>,
}

impl<'a> ValidatedCombat<'a> {
    pub(super) fn validate(
        s: &'a GameState,
        c: &IssuedCommand,
        source: AttackSource,
        id: UnitId,
    ) -> ResultOf<Self> {
        let kind = c.action().kind();
        let missing = || Error::MissingActionInputs(kind);
        let orders = orders::inputs(s, c)?;
        let map = orders.combat.as_ref().ok_or_else(missing)?;
        let field = Field {
            s,
            map,
            orders,
            kind,
        };
        let (defender, at, cover) = field.defender(c, id)?;
        let defense = resolution::strength(defender, cover);
        let (rolls, rng) = draws(s, kind)?;
        let mut patches = vec![rng];
        let mut events = vec![
            DomainEvent::VisibilityInvalidated,
            DomainEvent::SupplyInvalidated,
        ];
        let (attacker, power) = match source {
            AttackSource::Unit { attacker: aid, hq } => {
                let (a, from) = field.attacker(c, aid, at)?;
                if let Some(h) = hq {
                    if a.hq != Some(h) {
                        return Err(Reject::UnitIneligible.into());
                    }
                    if let Some(debit) = orders::authorize(s, c, h, &[from])? {
                        patches.push(debit);
                        events.push(DomainEvent::HqChanged { hq: h });
                    }
                }
                if kind == NavalAssault {
                    patches.push(theater_asset::available(s, "naval_assault", missing)?.spend()?);
                }
                events.push(DomainEvent::CombatOccurred {
                    attacker: aid,
                    defender: id,
                });
                (Some((a, from)), resolution::attack_power(kind, a))
            }
            AttackSource::Support => {
                let (tag, power) = match kind {
                    AirAttack => ("air_attack", 30),
                    SaturationStrike => ("saturation_strike", 50),
                    FlyingArtillery => ("flying_artillery", 25),
                    NavalBombardment if map.coast.contains(&at) => ("naval_bombardment", 40),
                    _ => return Err(Reject::UnitIneligible.into()),
                };
                patches.push(theater_asset::available(s, tag, missing)?.spend()?);
                (None, power)
            }
        };
        let exchange = resolution::Exchange {
            kind,
            power,
            defense,
            rolls,
        };
        Ok(Self {
            field,
            defender,
            at,
            attacker,
            exchange,
            patches,
            events,
        })
    }

    pub(super) fn propose(self) -> ResultOf<ProposedAction> {
        let Self {
            field,
            defender,
            at,
            attacker,
            exchange,
            mut patches,
            mut events,
        } = self;
        let s = field.s;
        let map = field.map;
        let kind = field.kind;
        let faction = s.turn().active_faction;
        let id = defender.id;
        let resolution::Losses {
            unit: mut d,
            scattered,
        } = exchange.strike(defender)?;
        let stance = s.battle_resources.orders.defenses.get(&id);
        let guard = stance == Some(&Rearguard);
        let assault = resolution::allows_assault(kind);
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
        let mut overrun = false;
        if let Some((a, from)) = attacker {
            let resolution::Losses {
                unit: mut next,
                scattered: n,
            } = exchange.counterfire(a)?;
            if assault {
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
                    overrun = true;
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
        if !overrun || d.at.is_some() {
            strays(s, &mut patches, d.at.unwrap_or(at), d.faction, scattered)?;
        }
        patches.push(Patch::Unit {
            id,
            value: changed(defender, d),
        });
        refresh::prepare(s, map, propose_patches(s, patches, events)?)
    }
}
