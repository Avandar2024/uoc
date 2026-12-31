//! Movement domain: typed action handlers.
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use crate::transition::{Change, StatePatch as Patch};
use crate::{GameState, RuleRejection as Reject, SimulationError};
use uoc_domain::DomainEvent;
use uoc_domain::*;
pub(crate) fn action_move(
    state: &GameState,
    _command: &IssuedCommand,
    unit_id: &UnitId,
    route: &[HexId],
) -> Result<ProposedAction, SimulationError> {
    super::combat::move_unit(state, *unit_id, route)
}

pub(crate) fn action_enroute_unit(
    s: &GameState,
    c: &IssuedCommand,
    unit_id: &UnitId,
    uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    super::orders::arrive(s, c, *unit_id, *uv)
}
pub(crate) fn action_enroute_hq(
    s: &GameState,
    c: &IssuedCommand,
    hq_id: &HqId,
    uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    let hq = s.hqs.get(hq_id).ok_or(Reject::UnknownHq)?;
    if hq.faction != s.turn().active_faction {
        return Err(Reject::ForeignHq.into());
    }
    let input = super::orders::inputs(s, c)?;
    let mobility = input
        .mobility
        .get(hq_id)
        .ok_or_else(|| SimulationError::MissingActionInputs(c.action().kind()))?;
    if hq.at.is_some()
        || !mobility.enroute_land.contains(uv)
        || s.ownership().hex_owner.get(uv) != Some(&Some(hq.faction))
        || s.hqs.values().any(|x| x.at == Some(*uv))
        || !super::orders::positionable(s, c, *uv)?
    {
        return Err(Reject::InvalidArrival.into());
    }
    let mut after = hq.clone();
    after.at = Some(*uv);
    if !s.stragglers_complete || s.stragglers.contains_key(uv) {
        return Err(SimulationError::MissingActionInputs(c.action().kind()));
    }
    let mut resources = s.battle_resources().clone();
    resources.orders.disbanded.remove(hq_id);
    super::propose_patches(
        s,
        vec![
            Patch::Hq {
                id: *hq_id,
                value: Change {
                    before: Some(hq.clone()),
                    after: Some(after),
                },
            },
            Patch::battle_resources(Change {
                before: s.battle_resources().clone(),
                after: resources,
            }),
        ],
        vec![DomainEvent::HqChanged { hq: *hq_id }],
    )
}
pub(crate) fn action_naval_landing(
    _s: &GameState,
    _c: &IssuedCommand,
    _unit_id: &UnitId,
    _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_naval_landing"))
}
pub(crate) fn action_para_drop(
    _s: &GameState,
    _c: &IssuedCommand,
    _unit_id: &UnitId,
    _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_para_drop"))
}
