//! Intentional separate handlers, rather than monolithic execute() or ad-hoc ECS systems.
use crate::session::IssuedCommand;
use crate::state::ActionRecord;
use crate::transition::{Change, StateDelta, StatePatch, apply_delta};
use crate::{GameState, SimulationError, Transition};
use uoc_domain::{ActionAccess, ActionPhaseFamily, DomainEvent, GameAction, PhaseKind};

/// How a committed action affects legacy `ar_list`.
/// Source: `Game.apply_action_record` appends, then the action's `apply` may clear it
/// (`EndTurn`/`EndDeployment` do; ordinary actions do not). Ordinal still increments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HistoryEffect {
    /// Append one record using the pre-command ordinal.
    Record,
    Clear,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProposedAction {
    pub delta: StateDelta,
    pub events: Vec<DomainEvent>,
    pub history: HistoryEffect,
}

/// General phase-family check only; per-action eligibility requires confirmed rules.
pub(crate) fn validate_phase(
    state: &GameState,
    action: &GameAction,
) -> Result<(), SimulationError> {
    let actual = state.turn().phase_kind;
    // Source decorators reject every action once `game.completed` is true.
    if actual == PhaseKind::Completed {
        return Err(SimulationError::InvalidPhase);
    }
    let valid = match action.allowed_phase_family() {
        ActionPhaseFamily::DeploymentOnly => actual == PhaseKind::Deployment,
        ActionPhaseFamily::StartTurnOnly => actual == PhaseKind::AwaitingTurnStart,
        ActionPhaseFamily::DeploymentOrPlaying => {
            matches!(actual, PhaseKind::Deployment | PhaseKind::Playing)
        }
        ActionPhaseFamily::PlayingOnly => actual == PhaseKind::Playing,
    };
    if valid {
        Ok(())
    } else {
        Err(SimulationError::InvalidPhase)
    }
}

/// A pure preparation step may inspect state but must never mutate it.
pub(crate) trait RuleHandler {
    fn propose(
        &self,
        state: &GameState,
        command: &IssuedCommand,
    ) -> Result<ProposedAction, SimulationError>;
}
#[path = "action_rules/mod.rs"]
pub(crate) mod action_rules;
pub(crate) struct LegacyRulesUnderReconstruction;
impl RuleHandler for LegacyRulesUnderReconstruction {
    fn propose(
        &self,
        state: &GameState,
        command: &IssuedCommand,
    ) -> Result<ProposedAction, SimulationError> {
        // EXHAUSTIVE: adding a GameAction variant requires adding a routed, typed stub.
        match command.action() {
            GameAction::DeploymentStart => {
                action_rules::deployment::deployment_start(state, command)
            }
            GameAction::DeploymentEnd => action_rules::deployment::deployment_end(state, command),
            GameAction::StoreDeployUnit {
                unit_id,
                fp_identifier,
            } => action_rules::deployment::deployment_store_deploy_to_unit(
                state,
                command,
                unit_id,
                fp_identifier,
            ),
            GameAction::EliteStoreDeployUnit {
                unit_id,
                fp_identifier,
            } => action_rules::deployment::action_elite_store_deploy_to_unit(
                state,
                command,
                unit_id,
                fp_identifier,
            ),
            GameAction::StartTurn { complete } => {
                action_rules::lifecycle::action_start_turn(state, command, complete)
            }
            GameAction::EndTurn => action_rules::lifecycle::action_end_turn(state, command),
            GameAction::EndGame => action_rules::lifecycle::action_end_game(state, command),
            GameAction::Surrender => action_rules::lifecycle::action_surrender_game(state, command),
            GameAction::DebugEndGame { objectives } => {
                action_rules::lifecycle::action_debug_end_game(state, command, objectives)
            }
            GameAction::Move { unit_id, route } => {
                action_rules::movement::action_move(state, command, unit_id, route)
            }
            GameAction::Combat { att_id, dfe_id } => {
                action_rules::combat::action_combat(state, command, att_id, dfe_id)
            }
            GameAction::DeployTruck { uv } => {
                action_rules::logistics::action_deploy_truck(state, command, uv)
            }
            GameAction::ReorganizeTruck { uv } => {
                action_rules::logistics::action_reorg_truck(state, command, uv)
            }
            GameAction::SetTrucks { trucks } => {
                action_rules::logistics::action_set_trucks(state, command, trucks)
            }
            GameAction::EnrouteUnit { unit_id, uv } => {
                action_rules::movement::action_enroute_unit(state, command, unit_id, uv)
            }
            GameAction::EnrouteHq { hq_id, uv } => {
                action_rules::movement::action_enroute_hq(state, command, hq_id, uv)
            }
            GameAction::HqMove { hq_id, uv } => {
                action_rules::headquarters::action_hq_move(state, command, hq_id, uv)
            }
            GameAction::HqReorganize { hq_id } => {
                action_rules::headquarters::action_hq_reorg(state, command, hq_id)
            }
            GameAction::HqUpgrade { hq_id, desc } => {
                action_rules::headquarters::action_hq_upgrade(state, command, hq_id, desc)
            }
            GameAction::BridgeRepair { hq_id, uvt } => {
                action_rules::infrastructure::action_bridge_repair(state, command, hq_id, uvt)
            }
            GameAction::BridgeDestroy { hq_id, uvt } => {
                action_rules::infrastructure::action_bridge_destroy(state, command, hq_id, uvt)
            }
            GameAction::BridgeCreate { hq_id, uvt } => {
                action_rules::infrastructure::action_bridge_create(state, command, hq_id, uvt)
            }
            GameAction::RiverCrossing { hq_id, unit_id, uv } => {
                action_rules::infrastructure::action_river_crossing(
                    state, command, hq_id, unit_id, uv,
                )
            }
            GameAction::AssaultCrossing {
                hq_id,
                att_id,
                dfe_id,
            } => {
                action_rules::combat::action_assault_crossing(state, command, hq_id, att_id, dfe_id)
            }
            GameAction::Entrench { hq_id, unit_id } => {
                action_rules::headquarters::action_entrenchment(state, command, hq_id, unit_id)
            }
            GameAction::EmergencySupply { hq_id, unit_id } => {
                action_rules::logistics::action_supply_emergency(state, command, hq_id, unit_id)
            }
            GameAction::MotorPool { hq_id, unit_id } => {
                action_rules::logistics::action_motor_pool(state, command, hq_id, unit_id)
            }
            GameAction::SupplyDump { hq_id, unit_id } => {
                action_rules::logistics::action_supply_dump(state, command, hq_id, unit_id)
            }
            GameAction::Pindown {
                hq_id,
                att_id,
                dfe_id,
            } => action_rules::combat::action_pindown(state, command, hq_id, att_id, dfe_id),
            GameAction::SetPieceAttack {
                hq_id,
                att_id,
                dfe_id,
            } => {
                action_rules::combat::action_set_piece_attack(state, command, hq_id, att_id, dfe_id)
            }
            GameAction::SuppressiveFire {
                hq_id,
                att_id,
                dfe_id,
            } => {
                action_rules::combat::action_suppressive_fire(state, command, hq_id, att_id, dfe_id)
            }
            GameAction::NoRetreat { hq_id, unit_id } => {
                action_rules::headquarters::action_no_retreat(state, command, hq_id, unit_id)
            }
            GameAction::Rearguard { hq_id, unit_id } => {
                action_rules::headquarters::action_rearguard(state, command, hq_id, unit_id)
            }
            GameAction::ElasticDefense { hq_id, unit_id } => {
                action_rules::headquarters::action_elastic_defense(state, command, hq_id, unit_id)
            }
            GameAction::ReconInForce { hq_id, unit_id, uv } => {
                action_rules::headquarters::action_recon_in_force(
                    state, command, hq_id, unit_id, uv,
                )
            }
            GameAction::Deploy {
                hq_id,
                unit_id,
                fp_identifier,
            } => action_rules::reinforcements::action_deploy(
                state,
                command,
                hq_id,
                unit_id,
                fp_identifier,
            ),
            GameAction::Reorg {
                hq_id,
                unit_id,
                fp_identifier,
            } => action_rules::reinforcements::action_reorg(
                state,
                command,
                hq_id,
                unit_id,
                fp_identifier,
            ),
            GameAction::Transfer {
                hq_id,
                from_unit_id,
                to_unit_id,
                fp_identifier,
            } => action_rules::reinforcements::action_transfer(
                state,
                command,
                hq_id,
                from_unit_id,
                to_unit_id,
                fp_identifier,
            ),
            GameAction::SecurityUnit {
                hq_id,
                nationality,
                uv,
                steps,
                name_brief,
                name_full,
            } => action_rules::reinforcements::action_security_unit(
                state,
                command,
                hq_id,
                nationality,
                uv,
                steps,
                name_brief,
                name_full,
            ),
            GameAction::AirAttack { dfe_id } => {
                action_rules::air_naval_support::action_air_attack(state, command, dfe_id)
            }
            GameAction::SaturationStrike { dfe_id } => {
                action_rules::air_naval_support::action_saturation_strike(state, command, dfe_id)
            }
            GameAction::FlyingArtillery { dfe_id } => {
                action_rules::air_naval_support::action_flying_artillery(state, command, dfe_id)
            }
            GameAction::PrecisionBombing { uv, uvt } => {
                action_rules::air_naval_support::action_precision_bombing(state, command, uv, uvt)
            }
            GameAction::NavalBombardment { dfe_id } => {
                action_rules::air_naval_support::action_naval_bombardment(state, command, dfe_id)
            }
            GameAction::AirSupply { unit_id } => {
                action_rules::logistics::action_air_supply(state, command, unit_id)
            }
            GameAction::LongRangeRecon { uv } => {
                action_rules::air_naval_support::action_long_range_recon(state, command, uv)
            }
            GameAction::NavalLanding { unit_id, uv } => {
                action_rules::movement::action_naval_landing(state, command, unit_id, uv)
            }
            GameAction::NavalAssault { att_id, dfe_id } => {
                action_rules::combat::action_naval_assault(state, command, att_id, dfe_id)
            }
            GameAction::ParaDrop { unit_id, uv } => {
                action_rules::movement::action_para_drop(state, command, unit_id, uv)
            }
            GameAction::RecoupCard { position } => {
                action_rules::cards::action_recoup_card(state, command, position)
            }
            GameAction::ChangeCardPosition {
                from_position,
                to_position,
            } => action_rules::cards::action_change_card_position(
                state,
                command,
                from_position,
                to_position,
            ),
            GameAction::AddPendingCard {
                position,
                card_type,
                unit_id,
            } => action_rules::cards::action_add_pending_card(
                state, command, position, card_type, unit_id,
            ),
            GameAction::PlayCard { position } => {
                action_rules::cards::action_play_card(state, command, position)
            }
            GameAction::CardTruck { position, hq_id } => {
                action_rules::cards::action_card_truck(state, command, position, hq_id)
            }
            GameAction::CardPowerHq { position, hq_id } => {
                action_rules::cards::action_power_hq(state, command, position, hq_id)
            }
            GameAction::CardEliteStore { position } => {
                action_rules::cards::action_card_elite_store(state, command, position)
            }
            GameAction::CardEspionage { position } => {
                action_rules::cards::action_card_espionage(state, command, position)
            }
            GameAction::CardArtyPrep { position } => {
                action_rules::cards::action_card_arty_prep(state, command, position)
            }
            GameAction::CardSabotage { position, uv, uvt } => {
                action_rules::cards::action_card_sabotage(state, command, position, uv, uvt)
            }
            GameAction::TacticalNavalLanding { position, uv } => {
                action_rules::cards::action_tactical_naval_landing(state, command, position, uv)
            }
            GameAction::TacticalNavalAssault { position, dfe_id } => {
                action_rules::cards::action_tactical_naval_assault(state, command, position, dfe_id)
            }
            GameAction::TacticalNavalInFog { position, uv } => {
                action_rules::cards::action_tactical_naval_in_fow(state, command, position, uv)
            }
            GameAction::TacticalParaDrop { position, uv } => {
                action_rules::cards::action_tactical_para_drop(state, command, position, uv)
            }
        }
    }
}

