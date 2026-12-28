//! Trusted local hot-seat terminal. Only print the active faction's projection.
use super::SimulationSession;
use std::{
    collections::BTreeMap,
    io::{self, BufRead},
    path::{Path, PathBuf},
};
use uoc_domain::{ActionIntent, FactionId, GameAction, HexId, PhaseKind, ScenarioId, UnitId};
use uoc_scenario::{
    scenario_rasters::ScenarioRasters, supply_config::SupplyConfig,
    terrain_supply::TerrainSupplyTable,
};
use uoc_simulation::WeatherKind;

fn root(name: &str) -> io::Result<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("missing {name}")))
}

type ResultBox<T> = Result<T, Box<dyn std::error::Error>>;
struct Battle {
    map_name: String,
    session: SimulationSession,
    seats: [FactionId; 2],
    weather: WeatherKind,
    scored: bool,
    campaign_ids: std::collections::BTreeSet<UnitId>,
}

fn factions() -> BTreeMap<&'static str, FactionId> {
    BTreeMap::from([
        ("allies", FactionId(1)),
        ("axis", FactionId(2)),
        ("soviet", FactionId(3)),
    ])
}

fn load(
    source: &Path,
    parquet: &Path,
    directory: &Path,
    id: ScenarioId,
    campaign: Option<&uoc_campaign::CampaignState>,
    upgrades: &uoc_scenario::campaign_route::SegmentUnits,
) -> ResultBox<Battle> {
    let base = source.join("_packages/base");
    let factions = factions();
    let layers = ScenarioRasters::load(source, parquet, directory, &factions, 1_000_000)?;
    let [first, second] = layers.turn_sequence;
    let terrain = TerrainSupplyTable::load(&base.join("config/terrain"))?;
    let config = SupplyConfig::load(&base.join("config/game.yml"))?;
    let mut doc =
        layers.load_segment_battle(id, &terrain, &base.join("data/entity_types"), upgrades)?;
    let campaign_ids = doc
        .strengths
        .iter()
        .filter_map(|(&id, row)| row.campaign_identity.then_some(id))
        .collect();
    if let Some(state) = campaign {
        let report = state.prepare_roster(&mut doc);
        println!(
            "Returning HQs {} | returning units {} | rebuilt {} | steps from HQ {} | granted steps {} | scenario defaults {}",
            report.returning_hqs,
            report.returning,
            report.rebuilt,
            report.pool_steps,
            report.granted_steps,
            report.scenario_defaults
        );
    }
    let weather = WeatherKind::from_local_hint(doc.scenario.balance.weather_hint.as_deref())?;
    // Explicit portfolio defaults for this local host only.
    let scored = !doc.objective_rules.is_empty();
    let session = SimulationSession::from_battle_document(
        doc,
        &layers,
        &terrain,
        &config,
        0,
        weather,
        4,
        [],
    )?;
    Ok(Battle {
        map_name: layers.map_name().to_owned(),
        session,
        seats: [first, second],
        weather,
        scored,
        campaign_ids,
    })
}

pub(super) fn run(directory: &str, vs_ai: bool) -> ResultBox<()> {
    let battle = load(
        &root("UOC_SOURCE_ROOT")?,
        &root("UOC_PARQUET_ROOT")?,
        Path::new(directory),
        ScenarioId(1),
        None,
        &Default::default(),
    )?;
    play(battle, vs_ai, ScenarioId(1), false, None)?;
    Ok(())
}

fn play(
    battle: Battle,
    vs_ai: bool,
    scenario: ScenarioId,
    campaign: bool,
    mut journal: Option<&mut uoc_persistence::replay::BattleJournal>,
) -> ResultBox<
    Option<(
        uoc_campaign::BattleOutcome,
        uoc_scenario::campaign_route::ReturningForces,
    )>,
