//! Headquarters domain: typed action handlers.
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use crate::transition::{Change, StatePatch as Patch};
use crate::{GameState, RuleRejection as Reject, SimulationError};
use uoc_domain::DomainEvent;
use uoc_domain::*;

/// `Game.action_hq_move(self, hq_id, uv)`, decompiled_game.py:911.
pub(crate) fn action_hq_move(
    state: &GameState,
    command: &IssuedCommand,
    hq_id: &HqId,
    uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    let hq = state.hqs.get(hq_id).ok_or(Reject::UnknownHq)?;
    if hq.faction != state.turn().active_faction {
        return Err(Reject::ForeignHq.into());
    }
    let input = super::orders::inputs(state, command)?;
    let mobility = input
        .mobility
        .get(hq_id)
        .ok_or_else(|| SimulationError::MissingActionInputs(command.action().kind()))?;
    if hq.at.is_none() || mobility.moved || !mobility.destinations.contains(uv) {
        return Err(Reject::HqActionUnavailable.into());
    }
    if hq.at == Some(*uv)
        || state.hqs.values().any(|h| h.at == Some(*uv))
        || state.ownership().hex_owner.get(uv) != Some(&Some(hq.faction))
        || !super::orders::positionable(state, command, *uv)?
    {
        return Err(Reject::IllegalRoute.into());
    }
    if !state.stragglers_complete || state.stragglers.contains_key(uv) || state.revision() != 0 {
        return Err(SimulationError::MissingActionInputs(
            command.action().kind(),
        ));
    }
    let mut after = hq.clone();
    after.at = Some(*uv);
    after.command_points = 0;
    let mut resources = state.battle_resources().clone();
    let mut order_inputs = input.clone();
    if state.turn().phase_kind != PhaseKind::Deployment {
        for (&kind, &level) in &mobility.suppressed_levels {
            let term = order_inputs.terms.get_mut(&(*hq_id, kind)).ok_or(
                SimulationError::MissingActionInputs(command.action().kind()),
            )?;
            if level > term.level {
                return Err(SimulationError::InvalidPatch(
                    "suppression increased HQ level",
                ));
            }
            term.level = level;
            if kind == ActionKind::MotorPool
                && let Some((current, _)) = &mut after.motor_pool_branch
            {
                *current = level;
            }
        }
    }
    if let Some(m) = order_inputs.mobility.get_mut(hq_id) {
        m.moved = true;
    }
    resources.orders.inputs = Some(std::sync::Arc::new(order_inputs));
    let patches = vec![
        Patch::Hq {
            id: *hq_id,
            value: Change {
                before: Some(hq.clone()),
                after: Some(after),
            },
        },
        Patch::BattleResources(Change {
            before: state.battle_resources().clone(),
            after: resources,
        }),
    ];
    super::propose_patches(state, patches, vec![DomainEvent::HqChanged { hq: *hq_id }])
}

/// `Game.action_hq_reorg(self, hq_id)`, decompiled_game.py:914.
pub(crate) fn action_hq_reorg(
    state: &GameState,
    command: &IssuedCommand,
    hq_id: &HqId,
) -> Result<ProposedAction, SimulationError> {
    let hq = state.hqs.get(hq_id).ok_or(Reject::UnknownHq)?;
    if hq.faction != state.turn().active_faction {
        return Err(Reject::ForeignHq.into());
    }
    let mut input = super::orders::inputs(state, command)?.clone();
    if hq.at.is_none() || state.battle_resources.orders.disbanded.contains_key(hq_id) {
        return Err(Reject::HqActionUnavailable.into());
    }
    let mut after = hq.clone();
    after.at = None;
    after.force_pool.clear();
    after.supply = 3;
    if !state.stragglers_complete || !state.stragglers.is_empty() {
        return Err(SimulationError::MissingActionInputs(
            command.action().kind(),
        ));
    }
    after.command_points = after.command_points.saturating_sub(2).max(after.max_cp);
    if let Some((level, _)) = &mut after.motor_pool_branch {
        *level = 0;
    }
    for ((id, _), term) in &mut input.terms {
        if id == hq_id {
            term.level = 0;
        }
    }
    input.upgrades.remove(hq_id);
    if let Some(pool) = input.pools.get_mut(hq_id) {
        pool.clear();
    }
    if let Some(m) = input.mobility.get_mut(hq_id) {
        m.moved = false;
        m.destinations.clear();
    }
    let mut resources = state.battle_resources().clone();
    resources.orders.disbanded.insert(*hq_id, state.turn().turn);
    resources.orders.inputs = Some(std::sync::Arc::new(input));
    let patches = vec![
        Patch::Hq {
            id: *hq_id,
            value: Change {
                before: Some(hq.clone()),
                after: Some(after),
            },
        },
        Patch::BattleResources(Change {
            before: state.battle_resources().clone(),
            after: resources,
        }),
    ];
    super::propose_patches(state, patches, vec![DomainEvent::HqChanged { hq: *hq_id }])
}

/// `Game.action_hq_upgrade(self, hq_id, desc)`, decompiled_game.py:917.
pub(crate) fn action_hq_upgrade(
    state: &GameState,
    command: &IssuedCommand,
    hq_id: &HqId,
    desc: &UpgradeDescription,
) -> Result<ProposedAction, SimulationError> {
    super::orders::upgrade(state, command, *hq_id, desc)
}

/// `Game.action_entrenchment(self, hq_id, unit_id)`, decompiled_game.py:935.
pub(crate) fn action_entrenchment(
    state: &GameState,
    command: &IssuedCommand,
    hq_id: &HqId,
    unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    super::orders::unit_order(state, command, *hq_id, *unit_id)
}

/// `Game.action_no_retreat(self, hq_id, unit_id)`, decompiled_game.py:956.
pub(crate) fn action_no_retreat(
    state: &GameState,
    command: &IssuedCommand,
    hq_id: &HqId,
    unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    super::orders::unit_order(state, command, *hq_id, *unit_id)
}

/// `Game.action_rearguard(self, hq_id, unit_id)`, decompiled_game.py:959.
pub(crate) fn action_rearguard(
    state: &GameState,
    command: &IssuedCommand,
    hq_id: &HqId,
    unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    super::orders::unit_order(state, command, *hq_id, *unit_id)
}

/// `Game.action_elastic_defense(self, hq_id, unit_id)`, decompiled_game.py:962.
pub(crate) fn action_elastic_defense(
    state: &GameState,
    command: &IssuedCommand,
    hq_id: &HqId,
    unit_id: &UnitId,
) -> Result<ProposedAction, SimulationError> {
    super::orders::unit_order(state, command, *hq_id, *unit_id)
}

/// `Game.action_recon_in_force(self, hq_id, unit_id, uv)`, decompiled_game.py:965.
/// The signature is confirmed; rule semantics remain unverified.
pub(crate) fn action_recon_in_force(
    _state: &GameState,
    _command: &IssuedCommand,
    _hq_id: &HqId,
    _unit_id: &UnitId,
    _uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    Err(SimulationError::NotImplemented("action_recon_in_force"))
}