/// Only this module can mint the `Validated` type. A raw intent cannot
/// accidentally reach the rule handler without passing the gate.
struct Validated {
    command: IssuedCommand,
}

// Gamelike.phasing_faction is turn_seq[phase] (decompiled_gamelike.py:218).
// A mismatched cached faction is a broken scheduler invariant, not a seat denial.
fn validate_turn(state: &GameState, turn: &crate::TurnState) -> Result<(), SimulationError> {
    if !(1..=state.num_turns()).contains(&turn.turn) {
        return Err(SimulationError::InvariantViolation {
            reason: "turn outside scenario range",
        });
    }
    if state.turn_sequence().get(turn.phase_index) != Some(&turn.active_faction)
        || !state.factions().contains_key(&turn.active_faction)
    {
        return Err(SimulationError::InvariantViolation {
            reason: "active faction does not match a registered phase",
        });
    }
    Ok(())
}

fn authorize(state: &GameState, command: IssuedCommand) -> Result<Validated, SimulationError> {
    if command.expected_revision() != state.revision() {
        return Err(SimulationError::StaleCommand {
            expected: command.expected_revision(),
            actual: state.revision(),
        });
    }
    validate_turn(state, state.turn())?;
    if command.faction() != state.turn().active_faction {
        return Err(SimulationError::PermissionDenied);
    }
    // No public seat may issue debug commands or trusted replay-only options.
    if command.action().spec().access == ActionAccess::TrustedDebug {
        return Err(SimulationError::PermissionDenied);
    }
    if matches!(command.action(), GameAction::StartTurn { complete: true }) {
        return Err(SimulationError::PermissionDenied);
    }
    validate_phase(state, command.action())?;
    // TODO: exact per-action ownership, capability, fog and requester rules.
    Ok(Validated { command })
}

/// Prepared state is also a private type. Only committing a prepared transition
/// can produce a `Transition` accepted by runtime/persistence.
struct Prepared {
    validated: Validated,
    effects: ProposedAction,
}

fn prepare(
    state: &GameState,
    validated: Validated,
    rules: &impl RuleHandler,
) -> Result<Prepared, SimulationError> {
    let proposed = rules.propose(state, &validated.command)?;
    let delta =
        finalize_history_and_ordinal(state, &validated.command, proposed.delta, proposed.history)?;
    Ok(Prepared {
        validated,
        effects: ProposedAction {
            delta,
            events: proposed.events,
            history: proposed.history,
        },
    })
}

/// Applies the source `apply_action_record` bookkeeping inside the *same* atomic delta:
/// the record receives the pre-command `ar_ord`, the ordinal advances, and actions whose
/// `apply` clears `ar_list` end with an empty history (the ordinal still advances).
fn finalize_history_and_ordinal(
    state: &GameState,
    command: &IssuedCommand,
    mut delta: StateDelta,
    history: HistoryEffect,
) -> Result<StateDelta, SimulationError> {
    let ordinal = state.turn().action_ordinal;
    let next_ordinal = ordinal
        .checked_add(1)
        .ok_or(SimulationError::InvariantViolation {
            reason: "action ordinal overflow",
        })?;

    // Reuse a rule's Turn patch when present so its phase/turn snapshot stays coherent.
    if let Some(StatePatch::Turn(change)) = delta
        .patches
        .iter_mut()
        .rev()
        .find(|patch| matches!(patch, StatePatch::Turn(_)))
    {
        validate_turn(state, &change.after)?;
        change.after.action_ordinal = next_ordinal;
    } else {
        let mut after = state.turn().clone();
        after.action_ordinal = next_ordinal;
        delta.patches.push(StatePatch::Turn(Change {
            before: state.turn().clone(),
            after,
        }));
    }

    let rule_changed_history = delta.patches.iter().any(|patch| {
        matches!(
            patch,
            StatePatch::ActionHistory(_) | StatePatch::AppendRecord { .. }
        )
    });
    // Handlers declare the effect. Only this function owns the history patch,
    // including the snapshot needed to undo a phase boundary.
    if rule_changed_history {
        return Err(SimulationError::InvariantViolation {
            reason: "rule supplied an action history patch",
        });
    }
    let patch = match history {
        HistoryEffect::Record => StatePatch::AppendRecord {
            index: state.action_history().len(),
            record: ActionRecord::new(ordinal, command.actor().clone(), command.action().clone()),
        },
        HistoryEffect::Clear => StatePatch::ActionHistory(Change {
            before: state.action_history().to_vec(),
            after: Vec::new(),
        }),
    };
    delta.patches.push(patch);
    Ok(delta)
}

fn commit(state: &mut GameState, prepared: Prepared) -> Result<Transition, SimulationError> {
    apply_delta(state, &prepared.effects.delta)?;
    Ok(Transition {
        command: prepared.validated.command,
        delta: prepared.effects.delta,
        events: prepared.effects.events,
    })
}

pub(crate) fn execute_with(
    state: &mut GameState,
    command: IssuedCommand,
    rules: &impl RuleHandler,
) -> Result<Transition, SimulationError> {
    // The only legal path: Issued -> Validated -> Prepared -> Committed.
    let validated = authorize(state, command)?;
    let prepared = prepare(state, validated, rules)?;
    commit(state, prepared)
}

#[cfg(test)]
mod action_tests {
    use super::*;
    use std::sync::Arc;
    use uoc_domain::{ActionActor, FactionId, HexId};
    use uoc_spatial::HexMap;

    fn state(phase_kind: PhaseKind) -> GameState {
        GameState::empty_for_tests(
            Arc::new(HexMap::empty_for_tests()),
            crate::TurnState {
                turn: 1,
                phase_index: 0,
                active_faction: FactionId(1),
                phase_kind,
                action_ordinal: 0,
            },
        )
    }
    #[test]
    fn unimplemented_valid_action_does_not_mutate_state() {
        let mut state = state(PhaseKind::Playing);
        let before = state.clone();
        let command = IssuedCommand::for_tests(
            0,
            ActionActor::Human(FactionId(1)),
            GameAction::Move {
                unit_id: uoc_domain::UnitId(1),
                route: vec![HexId(1), HexId(2)],
            },
        );
        assert_eq!(
            execute_with(&mut state, command, &LegacyRulesUnderReconstruction),
            Err(SimulationError::NotImplemented("action_move"))
        );
        assert_eq!(state, before);
    }
    #[test]
    fn deploy_truck_requires_known_current_faction_inventory() {
        use uoc_logistics::trucks::TruckQueue;
        for (slots, insufficient) in [
            (None, false),
            (Some(vec![]), true),
            (Some(vec![0, 3]), true),
            (Some(vec![1]), false),
        ] {
            let mut state = state(PhaseKind::Playing);
            let actor = state.turn().active_faction;
            state
                .battle_resources
                .truck_queues
                .insert(FactionId(2), TruckQueue::from_slots(vec![5]));
            if let Some(slots) = slots {
                state
                    .battle_resources
                    .truck_queues
                    .insert(actor, TruckQueue::from_slots(slots));
            }
            let before = state.clone();
            let cmd = command(&state, actor, GameAction::DeployTruck { uv: HexId(7) });
            let expected = if insufficient {
                SimulationError::Rejected(crate::RuleRejection::InsufficientResources)
            } else {
                SimulationError::MissingActionInputs(uoc_domain::ActionKind::DeployTruck)
            };
            assert_eq!(
                execute_with(&mut state, cmd, &LegacyRulesUnderReconstruction),
                Err(expected)
            );
            assert_eq!(state, before);
        }
    }