> {
    let Battle {
        mut session,
        seats: [first, second],
        weather,
        campaign_ids,
        ..
    } = battle;
    println!("Original rules | seed 0 | weather {weather:?} | default HQ range 4");
    if vs_ai {
        println!(
            "You control faction {}. The computer controls faction {}.",
            first.0, second.0
        );
    }
    println!("Commands use numeric unit and hex IDs");
    println!(
        "show | goals | route UNIT HEX | move UNIT HEX | attack UNIT ENEMY | deploy-end | end | start | surrender | quit"
    );
    let stdin = io::stdin();
    let mut lines = stdin.lock().lines();
    loop {
        let (turn, side, phase) = session.active_phase();
        println!(
            "Turn {turn} | faction {} | {phase:?} | revision {}",
            side.0,
            session.revision()
        );
        if phase == PhaseKind::Completed {
            match session.battle_result() {
                Some((uoc_simulation::BattleOutcome::Surrender, Some(side))) => {
                    println!("Faction {} surrendered.", side.0)
                }
                Some((result, _)) => println!("Faction {} finished with {result:?}.", first.0),
                None => println!("Battle ended without a scored objective set."),
            }
            print_goals(&session, first)?;
            if !vs_ai {
                print_goals(&session, second)?;
            }
            if !campaign {
                return Ok(None);
            }
            let exit = session.campaign_exit(&campaign_ids)?;
            if let Some(log) = journal.as_ref() {
                log.save_campaign_exit(&exit)?;
            }
            return Ok(Some((
                uoc_campaign::BattleOutcome {
                    scenario,
                    player: first,
                    opponent: second,
                    winner: Some(exit.winner()),
                    objective_prestige: exit.prestige(),
                },
                exit.into_forces(),
            )));
        }
        if vs_ai && side == second {
            computer_phase(&mut session, side, phase, &mut journal)?;
            continue;
        }
        let Some(line) = lines.next() else { break };
        let line = line?;
        let tokens: Vec<_> = line.split_whitespace().collect();
        let action = match tokens.as_slice() {
            ["quit"] => break,
            ["surrender"] => GameAction::Surrender,
            ["goals"] => {
                print_goals(&session, side)?;
                continue;
            }
            ["show"] => {
                let view = session.observe(side)?;
                for u in view.own_units() {
                    if let Some(at) = u.at {
                        println!(
                            "unit {} hex {} steps {} suppressed {} AP {} MP {} supply {}",
                            u.id.0,
                            at.0,
                            u.active_steps,
                            u.suppressed_steps,
                            u.action_points,
                            u.move_points,
                            u.supply_level
                        );
                    }
                }
                for e in view.enemy_contacts() {
                    println!("contact {} hex {}", e.id.0, e.last_seen_at.0);
                }
                println!(
                    "visible {:?}",
                    view.visible_hexes().iter().map(|h| h.0).collect::<Vec<_>>()
                );
                continue;
            }
            ["deploy-end"] => GameAction::DeploymentEnd,
            ["start"] => GameAction::StartTurn { complete: false },
            ["end"] => GameAction::EndTurn,
            [verb, unit, target] if matches!(*verb, "route" | "move" | "attack") => {
                let (Ok(id), Ok(dest)) = (unit.parse::<u32>(), target.parse::<u32>()) else {
                    println!("Expected two numeric IDs");
                    continue;
                };
                let unit_id = UnitId(id);
                if *verb == "attack" {
                    GameAction::Combat {
                        att_id: unit_id,
                        dfe_id: UnitId(dest),
                    }
                } else {
                    let Ok(Some(route)) = session.movement_route(side, unit_id, HexId(dest)) else {
                        println!("No legal route available");
                        continue;
                    };
                    if *verb == "route" {
                        println!("{:?}", route.iter().map(|h| h.0).collect::<Vec<_>>());
                        continue;
                    }
                    GameAction::Move { unit_id, route }
                }
            }
            _ => {
                println!("Unknown command or missing argument");
                continue;
            }
        };
        let intent = ActionIntent::new(session.revision(), action);
        match session.player_seat(side).submit(intent) {
            Ok(transition) => saves::record(&mut journal, &transition)?,
            Err(_) => println!("Command could not be committed"),
        }
    }
    Ok(None)
}

