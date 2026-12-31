//! Headquarters domain: typed action handlers.
use crate::rules::ProposedAction;
use crate::session::IssuedCommand;
use crate::transition::{Change, StatePatch as Patch};
use crate::{GameState, RuleRejection as Reject, SimulationError};
use uoc_domain::DomainEvent;
use uoc_domain::*;

/// Resolve against the previous supply and movement values before clearing
/// moved (Game.set_hqs_data, game.py:1549-1566).
pub(super) fn refresh_orders(
    resources: &mut crate::BattleResources,
    hq: &mut crate::HqState,
    turn: u32,
    supplied: bool,
    rng: &mut crate::DeterministicRandomState,
    map: &uoc_spatial::HexMap,
) -> Result<bool, SimulationError> {
    let mut changed =
        super::hq_recovery::refresh(&mut resources.orders, hq, turn, supplied, rng, map)?;
    if supplied {
        changed |= recover_supplied(resources, hq, turn)?;
        changed |= super::force_pool::advance_supplied(resources, hq.id);
    }
    if let Some(inputs) = resources.orders.inputs.as_mut()
        && inputs.mobility.get(&hq.id).is_some_and(|m| m.moved)
        && let Some(mobility) = std::sync::Arc::make_mut(inputs).mobility.get_mut(&hq.id)
    {
        mobility.moved = false;
        changed = true;
    }
    Ok(changed)
}

/// Host-supplied movement terms lack branch identities, so they only
/// support full recovery. Imported branch groups use hq_recovery instead.
fn recover_supplied(
    resources: &mut crate::BattleResources,
    hq: &mut crate::HqState,
    turn: u32,
) -> Result<bool, SimulationError> {
    let orders = &mut resources.orders;
    let Some(levels) = orders.recovery_levels.get(&hq.id) else {
        return Ok(false);
    };
    if turn <= 1 || hq.at.is_none() || hq.supply != uoc_domain::SupplyLevel::Full.get() {
        return Ok(false);
    }
    let inputs = orders.inputs.as_mut().ok_or(SimulationError::InvalidPatch(
        "missing order inputs for HQ recovery",
    ))?;
    if inputs.mobility.get(&hq.id).is_some_and(|m| m.moved) {
        return Ok(false);
    }
    for (&kind, &full) in levels {
        if full > uoc_domain::MAX_HQ_BRANCH_LEVEL
            || !inputs
                .terms
                .get(&(hq.id, kind))
                .is_some_and(|t| t.level <= full)
        {
            return Err(SimulationError::InvalidPatch("invalid HQ recovery level"));
        }
    }
    let inputs = std::sync::Arc::make_mut(inputs);
    for (&kind, &full) in levels {
        let term = inputs
            .terms
            .get_mut(&(hq.id, kind))
            .ok_or(SimulationError::InvalidPatch("missing HQ recovery term"))?;
        term.level = full;
        if kind == ActionKind::MotorPool
            && let Some((current, _)) = &mut hq.motor_pool_branch
        {
            *current = full;
        }
    }
    orders.recovery_levels.remove(&hq.id);
    Ok(true)
}

/// `Game.action_hq_move(self, hq_id, uv)`, decompiled_game.py:911.
pub(crate) fn action_hq_move(
    state: &GameState,
    command: &IssuedCommand,
    hq_id: &HqId,
    uv: &HexId,
) -> Result<ProposedAction, SimulationError> {
    let hq = super::orders::phasing(state, *hq_id)?;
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
    let (after, resources) = resolve_move(
        hq,
        *uv,
        state.turn().phase_kind,
        mobility,
        state.battle_resources(),
    )?;
    let patches = vec![
        Patch::Hq {
            id: *hq_id,
            value: Change {
                before: Some(hq.clone()),
                after: Some(after),
            },
        },
        Patch::battle_resources(Change {
            before: state.battle_resources().clone(),
            after: resources,
        }),
    ];
    super::propose_patches(state, patches, vec![DomainEvent::HqChanged { hq: *hq_id }])
}