    #[test]
    fn deploy_truck_checks_inventory_before_unplayable_position() {
        let hex = HexId(2);
        for (available, expected) in [
            (
                None,
                SimulationError::MissingActionInputs(uoc_domain::ActionKind::DeployTruck),
            ),
            (Some(0), crate::RuleRejection::InsufficientResources.into()),
            (
                Some(1),
                crate::RuleRejection::TruckPositionNotPositionable.into(),
            ),
        ] {
            let mut state = bootstrapped();
            let actor = state.turn().active_faction;
            state.turn.phase_kind = PhaseKind::Playing;
            assert!(state.playable_hexes.remove(&hex));
            state.battle_resources.truck_queues.remove(&actor);
            if let Some(n) = available {
                state.battle_resources.truck_queues.insert(
                    actor,
                    uoc_logistics::trucks::TruckQueue::from_slots(vec![n]),
                );
            }
            let before = state.clone();
            let cmd = command(&state, actor, GameAction::DeployTruck { uv: hex });
            assert_eq!(
                execute_with(&mut state, cmd, &LegacyRulesUnderReconstruction),
                Err(expected)
            );
            assert_eq!(state, before);
        }
    }

    #[test]
    fn set_trucks_rejects_duplicate_positions_without_mutation() {
        use uoc_domain::TruckAllocation;
        for phase in [PhaseKind::Playing, PhaseKind::Deployment] {
            let mut state = state(phase);
            let before = state.clone();
            let command = IssuedCommand::for_tests(
                0,
                ActionActor::Human(FactionId(1)),
                GameAction::SetTrucks {
                    trucks: vec![
                        TruckAllocation {
                            hex: HexId(1),
                            change: 0,
                        },
                        TruckAllocation {
                            hex: HexId(2),
                            change: 1,
                        },
                        TruckAllocation {
                            hex: HexId(1),
                            change: -1,
                        },
                    ],
                },
            );
            assert_eq!(
                execute_with(&mut state, command, &LegacyRulesUnderReconstruction),
                Err(SimulationError::Rejected(
                    crate::RuleRejection::DuplicateTruckPosition
                ))
            );
            assert_eq!(state, before);
        }
    }

    #[test]
    fn reorg_truck_rejects_known_non_owned_hub_without_mutation() {
        use uoc_domain::SupplyHubId;
        for phase in [PhaseKind::Playing, PhaseKind::Deployment] {
            for owner in [None, Some(FactionId(2))] {
                let mut state = state(phase);
                state.ownership.hex_owner.insert(HexId(7), owner);
                state.supply_hubs.insert(
                    SupplyHubId(1),
                    crate::SupplyHubState {
                        id: SupplyHubId(1),
                        at: HexId(7),
                        faction: FactionId(2),
                        trucks: 1,
                        value: 0,
                        in_supply: None,
                    },
                );
                let before = state.clone();
                let command = IssuedCommand::for_tests(
                    0,
                    ActionActor::Human(FactionId(1)),
                    GameAction::ReorganizeTruck { uv: HexId(7) },
                );
                assert_eq!(
                    execute_with(&mut state, command, &LegacyRulesUnderReconstruction),
                    Err(SimulationError::Rejected(
                        crate::RuleRejection::TruckPositionNotOwned
                    ))
                );
                assert_eq!(state, before);
            }
        }
    }

    #[test]
    fn reorg_truck_requires_complete_unambiguous_inputs() {
        use uoc_domain::SupplyHubId;
        for hub_count in 0..=2 {
            for owner in [None, Some(FactionId(1)), Some(FactionId(2))] {
                let mut state = state(PhaseKind::Playing);
                if let Some(owner) = owner {
                    state.ownership.hex_owner.insert(HexId(7), Some(owner));
                }
                for id in 0..hub_count {
                    state.supply_hubs.insert(
                        SupplyHubId(id),
                        crate::SupplyHubState {
                            id: SupplyHubId(id),
                            at: HexId(7),
                            faction: FactionId(1),
                            trucks: 1,
                            value: 0,
                            in_supply: None,
                        },
                    );
                }
                if hub_count == 1 && owner == Some(FactionId(2)) {
                    continue;
                }
                let before = state.clone();
                let command = IssuedCommand::for_tests(
                    0,
                    ActionActor::Human(FactionId(1)),
                    GameAction::ReorganizeTruck { uv: HexId(7) },
                );
                let expected = if hub_count == 2 {
                    SimulationError::InvariantViolation {
                        reason: "multiple supply hubs at one hex",
                    }
                } else {
                    SimulationError::MissingActionInputs(uoc_domain::ActionKind::ReorganizeTruck)
                };
                assert_eq!(
                    execute_with(&mut state, command, &LegacyRulesUnderReconstruction),
                    Err(expected)
                );
                assert_eq!(state, before);
            }
        }
    }

    #[test]
    fn deployment_reorg_commits_and_undoes_hub_and_queue() {
        use uoc_domain::SupplyHubId;
        for trucks in [1, 3] {
            let mut state = state(PhaseKind::Deployment);
            state.supply_hubs_complete = true;
            state
                .ownership
                .hex_owner
                .insert(HexId(7), Some(FactionId(1)));
            state.supply_hubs.insert(
                SupplyHubId(1),
                crate::SupplyHubState {
                    id: SupplyHubId(1),
                    at: HexId(7),
                    faction: FactionId(1),
                    trucks,
                    value: 100,
                    in_supply: None,
                },
            );
            state.battle_resources.truck_queues.insert(
                FactionId(1),
                uoc_logistics::trucks::TruckQueue::from_slots(vec![2, 4]),
            );
            let before = state.clone();
            let command = IssuedCommand::for_tests(
                0,
                ActionActor::Human(FactionId(1)),
                GameAction::ReorganizeTruck { uv: HexId(7) },
            );
            let transition =
                execute_with(&mut state, command, &LegacyRulesUnderReconstruction).unwrap();
            assert_eq!(
                state.supply_hubs.get(&SupplyHubId(1)).map(|hub| hub.trucks),
                if trucks == 1 { None } else { Some(trucks - 1) }
            );
            assert_eq!(
                state.battle_resources.truck_queues[&FactionId(1)].slots(),
                &[3, 4]
            );
            assert_eq!(state.revision(), 1);
            assert_eq!(state.action_history().len(), 1);
            assert_eq!(
                transition.events(),
                &[
                    uoc_domain::DomainEvent::SupplyInvalidated,
                    uoc_domain::DomainEvent::TruckReorganized {
                        trucks: 1,
                        faction: FactionId(1),
                        available_turn: 1
                    }
                ]
            );
            crate::transition::undo_delta(&mut state, transition.delta()).unwrap();
            assert_eq!(state, before);
        }
    }

    #[test]
    fn playing_reorg_uses_stored_supply_status_for_return_delay_and_undo() {
        use uoc_domain::SupplyHubId;
        for (supplied, expected) in [(true, vec![2, 1]), (false, vec![2, 0, 1])] {
            let mut state = state(PhaseKind::Playing);
            state.supply_hubs_complete = true;
            state
                .ownership
                .hex_owner
                .insert(HexId(7), Some(FactionId(1)));
            state.supply_hubs.insert(
                SupplyHubId(1),
                crate::SupplyHubState {
                    id: SupplyHubId(1),
                    at: HexId(7),
                    faction: FactionId(1),
                    trucks: 2,
                    value: 100,
                    in_supply: Some(supplied),
                },
            );
            state.battle_resources.truck_queues.insert(
                FactionId(1),
                uoc_logistics::trucks::TruckQueue::from_slots(vec![2]),
            );
            let before = state.clone();
            let command = IssuedCommand::for_tests(
                0,
                ActionActor::Human(FactionId(1)),
                GameAction::ReorganizeTruck { uv: HexId(7) },
            );
            let transition =
                execute_with(&mut state, command, &LegacyRulesUnderReconstruction).unwrap();
            assert_eq!(
                state.battle_resources.truck_queues[&FactionId(1)].slots(),
                expected
            );
            assert_eq!(state.supply_hubs[&SupplyHubId(1)].trucks, 1);
            assert_eq!(state.supply_hubs[&SupplyHubId(1)].in_supply, Some(supplied));
            assert_eq!(
                transition.events(),
                &[
                    uoc_domain::DomainEvent::SupplyInvalidated,
                    uoc_domain::DomainEvent::TruckReorganized {
                        trucks: 1,
                        faction: FactionId(1),
                        available_turn: if supplied { 2 } else { 3 }
                    }
                ]
            );
            crate::transition::undo_delta(&mut state, transition.delta()).unwrap();
            assert_eq!(state, before);
        }
    }

    #[test]
    fn deployment_reorg_rejects_missing_hub_and_rolls_back_overflow() {
        use uoc_domain::SupplyHubId;
        let mut state = state(PhaseKind::Deployment);
        state.supply_hubs_complete = true;
        let before = state.clone();
        let cmd = IssuedCommand::for_tests(
            0,
            ActionActor::Human(FactionId(1)),
            GameAction::ReorganizeTruck { uv: HexId(7) },
        );
        assert_eq!(
            execute_with(&mut state, cmd, &LegacyRulesUnderReconstruction),
            Err(SimulationError::Rejected(crate::RuleRejection::NoSupplyHub))
        );
        assert_eq!(state, before);
        state
            .ownership
            .hex_owner
            .insert(HexId(7), Some(FactionId(1)));
        state.supply_hubs.insert(
            SupplyHubId(1),
            crate::SupplyHubState {
                id: SupplyHubId(1),
                at: HexId(7),
                faction: FactionId(1),
                trucks: 1,
                value: 100,
                in_supply: None,
            },
        );
        state.battle_resources.truck_queues.insert(
            FactionId(1),
            uoc_logistics::trucks::TruckQueue::from_slots(vec![u32::MAX]),
        );
        let before = state.clone();
        let cmd = IssuedCommand::for_tests(
            0,
            ActionActor::Human(FactionId(1)),
            GameAction::ReorganizeTruck { uv: HexId(7) },
        );
        assert_eq!(
            execute_with(&mut state, cmd, &LegacyRulesUnderReconstruction),
            Err(SimulationError::Logistics(
                uoc_logistics::LogisticsError::TruckQueueOverflow
            ))
        );
        assert_eq!(state, before);
    }

