//! Original phase-boundary objective policy. All changes live in the same
//! reversible transaction as the phase switch. No campaign writes.
use crate::{
    BattleOutcome, BattleResources, GameState, GoalStatus, SimulationError as Error,
    transition::{Change, StatePatch as Patch},
};
use uoc_domain::{DomainEvent, FactionId};
use uoc_scenario::scenario_rasters::battle::{GoalCondition, Reward};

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
    match goal.rule.condition {
        GoalCondition::Capture => Achieved,
        GoalCondition::ThroughEnd if final_phase => Achieved,
        GoalCondition::Rounds(n)
            if owner_phase && turn.saturating_sub(since) >= n.saturating_sub(1) =>
        {
            Achieved
        }
        _ if final_phase => Failed,
        _ => Holding { since },
    }
}

/// These are in-battle conversions, not claims about campaign reward semantics.
fn grant(
    resources: &mut BattleResources,
    side: FactionId,
    first: FactionId,
    reward: &Reward,
    events: &mut Vec<DomainEvent>,
) -> Result<(), Error> {
    match reward {
        // Achievement is reversible with the goal. Export only after completion.
        Reward::Token { token } => {
            if token.is_empty() {
                return Err(Error::InvalidPatch("empty objective token"));
            }
        }
        Reward::Prestige { prestige } => {
            let amount = i64::from(*prestige);
            let total = resources.objective_prestige.entry(side).or_default();
            *total = total
                .checked_add(amount)
                .ok_or(Error::InvalidPatch("objective prestige overflow"))?;
            if side == first
                && let Some(budget) = resources.cards.as_mut()
            {
                budget.prestige = budget
                    .prestige
                    .checked_add(amount)
                    .ok_or(Error::InvalidPatch("battle budget overflow"))?;
            }
        }
        Reward::Supply { .. } => {
            let value = resources
                .phase_supply_values
                .get_mut(&side)
                .ok_or(Error::InvalidPatch("reward lacks phase supply"))?;
            *value = value.saturating_add(10).min(100);
            events.push(DomainEvent::SupplyInvalidated);
        }
        Reward::Truck => {
            resources
                .truck_queues
                .get_mut(&side)
                .ok_or(Error::InvalidPatch("reward lacks truck queue"))?
                .add(0, 1)?;
            events.push(DomainEvent::TrucksChanged { faction: side });
        }
        Reward::HqUpgrade => {
            let bonus = resources.command_bonus.entry(side).or_default();
            *bonus = bonus
                .checked_add(1)
                .ok_or(Error::InvalidPatch("HQ bonus overflow"))?;
        }
        Reward::Specialist { spec_type } => {
            resources
                .specialist_reserves
                .entry(side)
                .or_default()
                .push(spec_type.clone());
        }
        Reward::DeckCard(card) if side == first => {
            let budget = resources
                .cards
                .as_mut()
                .ok_or(Error::InvalidPatch("missing objective deck"))?;
            let position = (1..=budget.deck.len() + 1)
                .map(uoc_domain::CardPosition)
                .find(|pos| !budget.deck.contains_key(pos))
                .ok_or(Error::InvalidPatch("no free objective card position"))?;
            budget.deck.insert(
                position,
                crate::BattleDeckCard {
                    card_type: uoc_domain::CardTypeTag(card.card_type.clone()),
                    meta_type: card.meta_type.clone(),
                    persistent: card.persistent,
                    reward: card.reward.clone(),
                    secondary_reward: card.secondary_reward.clone(),
                    unit: card.unit,
                    used: false,
                    is_free: true,
                    recoup: card.recoup,
                },
            );
            events.push(DomainEvent::CardDeckChanged);
        }
        Reward::DeckCard(_) | Reward::Card { .. } => {
            return Err(Error::UnsupportedAction("unresolved objective card".into()));
        }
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
    if before.goals.is_empty() {
        return Ok(());
    }
    let mut after = before.clone();
    let mut primary = Vec::new();
    let first = *state.turn_sequence.first().ok_or(Error::InvalidPhase)?;
    for (&id, goal) in &before.goals {
        let obj = state
            .objectives
            .get(&id)
            .ok_or(Error::InvalidPatch("missing objective"))?;
        let player = obj
            .player_faction
            .ok_or(Error::InvalidPatch("missing objective faction"))?;
        let status = if goal.rule.condition == GoalCondition::UnitKill {
            let target = before
                .kill_targets
                .get(&id)
                .and_then(|unit| state.units.get(unit))
                .ok_or(Error::InvalidPatch("missing unit kill target"))?;
            // Combat retains a destroyed unit record. Suppression or a missing
            // position alone does not imply a kill.
            match goal.status {
                GoalStatus::Achieved | GoalStatus::Failed => goal.status,
                GoalStatus::Holding { .. } => {
                    return Err(Error::InvalidPatch("unit kill cannot hold"));
                }
                GoalStatus::Pending
                    if state.turn.turn <= goal.rule.deadline
                        && target.at.is_none()
                        && target.active_steps == 0
                        && target.suppressed_steps == 0 =>
                {
                    GoalStatus::Achieved
                }
                GoalStatus::Pending
                    if final_phase
                        || state.turn.turn > goal.rule.deadline
                        || (state.turn.turn == goal.rule.deadline
                            && state.turn_sequence.last() == Some(&state.turn.active_faction)) =>
                {
                    GoalStatus::Failed
                }
                GoalStatus::Pending => GoalStatus::Pending,
            }
        } else {
            let at = obj
                .at
                .ok_or(Error::InvalidPatch("missing objective position"))?;
            let owner = state
                .ownership
                .hex_owner
                .get(&at)
                .ok_or(Error::InvalidPatch("missing ownership"))?;
            resolve(
                goal,
                state.turn.turn,
                *owner == Some(player),
                state.turn.active_faction == player,
                final_phase,
            )
        };
        if status != goal.status {
            after
                .goals
                .get_mut(&id)
                .ok_or(Error::InvalidPatch("missing goal"))?
                .status = status;
            if status == GoalStatus::Achieved
                && let Some(reward) = &goal.rule.reward
            {
                grant(&mut after, player, first, reward, events)?;
            }
        }
        if obj.primary && player == first {
            primary.push(status);
        }
    }
    if final_phase {
        // Without primary goals use all of the first side's goals.
        if primary.is_empty() {
            primary.extend(after.goals.iter().filter_map(|(id, g)| {
                (state.objectives.get(id)?.player_faction == Some(first)).then_some(g.status)
            }));
        }
        let won = if primary.is_empty() {
            !after
                .goals
                .values()
                .all(|g| g.status == GoalStatus::Achieved)
        } else {
            primary.iter().all(|status| *status == GoalStatus::Achieved)
        };
        after.outcome = Some(if won {
            BattleOutcome::Victory
        } else {
            BattleOutcome::Defeat
        });
    }
    if after != *before {
        patches.push(Patch::battle_resources(Change {
            before: before.clone(),
            after,
        }));
    }
    Ok(())
}