/// Suppression and its recovery target belong to the same staged move.
fn resolve_move(
    hq: &crate::HqState,
    destination: HexId,
    phase: PhaseKind,
    mobility: &crate::HqMobility,
    before: &crate::BattleResources,
) -> Result<(crate::HqState, crate::BattleResources), SimulationError> {
    let mut after = hq.clone();
    after.at = Some(destination);
    after.command_points = 0;
    let mut resources = before.clone();
    let hq_id = &hq.id;
    let order_inputs = std::sync::Arc::make_mut(
        resources
            .orders
            .inputs
            .as_mut()
            .ok_or(SimulationError::MissingActionInputs(ActionKind::HqMove))?,
    );
    if phase != PhaseKind::Deployment {
        for (&kind, &level) in &mobility.suppressed_levels {
            let term = order_inputs
                .terms
                .get_mut(&(*hq_id, kind))
                .ok_or(SimulationError::MissingActionInputs(ActionKind::HqMove))?;
            if level > term.level {
                return Err(SimulationError::InvalidPatch(
                    "suppression increased HQ level",
                ));
            }
            if level < term.level {
                resources
                    .orders
                    .recovery_levels
                    .entry(*hq_id)
                    .or_default()
                    .entry(kind)
                    .or_insert(term.level);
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
    Ok((after, resources))
}

// HQ._reorg (entities/hq.py:210-221) and Game.disband_hq (game.py:1174-1177).
// Only mutate the proposal's private resource copy.
fn reorganized(
    hq: &crate::HqState,
    resources: &mut crate::BattleResources,
    disbanded_turn: u32,
) -> Result<crate::HqState, SimulationError> {
    let hq_id = &hq.id;
    let input = std::sync::Arc::make_mut(
        resources
            .orders
            .inputs
            .as_mut()
            .ok_or(SimulationError::InvalidPatch("missing HQ order inputs"))?,
    );
    let mut after = hq.clone();
    after.at = None;
    after.force_pool.clear();
    after.supply = uoc_domain::SupplyLevel::Full.get();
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
    resources.orders.branches.remove(hq_id);
    resources.orders.recovery_levels.remove(hq_id);
    resources.orders.disbanded.insert(*hq_id, disbanded_turn);
    Ok(after)
}

/// Only called for an incoming, placed HQ outside the routed supply field.
/// HQ.apply_supply (hq.py:234-263) clears the pool before shedding on reorg.
/// On the first loss to zero only ordinary steps can produce stragglers
/// (hq.py:307-335,338-341 and stragglers_changes.py:284-290).
pub(super) fn outage(
    hq: &crate::HqState,
    resources: &mut crate::BattleResources,
    turn: u32,
) -> Result<Option<crate::HqState>, SimulationError> {
    if hq.supply == 0 {
        let previous = turn.checked_sub(1).ok_or(SimulationError::InvalidPatch(
            "HQ reorganization before turn one",
        ))?;
        let mut next = reorganized(hq, resources, previous)?;
        next.command_points = next.max_cp;
        return Ok(Some(next));
    }
    if hq.supply == 1 {
        let pool = resources
            .orders
            .inputs
            .as_ref()
            .and_then(|inputs| inputs.pools.get(&hq.id));
        if !hq.force_pool.is_empty()
            || pool.is_some_and(|slots| {
                slots
                    .values()
                    .flatten()
                    .any(|row| matches!(row.item, crate::StoreItem::Step))
            })
        {
            return Err(SimulationError::NotImplemented("HQ straggler distribution"));
        }
        if pool.is_some_and(|slots| !slots.is_empty())
            && let Some(inputs) = resources.orders.inputs.as_mut()
            && let Some(slots) = std::sync::Arc::make_mut(inputs).pools.get_mut(&hq.id)
        {
            slots.clear();
        }
    }
    Ok(None)
}

/// `Game.action_hq_reorg(self, hq_id)`, decompiled_game.py:914.
pub(crate) fn action_hq_reorg(
    state: &GameState,
    command: &IssuedCommand,
    hq_id: &HqId,
) -> Result<ProposedAction, SimulationError> {
    let hq = super::orders::phasing(state, *hq_id)?;
    super::orders::inputs(state, command)?;
    if hq.at.is_none() || state.battle_resources.orders.disbanded.contains_key(hq_id) {
        return Err(Reject::HqActionUnavailable.into());
    }
    if !state.stragglers_complete || !state.stragglers.is_empty() {
        return Err(SimulationError::MissingActionInputs(
            command.action().kind(),
        ));
    }
    let mut resources = state.battle_resources().clone();
    let after = reorganized(hq, &mut resources, state.turn().turn)?;
    let patches = vec![
        Patch::Hq {
            id: *hq_id,
            value: Change {
                before: Some(hq.clone()),
                after: Some(after),
            },
        },
        Patch::battle_resources(Change {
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
