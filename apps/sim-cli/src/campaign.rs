use super::saves;
use super::{Battle, ResultBox, factions, load, play, root};
use std::{collections::BTreeMap, io, path::Path};
use uoc_campaign::{CampaignPhase, CampaignState, ConferenceDifficulty};
use uoc_persistence::{
    Digest, SaveId, SaveRepository, SqliteSaveRepository, replay::BattleJournal,
};

use uoc_domain::{CampaignId, ScenarioId};
use uoc_scenario::campaign_route::{CampaignRoute, SegmentUnits};

fn bind(hash: &mut blake3::Hasher, value: &str) {
    hash.update(&(value.len() as u64).to_le_bytes());
    hash.update(value.as_bytes());
}

fn slot(index: usize) -> ResultBox<SaveId> {
    Ok(SaveId::parse(format!("campaign-{index:010}"))?)
}

pub(crate) fn campaign(directory: &str, segments: &[String], vs_ai: bool) -> ResultBox<()> {
    let source = root("UOC_SOURCE_ROOT")?;
    let parquet = root("UOC_PARQUET_ROOT")?;
    let directory = Path::new(directory);
    let (difficulty, segments) = match segments {
        [flag, level, rest @ ..] if flag == "--difficulty" => (
            Some(match level.as_str() {
                "unmodified" => ConferenceDifficulty::Unmodified,
                "classic" => ConferenceDifficulty::Classic,
                "hard" => ConferenceDifficulty::Hard,
                _ => return Err("invalid conference difficulty".into()),
            }),
            rest,
        ),
        _ => (None, segments),
    };
    let (database, segments) = match segments {
        [flag, path, rest @ ..] if flag == "--new" || flag == "--resume" => {
            let path = Path::new(path);
            if (flag == "--new" && path.try_exists()?) || (flag == "--resume" && !path.is_file()) {
                return Err("expected a new database or an existing campaign to resume".into());
            }
            (Some((path, flag == "--resume")), rest)
        }
        _ => (None, segments),
    };
    let mut chain = blake3::Hasher::new();
    chain.update(b"local-campaign-replay-v1");
    bind(&mut chain, directory.to_str().ok_or("invalid directory")?);
    bind(
        &mut chain,
        match difficulty {
            None => "unset",
            Some(ConferenceDifficulty::Unmodified) => "unmodified",
            Some(ConferenceDifficulty::Classic) => "classic",
            Some(ConferenceDifficulty::Hard) => "hard",
        },
    );
    for part in segments {
        bind(&mut chain, part);
    }
    let mut saved = std::collections::VecDeque::new();
    if let Some((path, true)) = database {
        let file = path.to_owned();
        let catalog =
            std::thread::spawn(move || SqliteSaveRepository::open_read_only(&file)?.list_slots())
                .join()
                .map_err(|_| "catalog worker stopped")??;
        if catalog.is_empty() {
            return Err("empty campaign".into());
        }
        for (index, row) in catalog.into_iter().enumerate() {
            if row.save_id != slot(index)? {
                return Err("invalid campaign sequence".into());
            }
            saved.push_back(ScenarioId(row.scenario_id));
        }
    }
    let split = segments
        .iter()
        .position(|s| s.starts_with('@'))
        .unwrap_or(segments.len());
    let (segments, conferences) = segments.split_at(split);
    if database.is_some() && !conferences.is_empty() && difficulty.is_none() {
        eprintln!(
            "Specify --difficulty unmodified, classic or hard before saving a conference route."
        );
        return Err("missing conference difficulty".into());
    }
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
    let mut pending = conferences.iter().enumerate();
    let mut last_head = Digest::ZERO;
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
    if database.is_some() {
        saves::tree(&mut chain, &source, &directory.join("fronts"))?;
    }
    let player = *factions()
        .get(route.player_faction.as_str())
        .ok_or("unknown campaign faction")?;
    let mut names = BTreeMap::new();
    let mut groups = Vec::new();
    let mut models = BTreeMap::new();
    let mut changes = route.segment_units;
    let mut current = std::sync::Arc::new(SegmentUnits::default());
    let mut entries = BTreeMap::new();
    for (index, group) in route.situations.into_iter().enumerate() {
        if let Some(next) = changes.remove(&index) {
            current = std::sync::Arc::new(next);
            entries.insert(index, current.clone());
        }
        let mut ids = Vec::new();
        for name in group {
            let id = ScenarioId(u32::try_from(names.len() + 1)?);
            models.insert(id, current.clone());
            names.insert(id, name);
            ids.push(id);
        }
        groups.push(ids);
    }
    let mut state = CampaignState::new(CampaignId(1), player, groups)?
        .with_route_hqs(route.persistent_hqs, route.segment_starts)?;
    let prepare = |id: ScenarioId,
                   name: &str,
                   campaign: Option<&CampaignState>,
                   upgrades: &SegmentUnits|
     -> ResultBox<Battle> {
        let path = directory.join("scenarios").join(name);
        let battle = load(&source, &parquet, &path, id, campaign, upgrades)?;
        if !battle.scored || battle.seats[0] != player {
            return Err("requires a scored battle with campaign player first".into());
        }
        Ok(battle)
    };
    // Validate the entire itinerary before committing hours to the first map.
    // Drop each session immediately to keep peak memory bounded to one map.
    for &id in names.keys() {
        println!("Checking {} ...", names[&id]);
        prepare(id, &names[&id], None, &models[&id])?;
    }
    println!(
        "Local route | faction {} | {} battles | {}",
        player.0,
        names.len(),
        if database.is_some() {
            "autosave"
        } else {
            "no saves"
        }
    );
    loop {
        while let CampaignPhase::Ready(index) = state.phase() {
            if let Some(upgrades) = entries.remove(&index) {
                state.upgrade_segment_units(&upgrades);
            }
            println!(
                "Stage {} | {} victories | earned prestige {}",
                index + 1,
                state.history().len(),
                state.prestige_by_faction[&player]
            );
            let choices: Vec<_> = state.available().collect();
            for id in &choices {
                println!("{}  {}", id.0, names[id]);
            }
            let resume = saved.pop_front();
            let id = if let Some(id) = resume {
                if !choices.contains(&id) {
                    return Err("saved battle unavailable".into());
                }
                id
            } else if let [id] = choices.as_slice() {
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
            let mut battle = prepare(id, &names[&id], Some(&state), &models[&id])?;
            let mut journal = if let Some((path, _)) = database {
                let key = slot(state.history().len())?;
                let dir = directory.join("scenarios").join(&names[&id]);
                let mut identity =
                    saves::identity(&source, &parquet, &dir, &battle.map_name, vs_ai)?;
                identity.scenario = id;
                chain.update(&id.0.to_le_bytes());
                chain.update(&identity.assets.0);
                identity.assets = Digest(*chain.finalize().as_bytes());
                Some(if resume.is_some() {
                    if let Some(snapshot) = BattleJournal::campaign_settlement(
                        path,
                        &key,
                        identity,
                        &battle.session,
                        &battle.campaign_ids,
                    )? {
                        state.start(id)?;
                        state.commit_with_roster(&snapshot.result, snapshot.forces)?;
                        last_head = snapshot.head;
                        chain.update(&last_head.0);
                        println!("Restored campaign settlement | {}", names[&id]);
                        continue;
                    }
                    let (log, session) =
                        BattleJournal::resume(path, key, identity, battle.session)?;
                    if !saved.is_empty()
                        && session.active_phase().2 != uoc_domain::PhaseKind::Completed
                    {
                        log.close()?;
                        return Err("unfinished battle before later slot".into());
                    }
                    battle.session = session;
                    log
                } else {
                    BattleJournal::create(path, key, identity, &battle.session)?
                })
            } else {
                None
            };
            state.start(id)?;
            println!("Playing {}", names[&id]);
            let played_battle = play(battle, vs_ai, id, true, journal.as_mut());
            if let Some(log) = journal {
                last_head = log.head_digest();
                chain.update(&last_head.0);
                log.close()?;
            }
            let Some((result, roster)) = played_battle? else {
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
        let Some((ordinal, spec)) = pending.next() else {
            break;
        };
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
                "{}  {} | cost {} | base reward {} {}",
                index + 1,
                plan.segment,
                plan.cost,
                plan.base_reward,
                if plan.affordable {
                    ""
                } else {
                    "(insufficient prestige)"
                }
            );
        }
        let ordinal = u32::try_from(ordinal)?;
        let context = Digest(*chain.finalize().as_bytes());
        let previous_slot = slot(
            state
                .history()
                .len()
                .checked_sub(1)
                .ok_or("missing battle")?,
        )?;
        let recorded = if let Some((path, true)) = database {
            let file = path.to_owned();
            let tag = tag.to_owned();
            let key = previous_slot.clone();
            std::thread::spawn(move || {
                SqliteSaveRepository::open_read_only(&file)?
                    .conference_choice(ordinal, context, &tag, &key)
            })
            .join()
            .map_err(|_| "conference reader stopped")??
        } else {
            None
        };
        if recorded.is_none() && !saved.is_empty() {
            return Err("missing conference before saved battle".into());
        }
        let plan = if let Some(segment) = &recorded {
            plans
                .iter()
                .find(|p| p.segment == *segment && p.affordable)
                .ok_or("saved conference plan is no longer available")?
        } else if plans.len() == 1 {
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
        let upgrades = std::sync::Arc::new(SegmentUnits::load(
            &source,
            directory,
            front,
            &plan.segment,
        )?);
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
                prepare(id, &name, None, &upgrades)?;
                models.insert(id, upgrades.clone());
                extra.insert(id, name);
                group.push(id);
            }
            groups.push(group);
        }
        if plan.base_reward != 0 && difficulty.is_none() {
            eprintln!("This plan requires --difficulty unmodified, classic or hard.");
            return Err("missing conference difficulty".into());
        }
        state.approve_with_difficulty(&input, &plan.segment, groups, difficulty)?;
        if let Some((path, _)) = database {
            if recorded.is_some() {
                println!("Restored conference {tag} | {}", plan.segment);
            } else {
                let file = path.to_owned();
                let tag = tag.to_owned();
                let selected = plan.segment.clone();
                std::thread::spawn(move || {
                    SqliteSaveRepository::open(&file)?.append_conference_choice(
                        ordinal,
                        context,
                        &tag,
                        &selected,
                        &previous_slot,
                        last_head,
                    )
                })
                .join()
                .map_err(|_| "conference writer stopped")??;
            }
        }
        state.upgrade_segment_units(&upgrades);
        bind(&mut chain, &plan.segment);
        chosen = plan.segment.clone();
        played.insert(chosen.clone());
        names.extend(extra);
        println!(
            "Approved {chosen} | remaining prestige {}",
            state.balance(initial)?
        );
    }
    if !saved.is_empty() {
        return Err("unconsumed campaign slots".into());
    }
    println!(
        "Route {:?} | earned prestige {}",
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
