//! Authorization is local to one placed, attached unit and one command.
use super::super::{living_unit, propose_patches};
use super::{
    Change, Debit, Error, GameState, IssuedCommand, Patch, ProposedAction, Reject,
    authorized_debit, inputs, spending_effects, unit,
};
use crate::{OrderInputs, UnitState};
use uoc_domain::*;

pub(super) struct AuthorizedUnitOrder<'a> {
    state: &'a GameState,
    unit: &'a UnitState,
    at: HexId,
    hq: HqId,
    kind: ActionKind,
    data: &'a OrderInputs,
    debit: Option<Debit>,
}

impl<'a> AuthorizedUnitOrder<'a> {
    pub(super) fn check(
        s: &'a GameState,
        c: &IssuedCommand,
        h: HqId,
        id: UnitId,
    ) -> Result<Self, Error> {
        let u = living_unit(s, id)?;
        let at = u.at.ok_or(Reject::UnitIneligible)?;
        let debit = authorized_debit(s, c, h, &[at])?;
        if u.hq != Some(h) {
            return Err(Reject::UnitIneligible.into());
        }
        Ok(Self {
            state: s,
            unit: u,
            at,
            hq: h,
            kind: c.action().kind(),
            data: inputs(s, c)?,
            debit,
        })
    }

    pub(super) fn propose(self) -> Result<ProposedAction, Error> {
        let Self {
            state: s,
            unit: before,
            at,
            hq,
            kind,
            data,
            debit,
        } = self;
        let resolved = unit::resolve(
            before,
            hq,
            at,
            kind,
            s.turn().phase_kind,
            data,
            &s.battle_resources.orders,
        )?;
        use unit::OrderUpdate;
        let id = before.id;
        let (mut patches, mut events) = spending_effects(debit);
        patches.push(Patch::Unit {
            id,
            value: Change {
                before: Some(before.clone()),
                after: Some(resolved.unit),
            },
        });
        match resolved.update {
            OrderUpdate::MotorPool => events.push(DomainEvent::UnitMotorPoolChanged { unit: id }),
            OrderUpdate::SupplyDump => patches.push(Patch::SupplyDump {
                id,
                value: Change {
                    before: false,
                    after: true,
                },
            }),
            OrderUpdate::Entrench => patches.push(Patch::Entrenched {
                id,
                value: Change {
                    before: false,
                    after: true,
                },
            }),
            OrderUpdate::Defense(kind) => patches.push(Patch::DefenseOrder {
                id,
                value: Change {
                    before: s.battle_resources.orders.defenses.get(&id).copied(),
                    after: Some(kind),
                },
            }),
        }
        propose_patches(s, patches, events)
    }
}
