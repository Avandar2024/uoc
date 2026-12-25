use super::{Battle, ResultBox, factions, load, play, root};
use std::{collections::BTreeMap, io, path::Path};
use uoc_campaign::{CampaignPhase, CampaignState};
use uoc_domain::{CampaignId, ScenarioId};
use uoc_scenario::campaign_route::CampaignRoute;

pub(crate) fn campaign(directory: &str, segments: &[String], vs_ai: bool) -> ResultBox<()> {
    let source = root("UOC_SOURCE_ROOT")?;
    let parquet = root("UOC_PARQUET_ROOT")?;
    let directory = Path::new(directory);
    let split = segments
        .iter()
        .position(|s| s.starts_with('@'))
        .unwrap_or(segments.len());
    let (segments, conferences) = segments.split_at(split);
    let mut conference_tags = std::collections::BTreeSet::new();
    for spec in conferences {
        let tag = spec
            .strip_prefix('@')
            .ok_or("unexpected segment after conference")?;
        if tag.is_empty()
            || !tag
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            || !conference_tags.insert(tag)
        {
            return Err("invalid or repeated conference".into());
        }
    }
    let mut pending = conferences.iter();
    let (front, previous) = segments
        .last()
        .and_then(|s| s.split_once('/'))
        .ok_or("missing first segment")?;
    let mut played = std::collections::BTreeSet::new();
    for segment in segments {
        let (f, name) = segment.split_once('/').ok_or("missing front")?;
        if !conferences.is_empty() && f != front {
            return Err("expected one front".into());
        }
        played.insert(name.to_owned());
    }
    let mut chosen = previous.to_owned();
    let route = CampaignRoute::load(&source, directory, segments)?;
    let player = *factions()
        .get(route.player_faction.as_str())
        .ok_or("unknown campaign faction")?;
    let mut names = BTreeMap::new();
    let mut groups = Vec::new();
    for group in route.situations {
        let mut ids = Vec::new();
        for name in group {
            let id = ScenarioId(u32::try_from(names.len() + 1)?);
            names.insert(id, name);
            ids.push(id);
        }
        groups.push(ids);
    }
    let mut state = CampaignState::new(CampaignId(1), player, groups)?
        .with_route_hqs(route.persistent_hqs, route.segment_starts)?;
    let prepare =
        |id: ScenarioId, name: &str, campaign: Option<&CampaignState>| -> ResultBox<Battle> {
            let path = directory.join("scenarios").join(name);
            let battle = load(&source, &parquet, &path, id, campaign)?;
            if !battle.scored || battle.seats[0] != player {
                return Err("requires a scored battle with campaign player first".into());
            }
            Ok(battle)
        };
    // Validate the entire itinerary before committing hours to the first map.
    // Drop each session immediately to keep peak memory bounded to one map.
    for &id in names.keys() {
        println!("Checking {} ...", names[&id]);
        prepare(id, &names[&id], None)?;
    }
    println!(
        "Local route | faction {} | {} battles | no saves",
        player.0,
        names.len()
    );
    loop {
        while let CampaignPhase::Ready(index) = state.phase() {
            println!(
                "Stage {} | {} victories | objective prestige {}",
                index + 1,
                state.history().len(),
                state.prestige_by_faction[&player]
            );
            let choices: Vec<_> = state.available().collect();
            for id in &choices {
                println!("{}  {}", id.0, names[id]);
            }
            let id = if let [id] = choices.as_slice() {
                *id
            } else {
                loop {
                    println!("Choose a battle number or quit");
                    let mut line = String::new();
                    if io::stdin().read_line(&mut line)? == 0 || line.trim() == "quit" {
                        return Ok(());
                    }
                    if let Ok(n) = line.trim().parse::<u32>()
                        && choices.contains(&ScenarioId(n))
                    {
                        break ScenarioId(n);
                    }
                }
            };
            let battle = prepare(id, &names[&id], Some(&state))?;
            state.start(id)?;
            println!("Playing {}", names[&id]);
            let Some((result, roster)) = play(battle, vs_ai, id, true, None)? else {
                return Ok(());
            };
            if result.winner.is_none() {
                eprintln!("Unscored battle. Campaign cannot advance.");
                return Err("missing result".into());
            }
            state.commit_with_roster(&result, roster)?;
        }
        if state.phase() != CampaignPhase::Won {
            break;
        }
        let Some(spec) = pending.next() else { break };
        let tag = spec.strip_prefix('@').ok_or("expected conference tag")?;
        let track = CampaignRoute::track(&source, directory, front, tag, &chosen)?;
        let initial = route.starting_prestige.ok_or("missing starting prestige")?;
        let input = uoc_campaign::ConferenceInput {
            front,
            tag,
            track: &track,
            starting_prestige: initial,
            names: &names,
            played: &played,
        };
        let plans = state.plans(&input)?;
        println!(
            "Conference {tag} | available prestige {}",
            state.balance(initial)?
        );
        for (index, plan) in plans.iter().enumerate() {
            println!(
                "{}  {} | cost {} {}",
                index + 1,
                plan.segment,
                plan.cost,
                if plan.affordable {
                    ""
                } else {
                    "(insufficient prestige)"
                }
            );
        }
        let plan = if plans.len() == 1 {
            &plans[0]
        } else {
            loop {
                println!("Select plan number or quit");
                let mut line = String::new();
                if io::stdin().read_line(&mut line)? == 0 || line.trim() == "quit" {
                    return Ok(());
                }
                if let Some(plan) = line
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .and_then(|v| v.checked_sub(1))
                    .and_then(|i| plans.get(i))
                    && plan.affordable
                {
                    break plan;
                }
            }
        };
        let next = CampaignRoute::next_segment(&source, directory, front, &plan.segment)?;
        let mut extra = BTreeMap::new();
        let mut groups = Vec::new();
        for situation in next {
            let mut group = Vec::new();
            for name in situation {
                if names.values().any(|s| s == &name) {
                    return Err("repeated battle".into());
                }
                let id = ScenarioId(u32::try_from(names.len() + extra.len() + 1)?);
                println!("Checking {name} ...");
                prepare(id, &name, None)?;
                extra.insert(id, name);
                group.push(id);
            }
            groups.push(group);
        }
        state.approve(&input, &plan.segment, groups)?;
        chosen = plan.segment.clone();
        played.insert(chosen.clone());
        names.extend(extra);
        println!(
            "Approved {chosen} | remaining prestige {}",
            state.balance(initial)?
        );
    }
    println!(
        "Route {:?} | objective prestige {}",
        state.phase(),
        state.prestige_by_faction[&player]
    );
    for result in state.history() {
        let status = if result.winner == Some(player) {
            "Victory"
        } else {
            "Defeat"
        };
        println!(
            "{} | {status} | prestige {}",
            names[&result.scenario], result.objective_prestige
        );
    }
    Ok(())
}