    #[test]
    fn zero_allocations_only_record_history_and_overdraw_rejects_atomically() {
        use uoc_domain::{SupplyHubId, TruckAllocation};
        let actor = FactionId(1);
        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        scenario.initial_truck_queues.insert(actor, vec![]);
        scenario.initial_supply_hubs = Some(vec![uoc_scenario::InitialSupplyHub {
            id: SupplyHubId(1),
            at: HexId(1),
            faction: actor,
            trucks: 1,
            value: 100,
        }]);
        let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        let before = state.clone();
        for trucks in [
            vec![],
            vec![TruckAllocation {
                hex: HexId(3),
                change: 0,
            }],
        ] {
            let t = run(
                &mut state,
                actor,
                GameAction::SetTrucks { trucks },
                &LegacyRulesUnderReconstruction,
            )
            .unwrap();
            assert_eq!(
                state.action_history().len(),
                before.action_history().len() + 1
            );
            assert_eq!(state.battle_resources(), before.battle_resources());
            assert_eq!(state.supply_hubs(), before.supply_hubs());
            crate::transition::undo_delta(&mut state, t.delta()).unwrap();
            assert_eq!(state, before);
        }
        for change in [-2, i32::MIN] {
            let action = GameAction::SetTrucks {
                trucks: vec![TruckAllocation {
                    hex: HexId(1),
                    change,
                }],
            };
            assert_eq!(
                run(&mut state, actor, action, &LegacyRulesUnderReconstruction),
                Err(crate::RuleRejection::InsufficientResources.into())
            );
            assert_eq!(state, before);
        }
    }

    #[test]
    fn set_trucks_unique_positions_still_fail_closed_without_mutation() {
        use uoc_domain::TruckAllocation;
        let mut state = state(PhaseKind::Playing);
        let before = state.clone();
        let command = IssuedCommand::for_tests(
            0,
            ActionActor::Human(FactionId(1)),
            GameAction::SetTrucks {
                trucks: vec![
                    TruckAllocation {
                        hex: HexId(1),
                        change: 1,
                    },
                    TruckAllocation {
                        hex: HexId(2),
                        change: -1,
                    },
                ],
            },
        );
        assert_eq!(
            execute_with(&mut state, command, &LegacyRulesUnderReconstruction),
            Err(SimulationError::MissingActionInputs(
                uoc_domain::ActionKind::SetTrucks
            ))
        );
        assert_eq!(state, before);
    }

    #[test]
    fn set_trucks_rejects_explicit_non_owned_positions_for_nonzero_changes() {
        use uoc_domain::TruckAllocation;
        for phase in [PhaseKind::Playing, PhaseKind::Deployment] {
            for owner in [None, Some(FactionId(2))] {
                for change in [-1, 1] {
                    let mut state = state(phase);
                    state.ownership.hex_owner.insert(HexId(7), owner);
                    let before = state.clone();
                    let command = IssuedCommand::for_tests(
                        0,
                        ActionActor::Human(FactionId(1)),
                        GameAction::SetTrucks {
                            trucks: vec![TruckAllocation {
                                hex: HexId(7),
                                change,
                            }],
                        },
                    );
                    assert_eq!(
                        execute_with(&mut state, command, &LegacyRulesUnderReconstruction),
                        Err(SimulationError::Rejected(
                            crate::RuleRejection::TruckPositionNotOwned
                        ))
                    );
                    assert_eq!(state, before);
                }
            }
        }
    }

    #[test]
    fn set_trucks_distinguishes_missing_hub_from_missing_data() {
        for (known_owned, complete, expected) in [
            (
                true,
                true,
                SimulationError::Rejected(crate::RuleRejection::NoSupplyHub),
            ),
            (
                true,
                false,
                SimulationError::MissingActionInputs(uoc_domain::ActionKind::SetTrucks),
            ),
            (
                false,
                true,
                SimulationError::MissingActionInputs(uoc_domain::ActionKind::SetTrucks),
            ),
        ] {
            let mut state = state(PhaseKind::Playing);
            if known_owned {
                state
                    .ownership
                    .hex_owner
                    .insert(HexId(7), Some(FactionId(1)));
            }
            state.supply_hubs_complete = complete;
            let before = state.clone();
            let cmd = command(
                &state,
                FactionId(1),
                GameAction::SetTrucks {
                    trucks: vec![uoc_domain::TruckAllocation {
                        hex: HexId(7),
                        change: -1,
                    }],
                },
            );
            assert_eq!(
                execute_with(&mut state, cmd, &LegacyRulesUnderReconstruction),
                Err(expected)
            );
            assert_eq!(state, before);
        }
    }

    #[test]
    fn set_trucks_validates_next_entry_only_after_confirmed_removal_position() {
        use uoc_domain::{SupplyHubId, TruckAllocation};
        for hub_count in 0..=2 {
            let mut state = state(PhaseKind::Playing);
            state.supply_hubs_complete = false;
            state
                .ownership
                .hex_owner
                .insert(HexId(7), Some(FactionId(1)));
            state
                .ownership
                .hex_owner
                .insert(HexId(8), Some(FactionId(2)));
            for raw_id in 0..hub_count {
                let id = SupplyHubId(raw_id);
                state.supply_hubs.insert(
                    id,
                    crate::SupplyHubState {
                        id,
                        at: HexId(7),
                        faction: FactionId(1),
                        trucks: 1,
                        value: 100,
                        in_supply: None,
                    },
                );
            }
            let before = state.clone();
            let cmd = command(
                &state,
                FactionId(1),
                GameAction::SetTrucks {
                    trucks: vec![
                        TruckAllocation {
                            hex: HexId(7),
                            change: -1,
                        },
                        TruckAllocation {
                            hex: HexId(8),
                            change: -1,
                        },
                    ],
                },
            );
            let expected = match hub_count {
                0 => SimulationError::MissingActionInputs(uoc_domain::ActionKind::SetTrucks),
                1 => SimulationError::Rejected(crate::RuleRejection::TruckPositionNotOwned),
                _ => SimulationError::InvariantViolation {
                    reason: "multiple supply hubs at one hex",
                },
            };
            assert_eq!(
                execute_with(&mut state, cmd, &LegacyRulesUnderReconstruction),
                Err(expected)
            );
            assert_eq!(state, before);
        }
    }

    #[test]
    fn truck_additions_check_terrain_before_stragglers_then_deploy_ownership() {
        use uoc_spatial::{HexMap, LandSea};
        let hex = HexId(2);
        for classification in [Some(LandSea::Sea), Some(LandSea::Land), None] {
            let mut scenario = uoc_scenario::fixtures::synthetic_duel();
            let mut cells = scenario.map.cells().clone();
            cells.get_mut(&hex).unwrap().land_sea = classification;
            scenario.map = HexMap::from_parts(cells, scenario.map.edges().clone()).unwrap();
            let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
            assert!(state.playable_hexes.contains(&hex));
            state.turn.phase_kind = PhaseKind::Playing;
            let actor = state.turn().active_faction;
            state.ownership.hex_owner.insert(hex, Some(actor));
            state.battle_resources.truck_queues.insert(
                actor,
                uoc_logistics::trucks::TruckQueue::from_slots(vec![1]),
            );
            for (present, complete, owned) in [
                (true, false, true),
                (true, true, false),
                (false, false, false),
                (false, true, false),
                (false, true, true),
            ] {
                state.stragglers_complete = complete;
                state.stragglers.remove(&hex);
                if present {
                    state.stragglers.insert(
                        hex,
                        crate::StragglersState {
                            at: hex,
                            faction: actor,
                            steps: 1,
                        },
                    );
                }
                state
                    .ownership
                    .hex_owner
                    .insert(hex, owned.then_some(actor));
                for (action, label) in [
                    (
                        GameAction::DeployTruck { uv: hex },
                        uoc_domain::ActionKind::DeployTruck,
                    ),
                    (
                        GameAction::SetTrucks {
                            trucks: vec![uoc_domain::TruckAllocation { hex, change: 1 }],
                        },
                        uoc_domain::ActionKind::SetTrucks,
                    ),
                ] {
                    let before = state.clone();
                    let expected = if !owned && matches!(action, GameAction::SetTrucks { .. }) {
                        crate::RuleRejection::TruckPositionNotOwned.into()
                    } else if classification == Some(LandSea::Sea) {
                        crate::RuleRejection::TruckPositionNotPositionable.into()
                    } else if classification == Some(LandSea::Land) && present {
                        crate::RuleRejection::TruckPositionHasStragglers.into()
                    } else if classification == Some(LandSea::Land) && complete && !owned {
                        crate::RuleRejection::TruckPositionNotOwned.into()
                    } else {
                        SimulationError::MissingActionInputs(label)
                    };
                    let cmd = command(&state, actor, action);
                    assert_eq!(
                        execute_with(&mut state, cmd, &LegacyRulesUnderReconstruction),
                        Err(expected)
                    );
                    assert_eq!(state, before);
                }
            }
        }
    }

