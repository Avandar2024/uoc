//! Intentional separate handlers, rather than monolithic execute() or ad-hoc ECS systems.
use crate::{GameState, SimulationError, Transition};
use crate::transition::{StateDelta, apply_delta};
use crate::session::IssuedCommand;
use uoc_domain::{ActionAccess, ActionPhaseFamily, DomainEvent, GameAction, PhaseKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProposedAction { pub delta: StateDelta, pub events: Vec<DomainEvent> }

/// General phase-family check only; per-action eligibility requires confirmed rules.
pub(crate) fn validate_phase(state: &GameState, action: &GameAction) -> Result<(), SimulationError> {
    let actual=state.turn().phase_kind;
    let valid=match action.allowed_phase_family() {
        ActionPhaseFamily::DeploymentOnly => actual == PhaseKind::Deployment,
        ActionPhaseFamily::StartTurnOnly => actual == PhaseKind::AwaitingTurnStart,
        ActionPhaseFamily::DeploymentOrPlaying => matches!(actual,PhaseKind::Deployment|PhaseKind::Playing),
        ActionPhaseFamily::PlayingOnly => actual == PhaseKind::Playing,
    };
    if valid {Ok(())} else {Err(SimulationError::InvalidPhase)}
}

/// A pure preparation step may inspect state but must never mutate it.
pub(crate) trait RuleHandler {
    fn propose(&self, state: &GameState, command: &IssuedCommand) -> Result<ProposedAction, SimulationError>;
}
#[path = "action_rules/mod.rs"]
mod action_rules;
pub(crate) struct LegacyRulesUnderReconstruction;
impl RuleHandler for LegacyRulesUnderReconstruction {
    fn propose(&self, state: &GameState, command: &IssuedCommand) -> Result<ProposedAction, SimulationError> {
        // EXHAUSTIVE: adding a GameAction variant requires adding a routed, typed stub.
        match command.action() {
            GameAction::DeploymentStart => action_rules::deployment::deployment_start(state, command),
            GameAction::DeploymentEnd => action_rules::deployment::deployment_end(state, command),
            GameAction::StoreDeployUnit { unit_id, fp_identifier } => action_rules::deployment::deployment_store_deploy_to_unit(state, command, unit_id, fp_identifier),
            GameAction::EliteStoreDeployUnit { unit_id, fp_identifier } => action_rules::deployment::action_elite_store_deploy_to_unit(state, command, unit_id, fp_identifier),
            GameAction::StartTurn { complete } => action_rules::lifecycle::action_start_turn(state, command, complete),
            GameAction::EndTurn => action_rules::lifecycle::action_end_turn(state, command),
            GameAction::EndGame => action_rules::lifecycle::action_end_game(state, command),
            GameAction::Surrender => action_rules::lifecycle::action_surrender_game(state, command),
            GameAction::DebugEndGame { objectives } => action_rules::lifecycle::action_debug_end_game(state, command, objectives),
            GameAction::Move { unit_id, route } => action_rules::movement::action_move(state, command, unit_id, route),
            GameAction::Combat { att_id, dfe_id } => action_rules::combat::action_combat(state, command, att_id, dfe_id),
            GameAction::DeployTruck { uv } => action_rules::logistics::action_deploy_truck(state, command, uv),
            GameAction::ReorganizeTruck { uv } => action_rules::logistics::action_reorg_truck(state, command, uv),
            GameAction::SetTrucks { trucks } => action_rules::logistics::action_set_trucks(state, command, trucks),
            GameAction::EnrouteUnit { unit_id, uv } => action_rules::movement::action_enroute_unit(state, command, unit_id, uv),
            GameAction::EnrouteHq { hq_id, uv } => action_rules::movement::action_enroute_hq(state, command, hq_id, uv),
            GameAction::HqMove { hq_id, uv } => action_rules::headquarters::action_hq_move(state, command, hq_id, uv),
            GameAction::HqReorganize { hq_id } => action_rules::headquarters::action_hq_reorg(state, command, hq_id),
            GameAction::HqUpgrade { hq_id, desc } => action_rules::headquarters::action_hq_upgrade(state, command, hq_id, desc),
            GameAction::BridgeRepair { hq_id, uvt } => action_rules::infrastructure::action_bridge_repair(state, command, hq_id, uvt),
            GameAction::BridgeDestroy { hq_id, uvt } => action_rules::infrastructure::action_bridge_destroy(state, command, hq_id, uvt),
            GameAction::BridgeCreate { hq_id, uvt } => action_rules::infrastructure::action_bridge_create(state, command, hq_id, uvt),
            GameAction::RiverCrossing { hq_id, unit_id, uv } => action_rules::infrastructure::action_river_crossing(state, command, hq_id, unit_id, uv),
            GameAction::AssaultCrossing { hq_id, att_id, dfe_id } => action_rules::combat::action_assault_crossing(state, command, hq_id, att_id, dfe_id),
            GameAction::Entrench { hq_id, unit_id } => action_rules::headquarters::action_entrenchment(state, command, hq_id, unit_id),
            GameAction::EmergencySupply { hq_id, unit_id } => action_rules::logistics::action_supply_emergency(state, command, hq_id, unit_id),
            GameAction::MotorPool { hq_id, unit_id } => action_rules::logistics::action_motor_pool(state, command, hq_id, unit_id),
            GameAction::SupplyDump { hq_id, unit_id } => action_rules::logistics::action_supply_dump(state, command, hq_id, unit_id),
            GameAction::Pindown { hq_id, att_id, dfe_id } => action_rules::combat::action_pindown(state, command, hq_id, att_id, dfe_id),
            GameAction::SetPieceAttack { hq_id, att_id, dfe_id } => action_rules::combat::action_set_piece_attack(state, command, hq_id, att_id, dfe_id),
            GameAction::SuppressiveFire { hq_id, att_id, dfe_id } => action_rules::combat::action_suppressive_fire(state, command, hq_id, att_id, dfe_id),
            GameAction::NoRetreat { hq_id, unit_id } => action_rules::headquarters::action_no_retreat(state, command, hq_id, unit_id),
            GameAction::Rearguard { hq_id, unit_id } => action_rules::headquarters::action_rearguard(state, command, hq_id, unit_id),
            GameAction::ElasticDefense { hq_id, unit_id } => action_rules::headquarters::action_elastic_defense(state, command, hq_id, unit_id),
            GameAction::ReconInForce { hq_id, unit_id, uv } => action_rules::headquarters::action_recon_in_force(state, command, hq_id, unit_id, uv),
            GameAction::Deploy { hq_id, unit_id, fp_identifier } => action_rules::reinforcements::action_deploy(state, command, hq_id, unit_id, fp_identifier),
            GameAction::Reorg { hq_id, unit_id, fp_identifier } => action_rules::reinforcements::action_reorg(state, command, hq_id, unit_id, fp_identifier),
            GameAction::Transfer { hq_id, from_unit_id, to_unit_id, fp_identifier } => action_rules::reinforcements::action_transfer(state, command, hq_id, from_unit_id, to_unit_id, fp_identifier),
            GameAction::SecurityUnit { hq_id, nationality, uv, steps, name_brief, name_full } => action_rules::reinforcements::action_security_unit(state, command, hq_id, nationality, uv, steps, name_brief, name_full),
            GameAction::AirAttack { dfe_id } => action_rules::air_naval_support::action_air_attack(state, command, dfe_id),
            GameAction::SaturationStrike { dfe_id } => action_rules::air_naval_support::action_saturation_strike(state, command, dfe_id),
            GameAction::FlyingArtillery { dfe_id } => action_rules::air_naval_support::action_flying_artillery(state, command, dfe_id),
            GameAction::PrecisionBombing { uv, uvt } => action_rules::air_naval_support::action_precision_bombing(state, command, uv, uvt),
            GameAction::NavalBombardment { dfe_id } => action_rules::air_naval_support::action_naval_bombardment(state, command, dfe_id),
            GameAction::AirSupply { unit_id } => action_rules::logistics::action_air_supply(state, command, unit_id),
            GameAction::LongRangeRecon { uv } => action_rules::air_naval_support::action_long_range_recon(state, command, uv),
            GameAction::NavalLanding { unit_id, uv } => action_rules::movement::action_naval_landing(state, command, unit_id, uv),
            GameAction::NavalAssault { att_id, dfe_id } => action_rules::combat::action_naval_assault(state, command, att_id, dfe_id),
            GameAction::ParaDrop { unit_id, uv } => action_rules::movement::action_para_drop(state, command, unit_id, uv),
            GameAction::RecoupCard { position } => action_rules::cards::action_recoup_card(state, command, position),
            GameAction::ChangeCardPosition { from_position, to_position } => action_rules::cards::action_change_card_position(state, command, from_position, to_position),
            GameAction::AddPendingCard { position, card_type, unit_id } => action_rules::cards::action_add_pending_card(state, command, position, card_type, unit_id),
            GameAction::PlayCard { position } => action_rules::cards::action_play_card(state, command, position),
            GameAction::CardTruck { position, hq_id } => action_rules::cards::action_card_truck(state, command, position, hq_id),
            GameAction::CardPowerHq { position, hq_id } => action_rules::cards::action_power_hq(state, command, position, hq_id),
            GameAction::CardEliteStore { position } => action_rules::cards::action_card_elite_store(state, command, position),
            GameAction::CardEspionage { position } => action_rules::cards::action_card_espionage(state, command, position),
            GameAction::CardArtyPrep { position } => action_rules::cards::action_card_arty_prep(state, command, position),
            GameAction::CardSabotage { position, uv, uvt } => action_rules::cards::action_card_sabotage(state, command, position, uv, uvt),
            GameAction::TacticalNavalLanding { position, uv } => action_rules::cards::action_tactical_naval_landing(state, command, position, uv),
            GameAction::TacticalNavalAssault { position, dfe_id } => action_rules::cards::action_tactical_naval_assault(state, command, position, dfe_id),
            GameAction::TacticalNavalInFog { position, uv } => action_rules::cards::action_tactical_naval_in_fow(state, command, position, uv),
            GameAction::TacticalParaDrop { position, uv } => action_rules::cards::action_tactical_para_drop(state, command, position, uv),
        }
    }
}

/// Only this module can mint the `Validated` type. A raw intent cannot
/// accidentally reach the rule handler without passing the gate.
struct Validated { command: IssuedCommand }

fn authorize(state: &GameState, command: IssuedCommand) -> Result<Validated, SimulationError> {
    if command.expected_revision() != state.revision() {
        return Err(SimulationError::StaleCommand {
            expected: command.expected_revision(), actual: state.revision(),
        });
    }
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
struct Prepared { validated: Validated, effects: ProposedAction }

fn prepare(state: &GameState, validated: Validated, rules: &impl RuleHandler)
    -> Result<Prepared, SimulationError>
{
    let effects = rules.propose(state, &validated.command)?;
    Ok(Prepared { validated, effects })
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
    state: &mut GameState, command: IssuedCommand, rules: &impl RuleHandler,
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
        GameState::empty_for_tests(Arc::new(HexMap::empty_for_tests()), crate::TurnState {
            turn: 1, phase_index: 0, active_faction: FactionId(1),
            phase_kind, action_ordinal: 0,
        })
    }
    #[test]
    fn unimplemented_valid_action_does_not_mutate_state() {
        let mut state = state(PhaseKind::Playing);
        let before = state.clone();
        let command = IssuedCommand::for_tests(0, ActionActor::Human(FactionId(1)), GameAction::Move {
            unit_id: uoc_domain::UnitId(1), route: vec![HexId(1), HexId(2)]
        });
        assert_eq!(execute_with(&mut state, command, &LegacyRulesUnderReconstruction), Err(SimulationError::NotImplemented("action_move")));
        assert_eq!(state, before);
    }
    #[test]
    fn trusted_debug_command_fails_before_rule_execution() {
        let mut state = state(PhaseKind::Playing);
        // Construct debug payload only in domain crate, so test the access metadata.
        assert_eq!(uoc_domain::ActionKind::DebugEndGame.spec().access, ActionAccess::TrustedDebug);
        let command = IssuedCommand::for_tests(0, ActionActor::Human(FactionId(1)), GameAction::StartTurn { complete: true });
        assert_eq!(execute_with(&mut state, command, &LegacyRulesUnderReconstruction), Err(SimulationError::PermissionDenied));
    }
}
