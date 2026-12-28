//! Strategic settlement only. No live session can be constructed from this record.
use super::*;
use crate::{SaveRepository, SqliteSaveRepository};
use serde::Deserialize;
use std::collections::BTreeSet;
use uoc_domain::{FactionId, HqId, UnitId};
use uoc_scenario::{
    campaign_route::{ReturningForces, ReturningUnit},
    scenario_rasters::battle::HqBranch,
};
use uoc_simulation::CampaignExit;

pub struct CampaignSettlement {
    pub result: uoc_campaign::BattleOutcome,
    pub forces: ReturningForces,
    pub head: Digest,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settlement {
    version: u32,
    slot: String,
    scenario: u32,
    assets: [u8; 32],
    rules: [u8; 32],
    revision: u64,
    head: [u8; 32],
    seats: [u32; 2],
    winner: u32,
    prestige: i64,
    tokens: Vec<String>,
    units: Vec<Unit>,
    hqs: Vec<Hq>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Unit {
    id: u32,
    model: String,
    steps: u16,
    experience: u16,
    specialists: Vec<(String, bool)>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Hq {
    id: u32,
    branches: Vec<(String, u8, u8)>,
}

const BRANCHES: [(HqBranch, &str); 5] = [
    (HqBranch::ForcePool, "force_pool"),
    (HqBranch::Intel, "intel"),
    (HqBranch::Operations, "operations"),
    (HqBranch::Logistics, "logistics"),
    (HqBranch::Engineering, "engineering"),
];

impl BattleJournal {
    pub fn save_campaign_exit(&self, exit: &CampaignExit) -> PersistenceResult<()> {
        if !self.source.owns(exit) || exit.revision() != self.revision || self.revision == 0 {
            return Err(PersistenceError::IntegrityMismatch);
        }
        let forces = exit.forces();
        let mut hqs = Vec::new();
        for (id, levels) in &forces.hqs {
            let mut branches = Vec::new();
            for (branch, name) in BRANCHES {
                let &(level, suppressed) =
                    levels.get(&branch).ok_or(PersistenceError::InvalidFormat)?;
                branches.push((name.to_owned(), level, suppressed));
            }
            hqs.push(Hq { id: id.0, branches });
        }
        let record = Settlement {
            version: 1,
            slot: self.slot.as_str().to_owned(),
            scenario: self.identity.scenario.0,
            assets: self.identity.assets.0,
            rules: self.identity.rules.0,
            revision: self.revision,
            head: self.head.0,
            seats: exit.seats().map(|id| id.0),
            winner: exit.winner().0,
            prestige: exit.prestige(),
            tokens: forces.tokens.iter().cloned().collect(),
            units: forces
                .units
                .iter()
                .map(|(id, unit)| Unit {
                    id: id.0,
                    model: unit.model.clone(),
                    steps: unit.steps,
                    experience: unit.experience,
                    specialists: unit.specialists.clone(),
                })
                .collect(),
            hqs,
        };
        let mut bytes = Vec::new();
        ciborium::into_writer(&record, &mut bytes).map_err(|_| PersistenceError::InvalidFormat)?;
        let path = self.path.clone();
        let slot = self.slot.clone();
        let (revision, head) = (self.revision, self.head);
        std::thread::spawn(move || {
            SqliteSaveRepository::open(&path)?.insert_settlement(&slot, revision, head, &bytes)
        })
        .join()
        .map_err(|_| PersistenceError::WorkerStopped)?
    }

    pub fn campaign_settlement(
        path: &Path,
        slot: &SaveId,
        identity: ReplayIdentity,
        fresh: &SimulationSession,
        eligible: &BTreeSet<UnitId>,
    ) -> PersistenceResult<Option<CampaignSettlement>> {
        let file = path.to_owned();
        let key = slot.clone();
        let loaded = std::thread::spawn(move || -> PersistenceResult<_> {
            let mut db = SqliteSaveRepository::open_read_only(&file)?;
            let Some(bytes) = db.settlement_bytes(&key)? else {
                return Ok(None);
            };
            Ok(Some((bytes, db.load_untrusted(&key)?)))
        })
        .join()
        .map_err(|_| PersistenceError::WorkerStopped)??;
        let Some((bytes, save)) = loaded else {
            return Ok(None);
        };
        identity.verify_origin(slot, fresh, &save)?;
        let mut input = bytes.as_slice();
        let record: Settlement =
            ciborium::from_reader(&mut input).map_err(|_| PersistenceError::InvalidFormat)?;
        if record.version != 1 {
            return Err(PersistenceError::UnsupportedVersion {
                kind: "campaign settlement",
                found: record.version,
                current: 1,
            });
        }
        let [player, opponent] = record.seats.map(FactionId);
        let winner = FactionId(record.winner);
        let m = save.manifest;
        if !input.is_empty()
            || record.slot != slot.as_str()
            || record.scenario != m.scenario_id
            || record.assets != m.scenario_digest
            || record.rules != m.ruleset_digest
            || record.head != m.head_digest
            || record.revision != m.head_revision
            || record.revision == 0
            || fresh.replay_origin()?.seats() != [player, opponent]
            || (winner != player && winner != opponent)
        {
            return Err(PersistenceError::IntegrityMismatch);
        }
        let mut forces = ReturningForces::default();
        for token in record.tokens {
            if !forces.tokens.insert(token) {
                return Err(PersistenceError::InvalidFormat);
            }
        }
        for unit in record.units {
            let id = UnitId(unit.id);
            if !eligible.contains(&id)
                || forces
                    .units
                    .insert(
                        id,
                        ReturningUnit {
                            model: unit.model,
                            steps: unit.steps,
                            experience: unit.experience,
                            specialists: unit.specialists,
                        },
                    )
                    .is_some()
            {
                return Err(PersistenceError::InvalidFormat);
            }
        }
        for hq in record.hqs {
            let mut levels = std::collections::BTreeMap::new();
            for (name, level, suppressed) in hq.branches {
                let &(branch, _) = BRANCHES
                    .iter()
                    .find(|(_, tag)| *tag == name)
                    .ok_or(PersistenceError::InvalidFormat)?;
                if levels.insert(branch, (level, suppressed)).is_some()
                    || u16::from(level) + u16::from(suppressed) > 3
                {
                    return Err(PersistenceError::InvalidFormat);
                }
            }
            if levels.len() != BRANCHES.len() || forces.hqs.insert(HqId(hq.id), levels).is_some() {
                return Err(PersistenceError::InvalidFormat);
            }
        }
        if winner != player && forces != ReturningForces::default() {
            return Err(PersistenceError::InvalidFormat);
        }
        Ok(Some(CampaignSettlement {
            result: uoc_campaign::BattleOutcome {
                scenario: identity.scenario,
                player,
                opponent,
                winner: Some(winner),
                objective_prestige: record.prestige,
            },
            forces,
            head: Digest(record.head),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uoc_domain::{ActionIntent, GameAction};

    #[test]
    fn settlement_requires_matching_completed_session_and_intact_slot() -> PersistenceResult<()> {
        let scenario = uoc_scenario::fixtures::synthetic_duel();
        let fresh = || SimulationSession::from_scenario(&scenario);
        let file = std::env::temp_dir().join(format!(
            "uoc-settlement-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let key = SaveId::parse("campaign-0000000000")?;
        let identity = ReplayIdentity {
            scenario: scenario.id,
            assets: hash_bytes(b"fixture"),
            rules: hash_bytes(b"rules"),
        };
        let ids = BTreeSet::new();
        let mut session = fresh()?;
        assert!(session.campaign_exit(&ids).is_err());
        let mut log = BattleJournal::create(&file, key.clone(), identity, &session)?;
        let surrender = |s: &mut SimulationSession| {
            s.player_seat(FactionId(1))
                .submit(ActionIntent::new(0, GameAction::Surrender))
        };
        let action = surrender(&mut session)?;
        let exit = session.campaign_exit(&ids)?;
        assert!(log.save_campaign_exit(&exit).is_err());
        log.append(&action)?;
        let mut other = fresh()?;
        surrender(&mut other)?;
        assert!(log.save_campaign_exit(&other.campaign_exit(&ids)?).is_err());
        let load = |identity| {
            BattleJournal::campaign_settlement(&file, &key, identity, &fresh().unwrap(), &ids)
        };
        assert!(load(identity)?.is_none());
        log.save_campaign_exit(&exit)?;
        assert!(log.save_campaign_exit(&exit).is_err());
        let restored = load(identity)?.unwrap();
        assert_eq!(restored.result.winner, Some(FactionId(2)));
        assert_eq!(restored.result.objective_prestige, exit.prestige());
        assert_eq!(restored.forces, *exit.forces());
        assert_eq!(restored.head, log.head_digest());
        assert!(matches!(
            load(ReplayIdentity {
                assets: Digest::ZERO,
                ..identity
            }),
            Err(PersistenceError::IncompatibleRuleset)
        ));
        log.close()?;
        let conn = rusqlite::Connection::open(&file)?;
        conn.execute(
            "CREATE TEMP TABLE original AS SELECT payload FROM action_journal",
            [],
        )?;
        conn.execute("UPDATE action_journal SET payload=zeroblob(1)", [])?;
        assert!(matches!(
            load(identity),
            Err(PersistenceError::IntegrityMismatch)
        ));
        conn.execute(
            "UPDATE action_journal SET payload=(SELECT payload FROM original)",
            [],
        )?;
        assert!(load(identity)?.is_some());
        conn.execute("UPDATE campaign_settlements SET payload=zeroblob(1)", [])?;
        assert!(matches!(
            load(identity),
            Err(PersistenceError::IntegrityMismatch)
        ));
        drop(conn);
        std::fs::remove_file(&file)
            .map_err(|source| PersistenceError::Io { path: file, source })?;
        Ok(())
    }
}