    #[test]
    fn deploy_truck_on_direct_source_is_atomic_and_reversible() {
        use uoc_domain::{SupplyHubId, SupplySourceId};
        use uoc_scenario::supply_sources::{InitialSupplySource, SourceKind};
        use uoc_spatial::{HexMap, LandSea};
        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        let hex = HexId(2);
        let actor = FactionId(1);
        let id = SupplyHubId(8);
        let mut cells = scenario.map.cells().clone();
        cells.get_mut(&hex).unwrap().land_sea = Some(LandSea::Land);
        scenario.map = HexMap::from_parts(cells, scenario.map.edges().clone()).unwrap();
        scenario.initial_supply_hubs = Some(vec![uoc_scenario::InitialSupplyHub {
            id,
            faction: actor,
            at: hex,
            trucks: 4,
            value: 100,
        }]);
        for (kind, direct) in [
            (SourceKind::Truck, true),
            (SourceKind::Rail, true),
            (SourceKind::Port, true),
            (SourceKind::Air, false),
            (SourceKind::Ship, false),
        ] {
            let source = |kind| InitialSupplySource {
                at: hex,
                faction: actor,
                kind,
                value: 100,
            };
            // IDs deliberately run opposite to declaration order.
            scenario.initial_supply_sources = Some(vec![
                (SupplySourceId(7), source(SourceKind::Truck)),
                (SupplySourceId(1), source(kind)),
            ]);
            let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
            state.stragglers_complete = true;
            state.ownership.hex_owner.insert(hex, Some(actor));
            state.battle_resources.truck_queues.insert(
                actor,
                uoc_logistics::trucks::TruckQueue::from_slots(vec![1, 3]),
            );
            for phase in [PhaseKind::Playing, PhaseKind::Deployment] {
                state.turn.phase_kind = phase;
                let before = state.clone();
                let result = run(
                    &mut state,
                    actor,
                    GameAction::DeployTruck { uv: hex },
                    &LegacyRulesUnderReconstruction,
                );
                if direct {
                    let transition = result.unwrap();
                    assert!(transition.delta().patches.iter().any(|p| matches!(
                        p, StatePatch::TruckQueue { faction, .. } if *faction == actor
                    )));
                    assert!(
                        !transition
                            .delta()
                            .patches
                            .iter()
                            .any(|p| matches!(p, StatePatch::BattleResources(_)))
                    );
                    assert_eq!(state.supply_hubs[&id].trucks, 5);
                    assert_eq!(state.battle_resources.truck_queues[&actor].slots(), &[0, 3]);
                    assert_eq!(
                        transition.events(),
                        &[uoc_domain::DomainEvent::SupplyInvalidated]
                    );
                    crate::transition::undo_delta(&mut state, transition.delta()).unwrap();
                } else {
                    assert_eq!(
                        result,
                        Err(SimulationError::MissingActionInputs(
                            uoc_domain::ActionKind::DeployTruck
                        ))
                    );
                }
                assert_eq!(state, before);
            }
        }
    }

    #[test]
    fn batch_trucks_refund_before_debit_and_undo_together() {
        use uoc_domain::{SupplyHubId, SupplySourceId, TruckAllocation};
        use uoc_scenario::supply_sources::{InitialSupplySource, SourceKind};
        use uoc_spatial::{HexMap, LandSea};
        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        let actor = FactionId(1);
        let mut cells = scenario.map.cells().clone();
        cells.get_mut(&HexId(2)).unwrap().land_sea = Some(LandSea::Land);
        scenario.map = HexMap::from_parts(cells, scenario.map.edges().clone()).unwrap();
        scenario.initial_supply_hubs = Some(
            [1, 2]
                .map(|i| uoc_scenario::InitialSupplyHub {
                    id: SupplyHubId(i),
                    faction: actor,
                    at: HexId(i),
                    trucks: 2,
                    value: 100,
                })
                .to_vec(),
        );
        scenario.initial_supply_sources = Some(vec![(
            SupplySourceId(1),
            InitialSupplySource {
                at: HexId(2),
                faction: actor,
                kind: SourceKind::Truck,
                value: 100,
            },
        )]);
        let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        state.stragglers_complete = true;
        for hex in [HexId(1), HexId(2)] {
            state.ownership.hex_owner.insert(hex, Some(actor));
        }
        for (phase, current, supplied, expected_queue) in [
            (PhaseKind::Deployment, 0, None, Some(vec![0])),
            (PhaseKind::Playing, 1, None, None),
            (PhaseKind::Playing, 2, Some(false), Some(vec![0, 0, 2])),
            (PhaseKind::Playing, 2, Some(true), Some(vec![0, 2])),
        ] {
            state.turn.phase_kind = phase;
            state
                .supply_hubs
                .get_mut(&SupplyHubId(1))
                .unwrap()
                .in_supply = supplied;
            state.battle_resources.truck_queues.insert(
                actor,
                uoc_logistics::trucks::TruckQueue::from_slots(vec![current]),
            );
            let before = state.clone();
            let result = run(
                &mut state,
                actor,
                GameAction::SetTrucks {
                    trucks: vec![
                        TruckAllocation {
                            hex: HexId(2),
                            change: 2,
                        },
                        TruckAllocation {
                            hex: HexId(1),
                            change: -2,
                        },
                    ],
                },
                &LegacyRulesUnderReconstruction,
            );
            if let Some(slots) = expected_queue {
                let transition = result.unwrap();
                assert!(!state.supply_hubs.contains_key(&SupplyHubId(1)));
                assert_eq!(state.supply_hubs[&SupplyHubId(2)].trucks, 4);
                assert_eq!(state.battle_resources.truck_queues[&actor].slots(), slots);
                assert_eq!(
                    transition.events().last(),
                    Some(&uoc_domain::DomainEvent::TruckReorganized {
                        faction: actor,
                        trucks: 2,
                        available_turn: u64::from(state.turn().turn) + (slots.len() - 1) as u64,
                    })
                );
                assert_eq!(
                    state.action_history().len(),
                    before.action_history().len() + 1
                );
                crate::transition::undo_delta(&mut state, transition.delta()).unwrap();
            } else {
                assert_eq!(
                    result,
                    Err(crate::RuleRejection::InsufficientResources.into())
                );
            }
            assert_eq!(state, before);
        }
    }

    #[test]
    fn only_deploy_checks_capacity_before_supply_eligibility() {
        use uoc_spatial::{HexMap, LandSea};
        let hex = HexId(2);
        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        let mut cells = scenario.map.cells().clone();
        cells.get_mut(&hex).unwrap().land_sea = Some(LandSea::Land);
        scenario.map = HexMap::from_parts(cells, scenario.map.edges().clone()).unwrap();
        let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        state.turn.phase_kind = PhaseKind::Playing;
        let actor = state.turn().active_faction;
        state.stragglers_complete = true;
        state.supply_hubs_complete = false;
        state.battle_resources.truck_queues.insert(
            actor,
            uoc_logistics::trucks::TruckQueue::from_slots(vec![1]),
        );
        let id = uoc_domain::SupplyHubId(1);
        let other = FactionId(2);
        assert_ne!(actor, other);
        for (trucks, owner_known, hub_faction, snapshot) in [
            (4, true, actor, None),
            (4, true, actor, Some(true)),
            (4, true, actor, Some(false)),
            (5, true, actor, None),
            (5, false, actor, None),
            (4, true, other, Some(true)),
            (5, true, other, None),
            (4, false, other, None),
        ] {
            state.ownership.hex_owner.remove(&hex);
            if owner_known {
                state.ownership.hex_owner.insert(hex, Some(actor));
            }
            state.supply_hubs.insert(
                id,
                crate::SupplyHubState {
                    id,
                    at: hex,
                    faction: hub_faction,
                    trucks,
                    value: 0,
                    in_supply: snapshot,
                },
            );
            for (action, label) in [
                (
                    GameAction::DeployTruck { uv: hex },
                    uoc_domain::ActionKind::DeployTruck,
                ),
                (
                    GameAction::SetTrucks {
                        trucks: vec![uoc_domain::TruckAllocation { hex, change: 1 }],
                    },
                    uoc_domain::ActionKind::SetTrucks,
                ),
            ] {
                let before = state.clone();
                let expected = if owner_known && (trucks == 5 || hub_faction != actor) {
                    if trucks == 5 && matches!(action, GameAction::DeployTruck { .. }) {
                        crate::RuleRejection::SupplyHubFull.into()
                    } else {
                        crate::RuleRejection::TruckPositionNotSupplied.into()
                    }
                } else {
                    SimulationError::MissingActionInputs(label)
                };
                let cmd = command(&state, actor, action);
                assert_eq!(
                    execute_with(&mut state, cmd, &LegacyRulesUnderReconstruction),
                    Err(expected)
                );
                assert_eq!(state, before);
            }
        }
    }

    #[test]
    fn set_trucks_playable_mask_can_disprove_but_not_prove_positionability() {
        let hex = HexId(2);
        for playable in [true, false] {
            let mut state = bootstrapped();
            let actor = state.turn().active_faction;
            state.turn.phase_kind = PhaseKind::Playing;
            state.ownership.hex_owner.insert(hex, Some(actor));
            assert!(state.playable_hexes.contains(&hex));
            if !playable {
                state.playable_hexes.remove(&hex);
            }
            let before = state.clone();
            let cmd = command(
                &state,
                actor,
                GameAction::SetTrucks {
                    trucks: vec![uoc_domain::TruckAllocation { hex, change: 1 }],
                },
            );
            let expected = if playable {
                SimulationError::MissingActionInputs(uoc_domain::ActionKind::SetTrucks)
            } else {
                SimulationError::Rejected(crate::RuleRejection::TruckPositionNotPositionable)
            };
            assert_eq!(
                execute_with(&mut state, cmd, &LegacyRulesUnderReconstruction),
                Err(expected)
            );
            assert_eq!(state, before);
        }
    }

