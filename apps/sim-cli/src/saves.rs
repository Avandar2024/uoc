//! Installed-data fingerprints and the terminal's single-outstanding-write policy.
use super::{ResultBox, load, play, root};
use std::{
    fs,
    io::{self, Read},
    path::Path,
};
use uoc_domain::ScenarioId;
use uoc_persistence::{
    Digest, SaveId, SaveRepository, SqliteSaveRepository,
    replay::{BattleJournal, ReplayIdentity},
};
use uoc_simulation::Transition;

fn hash_file(path: &Path) -> io::Result<blake3::Hash> {
    let mut reader = fs::File::open(path)?;
    let mut h = blake3::Hasher::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize())
}

pub(super) fn tree(h: &mut blake3::Hasher, base: &Path, relative: &Path) -> ResultBox<()> {
    let path = base.join(relative);
    let meta = fs::symlink_metadata(&path)?;
    if meta.is_dir() {
        let mut children = fs::read_dir(&path)?.collect::<io::Result<Vec<_>>>()?;
        children.sort_by_key(|e| e.file_name());
        for e in children {
            tree(h, base, &relative.join(e.file_name()))?;
        }
    } else if meta.is_file() {
        let key = relative.to_str().ok_or("invalid asset path")?.as_bytes();
        h.update(&(key.len() as u64).to_le_bytes());
        h.update(key);
        h.update(hash_file(&path)?.as_bytes());
    } else {
        return Err("unsupported asset entry".into());
    }
    Ok(())
}

fn rules_digest(vs_ai: bool, executable: blake3::Hash, balance: [u8; 6]) -> Digest {
    let mut rules = blake3::Hasher::new();
    rules.update(b"uoc-local-rules-v2");
    rules.update(&[u8::from(vs_ai)]);
    rules.update(executable.as_bytes());
    rules.update(&balance);
    Digest(*rules.finalize().as_bytes())
}

pub(super) fn identity(
    source: &Path,
    parquet: &Path,
    dir: &Path,
    map: &str,
    vs_ai: bool,
) -> ResultBox<ReplayIdentity> {
    let mut h = blake3::Hasher::new();
    h.update(b"uoc-local-battle-assets-v1");
    let campaign = dir
        .parent()
        .and_then(Path::parent)
        .ok_or("missing campaign")?;
    let map_path = Path::new("_packages/base/data/maps").join(map);
    for path in [
        dir.to_owned(),
        campaign.join("units.yml"),
        campaign.join("main.yml"),
        "_packages/base/data/entity_types".into(),
        "_packages/base/config/game.yml".into(),
        "_packages/base/config/terrain".into(),
        map_path.join("map.yml"),
        map_path.join("features/cities"),
        map_path.join("features/bridges"),
    ] {
        tree(&mut h, source, &path)?;
    }
    h.update(b"parquet");
    tree(&mut h, parquet, dir)?;
    tree(&mut h, parquet, &map_path.join("game_data"))?;
    Ok(ReplayIdentity {
        scenario: ScenarioId(1),
        assets: Digest(*h.finalize().as_bytes()),
        rules: rules_digest(
            vs_ai,
            hash_file(&std::env::current_exe()?)?,
            uoc_simulation::balance_identity(),
        ),
    })
}

