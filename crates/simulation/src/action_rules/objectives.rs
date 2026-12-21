//! Original phase-boundary objective policy. All changes live in the same
//! reversible transaction as the phase switch. No campaign writes.
use crate::{
    BattleOutcome, BattleResources, GameState, GoalStatus, SimulationError as Error,
    transition::{Change, StatePatch as Patch},
};
use uoc_domain::{DomainEvent, FactionId};
use uoc_scenario::scenario_rasters::battle::{Hold, Reward};

fn resolve(
    goal: &crate::BattleGoal,
    turn: u32,
    owned: bool,
    owner_phase: bool,
    final_phase: bool,
) -> GoalStatus {
    use GoalStatus::*;
    let deadline = goal.rule.deadline;
    let since = match goal.status {
        Achieved | Failed => return goal.status,
        Holding { since } if owned => since,
        _ if owned && owner_phase && turn <= deadline => turn,
        _ if final_phase || turn > deadline || (owner_phase && turn == deadline) => return Failed,
        _ => return Pending,
    };
    match goal.rule.hold {
        Hold::Capture => Achieved,
        Hold::ThroughEnd if final_phase => Achieved,
        Hold::Rounds(n) if owner_phase && turn.saturating_sub(since) >= n.saturating_sub(1) => Achieved,
        _ if final_phase => Failed,
        _ => Holding { since },
    }
}

/// These are in-battle conversions, not claims about campaign reward semantics.
fn grant(
    resources: &mut BattleResources,
    side: FactionId,
    reward: &Reward,
    events: &mut Vec<DomainEvent>,
) -> Result<(), Error> {
    match reward {
        Reward::Supply { .. } => {
            let value = resources.phase_supply_values.get_mut(&side)
                .ok_or(Error::InvalidPatch("reward lacks phase supply"))?;
            *value = value.saturating_add(10).min(100);
            events.push(DomainEvent::SupplyInvalidated);
        }
        Reward::Card { card_type, .. } if card_type == "truck_axis" || card_type == "truck_allies" => {
            resources.truck_queues.get_mut(&side)
                .ok_or(Error::InvalidPatch("reward lacks truck queue"))?.add(0, 1)?;
            events.push(DomainEvent::TrucksChanged { faction: side });
        }
        Reward::HqUpgrade => {
            let bonus = resources.command_bonus.entry(side).or_default();
            *bonus = bonus.checked_add(1).ok_or(Error::InvalidPatch("HQ bonus overflow"))?;
        }
        Reward::Specialist { spec_type } => {
            resources.specialist_reserves.entry(side).or_default().push(spec_type.clone());
        }
        Reward::Card { .. } => return Err(Error::UnsupportedAction("unresolved objective card".into())),
    }
    Ok(())
}

pub(super) fn settle(
    state: &GameState,
    final_phase: bool,
    patches: &mut Vec<Patch>,
    events: &mut Vec<DomainEvent>,
) -> Result<(), Error> {
    let before = state.battle_resources();
    if before.goals.is_empty() { return Ok(()); }
    let mut after = before.clone();
    let mut primary = Vec::new();
    let first = *state.turn_sequence.first().ok_or(Error::InvalidPhase)?;
    for (&id, goal) in &before.goals {
        let obj = state.objectives.get(&id).ok_or(Error::InvalidPatch("missing objective"))?;
        let player = obj.player_faction.ok_or(Error::InvalidPatch("missing objective faction"))?;
        let at = obj.at.ok_or(Error::InvalidPatch("missing objective position"))?;
        let owner = state.ownership.hex_owner.get(&at).ok_or(Error::InvalidPatch("missing ownership"))?;
        let status = resolve(goal, state.turn.turn, *owner == Some(player),
            state.turn.active_faction == player, final_phase);
        if status != goal.status {
            after.goals.get_mut(&id).ok_or(Error::InvalidPatch("missing goal"))?.status = status;
            if status == GoalStatus::Achieved && let Some(reward) = &goal.rule.reward {
                grant(&mut after, player, reward, events)?;
            }
        }
        if obj.primary && player == first {
            primary.push(status);
        }
    }
    if final_phase {
        // Without primary goals use all of the first side's positional goals.
        if primary.is_empty() {
            primary.extend(after.goals.iter().filter_map(|(id, g)| {
                (state.objectives.get(id)?.player_faction == Some(first)).then_some(g.status)
            }));
        }
        let won = if primary.is_empty() {
            !after.goals.values().all(|g| g.status == GoalStatus::Achieved)
        } else {
            primary.iter().all(|status| *status == GoalStatus::Achieved)
        };
        after.outcome = Some(if won { BattleOutcome::Victory } else { BattleOutcome::Defeat });
    }
    if after != *before {
        patches.push(Patch::BattleResources(Change { before: before.clone(), after }));
    }
    Ok(())
}