fn print_goals(
    session: &SimulationSession,
    side: FactionId,
) -> Result<(), Box<dyn std::error::Error>> {
    let view = session.observe(side)?;
    let mut count = 0;
    if let Some(total) = session.objective_prestige(side) {
        println!("Objective prestige earned: {total}");
    }
    for (id, goal) in session.battle_goals(side) {
        let at = view
            .visible_objectives()
            .iter()
            .find(|o| o.id == id)
            .and_then(|o| o.at);
        let category = if goal.primary { "Primary" } else { "Secondary" };
        let location = match goal.rule.condition {
            uoc_scenario::scenario_rasters::battle::GoalCondition::UnitKill => String::new(),
            _ => at.map_or_else(|| " at unknown hex".into(), |h| format!(" at hex {}", h.0)),
        };
        println!(
            "{category} goal {}{location} | deadline {} | {:?} | {:?} | reward {:?}",
            id.0, goal.rule.deadline, goal.rule.condition, goal.status, goal.rule.reward
        );
        count += 1;
    }
    if count == 0 {
        println!("No timed objectives for faction {}.", side.0);
    }
    Ok(())
}

fn computer_phase(
    session: &mut SimulationSession,
    side: FactionId,
    phase: PhaseKind,
    journal: &mut Option<&mut uoc_persistence::replay::BattleJournal>,
) -> Result<(), Box<dyn std::error::Error>> {
    use uoc_planning::{
        ActionCommitFeedback, ActionCommitStatus, AiPulse, SearchBudget, basic::BasicOpponent,
        coordinator::RejectionClass,
    };
    use uoc_simulation::SimulationError;
    let stop = || io::Error::other("computer turn interrupted before completion");
    let boundary = match phase {
        PhaseKind::Deployment => GameAction::DeploymentEnd,
        PhaseKind::AwaitingTurnStart => GameAction::StartTurn { complete: false },
        PhaseKind::Completed => return Ok(()),
        PhaseKind::Playing => {
            let mut opponent = BasicOpponent::begin(side);
            let budget = SearchBudget::new(250_000, 4096)?;
            let mut remaining = 4096usize;
            loop {
                remaining = remaining.checked_sub(1).ok_or_else(stop)?;
                let view = session.tactical_observation(side).map_err(|_| stop())?;
                match opponent.tick(&view, budget)? {
                    AiPulse::Proposal(p) => {
                        let intent = ActionIntent::new(p.expected_revision, p.action);
                        let status = match session.ai_seat(side).submit(intent) {
                            Ok(transition) => {
                                saves::record(journal, &transition)?;
                                ActionCommitStatus::Accepted {
                                    revision: session.revision(),
                                }
                            }
                            Err(e) => ActionCommitStatus::Rejected {
                                reason: match e {
                                    SimulationError::Rejected(_) => RejectionClass::InvalidAction,
                                    SimulationError::StaleCommand { .. } => {
                                        RejectionClass::StaleRevision
                                    }
                                    SimulationError::PermissionDenied => {
                                        RejectionClass::PermissionDenied
                                    }
                                    _ => RejectionClass::InternalFailure,
                                },
                            },
                        };
                        let fatal = matches!(
                            &status,
                            ActionCommitStatus::Rejected {
                                reason: RejectionClass::InternalFailure
                                    | RejectionClass::PermissionDenied
                            }
                        );
                        opponent.feedback(ActionCommitFeedback { id: p.id, status })?;
                        if fatal {
                            return Err(stop().into());
                        }
                    }
                    AiPulse::Interrupted { .. } => continue,
                    AiPulse::FinishedTurn => break,
                    AiPulse::AwaitingCommit { .. }
                    | AiPulse::BlockedOnEvidence { .. }
                    | AiPulse::NeedObservation { .. } => return Err(stop().into()),
                }
            }
            // The host alone decides when a no-candidate result ends the phase.
            GameAction::EndTurn
        }
    };
    let intent = ActionIntent::new(session.revision(), boundary);
    let transition = session.ai_seat(side).submit(intent).map_err(|_| stop())?;
    saves::record(journal, &transition)?;
    Ok(())
}

#[path = "campaign.rs"]
mod route;
pub(super) use route::campaign;

#[path = "saves.rs"]
pub(super) mod saves;