pub(crate) fn saved(
    directory: &str,
    vs_ai: bool,
    operation: &str,
    database: &str,
    slot: &str,
) -> ResultBox<()> {
    let source = root("UOC_SOURCE_ROOT")?;
    let parquet = root("UOC_PARQUET_ROOT")?;
    let dir = Path::new(directory);
    let path = Path::new(database);
    let id = SaveId::parse(slot)?;
    let mut battle = load(
        &source,
        &parquet,
        dir,
        ScenarioId(1),
        None,
        &Default::default(),
    )?;
    let identity = identity(&source, &parquet, dir, &battle.map_name, vs_ai)?;
    if operation == "--verify" {
        let db = path.to_owned();
        let key = id.clone();
        let save = std::thread::spawn(move || {
            SqliteSaveRepository::open_read_only(&db)?.load_untrusted(&key)
        })
        .join()
        .map_err(|_| "verification worker stopped")??;
        let verified = identity.restore(&id, battle.session, &save)?;
        let (turn, side, phase) = verified.active_phase();
        println!(
            "Slot {slot} | replay verified to revision {} | turn {turn} | faction {} | {phase:?}",
            verified.revision(),
            side.0
        );
        return Ok(());
    }
    let mut journal = if operation == "--resume" {
        let (journal, restored) = BattleJournal::resume(path, id, identity, battle.session)?;
        battle.session = restored;
        journal
    } else {
        BattleJournal::create(path, id, identity, &battle.session)?
    };
    println!(
        "Slot {slot} | durable revision {} | autosave after every committed action",
        journal.revision()
    );
    let result = play(battle, vs_ai, ScenarioId(1), false, Some(&mut journal));
    let revision = journal.revision();
    journal.close()?;
    println!("Slot {slot} | last confirmed revision {revision}");
    result?;
    Ok(())
}

pub(crate) fn list(database: &str) -> ResultBox<()> {
    let path = Path::new(database).to_owned();
    if !path.is_file() {
        return Err("missing database".into());
    }
    let slots =
        std::thread::spawn(move || SqliteSaveRepository::open_read_only(&path)?.list_slots())
            .join()
            .map_err(|_| "catalog worker stopped")??;
    if slots.is_empty() {
        println!("No saves");
    }
    for m in slots {
        println!("{} | revision {}", m.save_id.as_str(), m.head_revision);
    }
    Ok(())
}

pub(super) fn record(
    journal: &mut Option<&mut BattleJournal>,
    transition: &Transition,
) -> ResultBox<()> {
    if let Some(j) = journal {
        if j.append(transition).is_err() {
            eprintln!(
                "Write not confirmed at revision {}. Play stopped. Reopen the slot to check its durable revision.",
                transition.delta().after_revision()
            );
            return Err("autosave interrupted".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_rules_bind_mode_executable_and_effective_balance() {
        let exe = blake3::hash(b"build");
        let balance = uoc_simulation::balance_identity();
        let rules = rules_digest(false, exe, balance);
        assert_ne!(rules, rules_digest(true, exe, balance));
        assert_ne!(rules, rules_digest(false, blake3::hash(b"other"), balance));
        for index in 0..balance.len() {
            let mut changed = balance;
            changed[index] ^= 1;
            assert_ne!(rules, rules_digest(false, exe, changed));
        }
    }

    #[test]
    fn v1_slot_is_rejected_before_replay() -> ResultBox<()> {
        use uoc_persistence::PersistenceError;
        use uoc_simulation::SimulationSession;

        let scenario = uoc_scenario::fixtures::synthetic_duel();
        let session = SimulationSession::from_scenario(&scenario)?;
        let exe = blake3::hash(b"build");
        let mut old = blake3::Hasher::new();
        old.update(b"uoc-local-rules-v1");
        old.update(&[0]);
        old.update(exe.as_bytes());
        let previous = ReplayIdentity {
            scenario: scenario.id,
            assets: Digest::ZERO,
            rules: Digest(*old.finalize().as_bytes()),
        };
        let id = SaveId::parse("old-slot")?;
        let mut db = SqliteSaveRepository::open(Path::new(":memory:"))?;
        let (manifest, checkpoint) = previous.create(id.clone(), &session)?;
        db.create_slot(&manifest, &checkpoint)?;
        let saved = db.load_untrusted(&id)?;
        let current = ReplayIdentity {
            rules: rules_digest(false, exe, uoc_simulation::balance_identity()),
            ..previous
        };
        assert!(matches!(
            current.restore(&id, session, &saved),
            Err(PersistenceError::IncompatibleRuleset)
        ));
        Ok(())
    }
}