    #[test]
    fn set_trucks_preserves_order_and_fails_closed_on_unknown_validation() {
        use uoc_domain::TruckAllocation;
        let cases = [
            vec![TruckAllocation {
                hex: HexId(2),
                change: 0,
            }],
            vec![
                TruckAllocation {
                    hex: HexId(3),
                    change: 1,
                },
                TruckAllocation {
                    hex: HexId(2),
                    change: -1,
                },
            ],
            vec![
                TruckAllocation {
                    hex: HexId(4),
                    change: 1,
                },
                TruckAllocation {
                    hex: HexId(2),
                    change: -1,
                },
            ],
        ];
        for trucks in cases {
            let mut state = state(PhaseKind::Playing);
            state
                .ownership
                .hex_owner
                .insert(HexId(2), Some(FactionId(2)));
            state
                .ownership
                .hex_owner
                .insert(HexId(3), Some(FactionId(1)));
            let before = state.clone();
            let command = IssuedCommand::for_tests(
                0,
                ActionActor::Human(FactionId(1)),
                GameAction::SetTrucks { trucks },
            );
            assert_eq!(
                execute_with(&mut state, command, &LegacyRulesUnderReconstruction),
                Err(SimulationError::MissingActionInputs(
                    uoc_domain::ActionKind::SetTrucks
                ))
            );
            assert_eq!(state, before);
        }
    }
    #[test]
    fn trusted_debug_command_fails_before_rule_execution() {
        let mut state = state(PhaseKind::Playing);
        // Construct debug payload only in domain crate, so test the access metadata.
        assert_eq!(
            uoc_domain::ActionKind::DebugEndGame.spec().access,
            ActionAccess::TrustedDebug
        );
        let command = IssuedCommand::for_tests(
            0,
            ActionActor::Human(FactionId(1)),
            GameAction::StartTurn { complete: true },
        );
        assert_eq!(
            execute_with(&mut state, command, &LegacyRulesUnderReconstruction),
            Err(SimulationError::PermissionDenied)
        );
    }
    // ---- M2: action-record lifecycle, phase transitions and reversible deltas ----

    /// Test-only handler: records no gameplay effect, changes RNG and keeps the record
    /// policy. It exists to prove the transactional bookkeeping, not to model an action.
    struct RecordAndRng;
    impl RuleHandler for RecordAndRng {
        fn propose(
            &self,
            state: &GameState,
            _command: &IssuedCommand,
        ) -> Result<ProposedAction, SimulationError> {
            let mut rng_after = state.rng().clone();
            rng_after.algorithm_tag = "test-rng".into();
            rng_after.state_bytes = vec![1, 2, 3];
            Ok(ProposedAction {
                delta: StateDelta {
                    before_revision: state.revision(),
                    after_revision: state.revision() + 1,
                    patches: vec![StatePatch::Rng(Change {
                        before: state.rng().clone(),
                        after: rng_after,
                    })],
                },
                events: Vec::new(),
                history: HistoryEffect::Record,
            })
        }
    }

    // This fixture exercises the existing transaction path; it is not a game action.
    struct RecordAndTruckQueue;
    impl RuleHandler for RecordAndTruckQueue {
        fn propose(
            &self,
            state: &GameState,
            _command: &IssuedCommand,
        ) -> Result<ProposedAction, SimulationError> {
            let before = state.battle_resources().clone();
            let mut after = before.clone();
            let queue = after.truck_queues.get_mut(&FactionId(1)).ok_or(
                SimulationError::InvariantViolation {
                    reason: "missing test queue",
                },
            )?;
            queue.add(2, 1)?;
            Ok(ProposedAction {
                delta: StateDelta {
                    before_revision: state.revision(),
                    after_revision: state
                        .revision()
                        .checked_add(1)
                        .ok_or(SimulationError::RevisionOverflow)?,
                    patches: vec![StatePatch::BattleResources(Change { before, after })],
                },
                events: Vec::new(),
                history: HistoryEffect::Record,
            })
        }
    }

    #[test]
    fn committed_truck_queue_patch_undoes_entire_state() {
        let mut state = bootstrapped();
        state.battle_resources.truck_queues.insert(
            FactionId(1),
            uoc_logistics::trucks::TruckQueue::from_slots(vec![2, 0, 3]),
        );
        let original = state.clone();
        let cmd = command(&state, FactionId(1), GameAction::Surrender);
        let transition = execute_with(&mut state, cmd, &RecordAndTruckQueue).unwrap();
        assert_eq!(
            state.battle_resources.truck_queues[&FactionId(1)].slots(),
            &[2, 0, 4]
        );
        assert_eq!(state.revision(), original.revision() + 1);
        crate::transition::undo_delta(&mut state, transition.delta()).unwrap();
        assert_eq!(state, original);
    }

    #[test]
    fn failed_truck_queue_overflow_does_not_change_state() {
        let mut state = bootstrapped();
        state.battle_resources.truck_queues.insert(
            FactionId(1),
            uoc_logistics::trucks::TruckQueue::from_slots(vec![0, 0, u32::MAX]),
        );
        let original = state.clone();
        let cmd = command(&state, FactionId(1), GameAction::Surrender);
        assert_eq!(
            execute_with(&mut state, cmd, &RecordAndTruckQueue),
            Err(SimulationError::Logistics(
                uoc_logistics::LogisticsError::TruckQueueOverflow
            ))
        );
        assert_eq!(state, original);
    }

    fn bootstrapped() -> GameState {
        crate::bootstrap::state_from_scenario(&uoc_scenario::fixtures::synthetic_duel())
            .expect("fixture is valid")
    }

    fn command(state: &GameState, faction: FactionId, action: GameAction) -> IssuedCommand {
        IssuedCommand::for_tests(state.revision(), ActionActor::Human(faction), action)
    }

    fn run(
        state: &mut GameState,
        faction: FactionId,
        action: GameAction,
        rules: &impl RuleHandler,
    ) -> Result<Transition, SimulationError> {
        let command = command(state, faction, action);
        execute_with(state, command, rules)
    }

    #[test]
    fn commit_appends_record_and_undo_restores_revision_rng_and_history() {
        let mut state = bootstrapped();
        let original = state.clone();
        let before = command(&state, FactionId(1), GameAction::Surrender);
        let transition = execute_with(&mut state, before, &RecordAndRng).unwrap();

        assert_eq!(state.revision(), 1);
        assert_eq!(state.turn().action_ordinal, 2);
        assert_eq!(state.action_history().len(), 2);
        assert_eq!(state.action_history()[1].ordinal(), 1);
        assert_eq!(
            state.action_history()[1].actor(),
            &ActionActor::Human(FactionId(1))
        );
        assert_eq!(state.action_history()[1].action(), &GameAction::Surrender);
        assert_eq!(state.rng().algorithm_tag, "test-rng");

        crate::transition::undo_delta(&mut state, transition.delta()).unwrap();
        assert_eq!(
            state, original,
            "undo must restore revision, RNG and history exactly"
        );
    }

    #[test]
    fn undo_append_rejects_wrong_tail_without_removing_it() {
        let mut state = bootstrapped();
        let transition = run(
            &mut state,
            FactionId(1),
            GameAction::Surrender,
            &RecordAndRng,
        )
        .unwrap();
        *state.action_history.last_mut().unwrap() =
            ActionRecord::new(1, ActionActor::Human(FactionId(1)), GameAction::EndTurn);
        let before = state.clone();
        assert_eq!(
            crate::transition::undo_delta(&mut state, transition.delta()),
            Err(SimulationError::InvalidPatch(
                "action history tail mismatch"
            ))
        );
        assert_eq!(state, before);
    }

    #[test]
    fn handlers_cannot_override_either_history_policy() {
        let state = bootstrapped();
        let cmd = command(&state, FactionId(1), GameAction::EndTurn);
        for patch in [
            StatePatch::ActionHistory(Change {
                before: state.action_history().to_vec(),
                after: Vec::new(),
            }),
            StatePatch::AppendRecord {
                index: state.action_history().len(),
                record: state.action_history()[0].clone(),
            },
        ] {
            for effect in [HistoryEffect::Clear, HistoryEffect::Record] {
                let delta = StateDelta {
                    before_revision: state.revision(),
                    after_revision: state.revision() + 1,
                    patches: vec![patch.clone()],
                };
                assert!(matches!(
                    finalize_history_and_ordinal(&state, &cmd, delta, effect),
                    Err(SimulationError::InvariantViolation { .. })
                ));
            }
        }
    }

    #[test]
    fn phase_boundary_rejects_ordinal_overflow_before_commit() {
        let mut state = bootstrapped();
        state.turn.action_ordinal = u64::MAX;
        let original = state.clone();
        let result = run(
            &mut state,
            FactionId(1),
            GameAction::EndTurn,
            &LegacyRulesUnderReconstruction,
        );
        assert_eq!(
            result,
            Err(SimulationError::InvariantViolation {
                reason: "action ordinal overflow",
            })
        );
        assert_eq!(state, original);
    }

    #[test]
    fn undo_boundary_then_record_restores_history_and_rng_in_order() {
        let mut state = bootstrapped();
        let original = state.clone();
        let record = run(
            &mut state,
            FactionId(1),
            GameAction::Surrender,
            &RecordAndRng,
        )
        .unwrap();
        let recorded = state.clone();
        let boundary = run(
            &mut state,
            FactionId(1),
            GameAction::EndTurn,
            &LegacyRulesUnderReconstruction,
        )
        .unwrap();
        assert!(state.action_history().is_empty());
        assert_eq!(
            state.turn().action_ordinal,
            recorded.turn().action_ordinal + 1
        );
        let advanced = state.clone();
        assert!(matches!(
            crate::transition::undo_delta(&mut state, record.delta()),
            Err(SimulationError::StaleCommand { .. })
        ));
        assert_eq!(state, advanced);
        crate::transition::undo_delta(&mut state, boundary.delta()).unwrap();
        assert_eq!(state, recorded);
        crate::transition::undo_delta(&mut state, record.delta()).unwrap();
        assert_eq!(state, original);
    }

    #[test]
    fn end_turn_advances_phase_clears_history_and_keeps_the_ordinal() {
        let mut state = bootstrapped();
        let original = state.clone();
        let transition = run(
            &mut state,
            FactionId(1),
            GameAction::EndTurn,
            &LegacyRulesUnderReconstruction,
        )
        .unwrap();

        assert_eq!(state.revision(), 1);
        assert_eq!(state.turn().turn, 1);
        assert_eq!(state.turn().phase_index, 1);
        assert_eq!(state.turn().active_faction, FactionId(2));
        assert_eq!(state.turn().phase_kind, PhaseKind::AwaitingTurnStart);
        assert_eq!(state.turn().action_ordinal, 2);
        assert!(
            state.action_history().is_empty(),
            "EndTurn.apply clears ar_list"
        );
        assert_eq!(transition.events(), &[DomainEvent::TurnBoundary]);

        crate::transition::undo_delta(&mut state, transition.delta()).unwrap();
        assert_eq!(state, original);
    }

    #[test]
    fn end_turn_wraps_to_the_next_turn_and_rejects_completed_games() {
        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        scenario.balance.base_num_turns = 1;
        let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();

        // Test-only shortcut: a faithful StartTurn is still unported.
        state.turn.phase_index = 1;
        state.turn.active_faction = FactionId(2);
        state.turn.phase_kind = PhaseKind::Playing;

        run(
            &mut state,
            FactionId(2),
            GameAction::EndTurn,
            &LegacyRulesUnderReconstruction,
        )
        .unwrap();
        assert_eq!(state.turn().phase_kind, PhaseKind::Completed);
        assert_eq!(state.turn().turn, 1);

        let completed = state.clone();
        let rejected = run(
            &mut state,
            FactionId(2),
            GameAction::EndTurn,
            &LegacyRulesUnderReconstruction,
        );
        assert_eq!(rejected, Err(SimulationError::InvalidPhase));
        assert_eq!(state, completed);
    }

    #[test]
    fn inconsistent_scheduler_rejects_even_the_cached_actor_without_mutation() {
        for invalid in 0..5 {
            let mut state = bootstrapped();
            match invalid {
                0 => state.turn.phase_index = usize::MAX,
                1 => state.turn.active_faction = FactionId(2),
                2 => {
                    state.factions.remove(&FactionId(1));
                }
                3 => state.turn.turn = 0,
                _ => state.turn.turn = state.num_turns() + 1,
            }
            let original = state.clone();
            let actor = state.turn().active_faction;
            assert!(matches!(
                run(
                    &mut state,
                    actor,
                    GameAction::EndTurn,
                    &LegacyRulesUnderReconstruction
                ),
                Err(SimulationError::InvariantViolation { .. })
            ));
            assert_eq!(state, original);
        }
    }

    #[test]
    fn missing_incoming_faction_cannot_clear_outgoing_history() {
        let mut state = bootstrapped();
        state.factions.remove(&FactionId(2));
        let original = state.clone();
        assert!(matches!(
            run(
                &mut state,
                FactionId(1),
                GameAction::EndTurn,
                &LegacyRulesUnderReconstruction
            ),
            Err(SimulationError::InvariantViolation { .. })
        ));
        assert_eq!(state, original);
    }

    #[test]
    fn handoff_revokes_outgoing_seat_and_undo_restores_it() {
        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        scenario.turn_sequence.reverse();
        let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        let original = state.clone();
        let rules = LegacyRulesUnderReconstruction;
        let outgoing = FactionId(2);
        let incoming = FactionId(1);
        let end = run(&mut state, outgoing, GameAction::EndTurn, &rules).unwrap();
        let waiting = state.clone();
        assert_eq!(state.turn().active_faction, incoming);
        for (actor, action, error) in [
            (
                outgoing,
                GameAction::StartTurn { complete: false },
                SimulationError::PermissionDenied,
            ),
            (
                incoming,
                GameAction::StartTurn { complete: true },
                SimulationError::PermissionDenied,
            ),
            (incoming, GameAction::EndTurn, SimulationError::InvalidPhase),
        ] {
            assert_eq!(run(&mut state, actor, action, &rules), Err(error));
            assert_eq!(state, waiting);
        }
        crate::transition::undo_delta(&mut state, end.delta()).unwrap();
        assert_eq!(state, original);
        assert_eq!(
            run(&mut state, incoming, GameAction::EndTurn, &rules),
            Err(SimulationError::PermissionDenied)
        );
        assert_eq!(state, original);
        let replayed = run(&mut state, outgoing, GameAction::EndTurn, &rules).unwrap();
        assert_eq!(replayed.delta(), end.delta());
        assert_eq!(state, waiting);
    }

    #[test]
    fn end_turn_rejects_wrong_phase_faction_and_revision_without_mutation() {
        let mut playing = bootstrapped();
        let original = playing.clone();
        assert_eq!(
            run(
                &mut playing,
                FactionId(2),
                GameAction::EndTurn,
                &LegacyRulesUnderReconstruction
            ),
            Err(SimulationError::PermissionDenied)
        );
        assert_eq!(playing, original);

        let stale = IssuedCommand::for_tests(
            playing.revision() + 5,
            ActionActor::Human(FactionId(1)),
            GameAction::EndTurn,
        );
        assert_eq!(
            execute_with(&mut playing, stale, &LegacyRulesUnderReconstruction),
            Err(SimulationError::StaleCommand {
                expected: 5,
                actual: 0
            })
        );
        assert_eq!(playing, original);

        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        scenario.deployment_enabled.insert(FactionId(1), true);
        let mut deploying = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        let deploying_original = deploying.clone();
        assert_eq!(
            run(
                &mut deploying,
                FactionId(1),
                GameAction::EndTurn,
                &LegacyRulesUnderReconstruction
            ),
            Err(SimulationError::InvalidPhase)
        );
        assert_eq!(deploying, deploying_original);
    }

    #[test]
    fn elite_store_checks_range_without_requiring_emergency_action_or_cp() {
        use uoc_domain::{ForcePoolIdentifier, HqId, UnitId};
        let mut state = bootstrapped();
        state.turn.phase_kind = PhaseKind::Deployment;
        let id = HqId(4);
        let unit_id = UnitId(1);
        let unit = state.units.get_mut(&unit_id).unwrap();
        unit.hq = Some(id);
        unit.supply_level = 3;
        let at = unit.at.unwrap();
        state.hqs.insert(
            id,
            crate::HqState {
                id,
                faction: FactionId(1),
                at: Some(at),
                command_points: 0,
                max_cp: 3,
                motor_pool_branch: None,
                motor_pool_flag: false,
                supply: 3,
                force_pool: vec![],
            },
        );
        let action = GameAction::EliteStoreDeployUnit {
            unit_id,
            fp_identifier: ForcePoolIdentifier("step__x__n".into()),
        };
        let missing =
            || SimulationError::MissingActionInputs(uoc_domain::ActionKind::EliteStoreDeployUnit);
        let outside = || SimulationError::Rejected(crate::RuleRejection::UnitIneligible);
        for (revision, placed, inside, expected) in [
            (0, false, true, outside()),
            (0, true, false, outside()),
            (0, true, true, missing()),
            (1, true, false, missing()),
        ] {
            state.revision = revision;
            state.hqs.get_mut(&id).unwrap().at = placed.then_some(at);
            state.emergency_hqs.insert(
                id,
                crate::EmergencyHqInputs {
                    action: None,
                    area: inside.then_some(at).into_iter().collect(),
                },
            );
            let before = state.clone();
            assert_eq!(
                run(
                    &mut state,
                    FactionId(1),
                    action.clone(),
                    &LegacyRulesUnderReconstruction
                )
                .unwrap_err(),
                expected
            );
            assert_eq!(state, before);
        }
    }

    #[test]
    fn store_step_checks_target_before_spending() {
        use crate::RuleRejection;
        use uoc_domain::{ForcePoolIdentifier, UnitId};
        for elite in [false, true] {
            for (id, steps, supply, identifier, expected) in [
                (
                    9,
                    1,
                    3,
                    "step__x__n",
                    Some(RuleRejection::UnknownUnit(UnitId(9))),
                ),
                (
                    1,
                    0,
                    2,
                    "step__0__n__eq__1",
                    Some(RuleRejection::UnknownUnit(UnitId(1))),
                ),
                (1, 1, 2, "step__x__n", Some(RuleRejection::UnitIneligible)),
                (
                    1,
                    1,
                    3,
                    "step__x__n",
                    elite.then_some(RuleRejection::UnitIneligible),
                ),
                (
                    9,
                    1,
                    3,
                    "step__x__n__eq__1__extra",
                    Some(RuleRejection::InvalidForcePoolIdentifier),
                ),
                (
                    9,
                    1,
                    2,
                    "step__x__n__eq",
                    Some(RuleRejection::InvalidForcePoolIdentifier),
                ),
                (9, 1, 2, "spec__x__s", None),
            ] {
                let mut state = bootstrapped();
                state.turn.phase_kind = PhaseKind::Deployment;
                let unit = state.units.get_mut(&UnitId(1)).unwrap();
                unit.active_steps = steps;
                unit.suppressed_steps = 0;
                unit.supply_level = supply;
                let before = state.clone();
                let unit_id = UnitId(id);
                let fp_identifier = ForcePoolIdentifier(identifier.into());
                let action = if elite {
                    GameAction::EliteStoreDeployUnit {
                        unit_id,
                        fp_identifier,
                    }
                } else {
                    GameAction::StoreDeployUnit {
                        unit_id,
                        fp_identifier,
                    }
                };
                let fallback = SimulationError::MissingActionInputs(action.kind());
                assert_eq!(
                    run(
                        &mut state,
                        FactionId(1),
                        action,
                        &LegacyRulesUnderReconstruction
                    )
                    .unwrap_err(),
                    expected.map(SimulationError::Rejected).unwrap_or(fallback)
                );
                assert_eq!(state, before);
            }
        }
    }

    #[test]
    fn first_phase_handoff_respects_independent_deployment_flags() {
        use PhaseKind::{AwaitingTurnStart, Deployment, Playing};
        let rules = LegacyRulesUnderReconstruction;
        for (first, second, next_index, next_kind) in [
            (false, false, 1, AwaitingTurnStart),
            (false, true, 1, Deployment),
            (true, false, 0, AwaitingTurnStart),
            (true, true, 1, Deployment),
        ] {
            let mut scenario = uoc_scenario::fixtures::synthetic_duel();
            scenario.turn_sequence.reverse();
            let seats = &scenario.turn_sequence;
            scenario.deployment_enabled.insert(seats[0], first);
            scenario.deployment_enabled.insert(seats[1], second);
            let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
            let original = state.clone();
            assert_eq!(
                state.turn().phase_kind,
                if first { Deployment } else { Playing }
            );
            let action = if first {
                GameAction::DeploymentEnd
            } else {
                GameAction::EndTurn
            };
            let boundary = run(&mut state, seats[0], action, &rules).unwrap();
            assert_eq!(state.turn().phase_index, next_index);
            assert_eq!(state.turn().active_faction, seats[next_index]);
            assert_eq!(state.turn().phase_kind, next_kind);
            assert_eq!(state.factions()[&seats[0]].deployed, first);
            assert!(!state.factions()[&seats[1]].deployed);
            assert!(state.action_history().is_empty());
            if second {
                let deploying = state.clone();
                assert_eq!(
                    run(
                        &mut state,
                        seats[1],
                        GameAction::StartTurn { complete: false },
                        &rules
                    ),
                    Err(SimulationError::InvalidPhase)
                );
                assert_eq!(state, deploying);
                let finish = run(&mut state, seats[1], GameAction::DeploymentEnd, &rules).unwrap();
                assert!(state.factions()[&seats[1]].deployed);
                assert_eq!(state.turn().active_faction, seats[0]);
                assert_eq!(state.turn().phase_kind, AwaitingTurnStart);
                assert_eq!(state.turn().turn, 1);
                crate::transition::undo_delta(&mut state, finish.delta()).unwrap();
                assert_eq!(state, deploying);
            }
            crate::transition::undo_delta(&mut state, boundary.delta()).unwrap();
            assert_eq!(state, original);
        }
    }

    #[test]
    fn entering_deployment_resets_both_sides_and_undo_restores_unit_data() {
        use uoc_domain::UnitId;
        for first in [false, true] {
            let mut scenario = uoc_scenario::fixtures::synthetic_duel();
            scenario.deployment_enabled.insert(FactionId(1), first);
            scenario.deployment_enabled.insert(FactionId(2), true);
            let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
            for unit in state.units.values_mut() {
                unit.action_points = 1;
                unit.move_points = 4;
                unit.hidden_defense = false;
            }
            let suppressed = state.units.get_mut(&UnitId(2)).unwrap();
            suppressed.active_steps = 0;
            suppressed.suppressed_steps = 1;
            suppressed.ap_start_turn = false;
            let before = state.clone();
            let action = if first {
                GameAction::DeploymentEnd
            } else {
                GameAction::EndTurn
            };
            let transition = run(
                &mut state,
                FactionId(1),
                action,
                &LegacyRulesUnderReconstruction,
            )
            .unwrap();
            assert_eq!(state.turn().phase_kind, PhaseKind::Deployment);
            for unit in state.units().values() {
                let mut expected = before.units()[&unit.id].clone();
                expected.action_points = 0;
                expected.move_points = 0;
                expected.hidden_defense = true;
                assert_eq!(unit, &expected);
            }
            crate::transition::undo_delta(&mut state, transition.delta()).unwrap();
            assert_eq!(state, before);
        }
    }

    #[test]
    fn deployment_handoff_refreshes_only_incoming_hubs_and_intel() {
        use uoc_domain::{SupplyHubId, SupplySourceId};
        use uoc_scenario::{
            InitialSupplyHub,
            supply_sources::{InitialSupplySource, SourceKind},
        };
        let outgoing = FactionId(1);
        let incoming = FactionId(2);
        let id = SupplyHubId(1);
        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        scenario.deployment_enabled.insert(incoming, true);
        scenario.initial_supply_hubs = Some(vec![InitialSupplyHub {
            id,
            faction: incoming,
            at: HexId(3),
            trucks: 1,
            value: 100,
        }]);
        let direct = (
            SupplySourceId(1),
            InitialSupplySource {
                at: HexId(3),
                faction: incoming,
                kind: SourceKind::Truck,
                value: 100,
            },
        );
        for (sources, expected) in [
            (Some(vec![direct]), Some(true)),
            (Some(vec![]), Some(false)),
            (None, None),
        ] {
            scenario.initial_supply_sources = sources;
            let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
            state.supply_hubs.get_mut(&id).unwrap().in_supply = Some(expected != Some(true));
            for side in [outgoing, incoming] {
                state
                    .visibility
                    .intel_positions
                    .insert(side, [HexId(2)].into());
                state
                    .visibility
                    .intel_markers
                    .insert(side, [HexId(1)].into());
            }
            let before = state.clone();
            let transition = run(
                &mut state,
                outgoing,
                GameAction::EndTurn,
                &LegacyRulesUnderReconstruction,
            )
            .unwrap();
            assert_eq!(state.supply_hubs()[&id].in_supply, expected);
            let mut visibility = before.visibility.clone();
            visibility
                .intel_positions
                .get_mut(&incoming)
                .unwrap()
                .clear();
            visibility.intel_markers.get_mut(&incoming).unwrap().clear();
            assert_eq!(state.visibility, visibility);
            assert!(
                transition
                    .events()
                    .contains(&DomainEvent::VisibilityChanged { faction: incoming })
            );
            crate::transition::undo_delta(&mut state, transition.delta()).unwrap();
            assert_eq!(state, before);
        }
    }

    #[test]
    fn completed_deployment_does_not_reopen_on_later_handoffs() {
        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        scenario.deployment_enabled.insert(FactionId(2), true);
        let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        state.factions.get_mut(&FactionId(2)).unwrap().deployed = true;
        let before = state.clone();
        let boundary = run(
            &mut state,
            FactionId(1),
            GameAction::EndTurn,
            &LegacyRulesUnderReconstruction,
        )
        .unwrap();
        assert_eq!(state.turn().phase_kind, PhaseKind::AwaitingTurnStart);
        assert_eq!(state.turn().active_faction, FactionId(2));
        crate::transition::undo_delta(&mut state, boundary.delta()).unwrap();
        assert_eq!(state, before);
    }

    #[test]
    fn deployment_end_marks_deployment_and_moves_through_phases() {
        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        scenario.deployment_enabled.insert(FactionId(1), true);
        scenario.deployment_enabled.insert(FactionId(2), true);
        let mut state = crate::bootstrap::state_from_scenario(&scenario).unwrap();
        let original = state.clone();

        let first = run(
            &mut state,
            FactionId(1),
            GameAction::DeploymentEnd,
            &LegacyRulesUnderReconstruction,
        )
        .unwrap();
        assert!(state.factions()[&FactionId(1)].deployed);
        assert!(!state.factions()[&FactionId(2)].deployed);
        assert_eq!(state.turn().phase_index, 1);
        assert_eq!(state.turn().active_faction, FactionId(2));
        assert_eq!(state.turn().phase_kind, PhaseKind::Deployment);
        assert_eq!(state.turn().action_ordinal, 2);
        assert!(state.action_history().is_empty());

        crate::transition::undo_delta(&mut state, first.delta()).unwrap();
        assert_eq!(state, original);

        let replayed = run(
            &mut state,
            FactionId(1),
            GameAction::DeploymentEnd,
            &LegacyRulesUnderReconstruction,
        )
        .unwrap();
        let between = state.clone();
        let second = run(
            &mut state,
            FactionId(2),
            GameAction::DeploymentEnd,
            &LegacyRulesUnderReconstruction,
        )
        .unwrap();
        assert!(state.factions()[&FactionId(1)].deployed);
        assert!(state.factions()[&FactionId(2)].deployed);
        assert_eq!(state.turn().phase_index, 0);
        assert_eq!(state.turn().active_faction, FactionId(1));
        assert_eq!(state.turn().phase_kind, PhaseKind::AwaitingTurnStart);
        assert_eq!(state.turn().action_ordinal, 3);
        crate::transition::undo_delta(&mut state, second.delta()).unwrap();
        assert_eq!(state, between);
        crate::transition::undo_delta(&mut state, replayed.delta()).unwrap();
        assert_eq!(state, original);
    }

    #[test]
    fn deployment_end_is_rejected_outside_deployment_and_undeployed_phase() {
        let mut state = bootstrapped();
        let original = state.clone();
        assert_eq!(
            run(
                &mut state,
                FactionId(1),
                GameAction::DeploymentEnd,
                &LegacyRulesUnderReconstruction
            ),
            Err(SimulationError::InvalidPhase)
        );
        assert_eq!(state, original);
    }
}
