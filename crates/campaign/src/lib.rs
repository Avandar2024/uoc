#![forbid(unsafe_code)]
//! Across-scenario strategic state. Separate from one battle's GameState.
mod conference;
pub mod error;
mod roster;
pub use conference::{ConferenceDifficulty, ConferenceInput, Plan};
pub use error::*;
pub use roster::RosterReport;
use std::collections::{BTreeMap, BTreeSet};
use uoc_domain::{CampaignId, FactionId, HqId, ScenarioId};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontPlan {
    pub front_tag: String,
    pub chosen_plan: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConferenceState {
    pub tag: String,
    pub selected_plans: Vec<FrontPlan>,
    pub approved: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CampaignState {
    player: FactionId,
    tokens: BTreeMap<ScenarioId, BTreeSet<String>>,
    spent: i64,
    pub id: CampaignId,
    situations: Vec<BTreeSet<ScenarioId>>,
    phase: CampaignPhase,
    history: Vec<BattleOutcome>,
    pub conferences: Vec<ConferenceState>,
    persistent_units: uoc_scenario::campaign_route::ReturningRoster,
    persistent_hqs: BTreeSet<HqId>,
    hq_levels: uoc_scenario::campaign_route::ReturningHqs,
    segment_starts: BTreeSet<usize>,
    pub prestige_by_faction: BTreeMap<FactionId, i64>,
    pub score_by_faction: BTreeMap<FactionId, i64>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleOutcome {
    pub scenario: ScenarioId,
    pub winner: Option<FactionId>,
    pub player: FactionId,
    pub opponent: FactionId,
    pub objective_prestige: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CampaignPhase {
    Ready(usize),
    Playing(usize, ScenarioId),
    Won,
    Lost(ScenarioId),
}

impl CampaignState {
    pub fn new(
        id: CampaignId,
        player: FactionId,
        groups: Vec<Vec<ScenarioId>>,
    ) -> CampaignResult<Self> {
        let mut seen = BTreeSet::new();
        if groups.is_empty()
            || groups
                .iter()
                .any(|g| g.is_empty() || g.iter().any(|&s| !seen.insert(s)))
        {
            return Err(CampaignError::InvalidProgression);
        }
        Ok(Self {
            id,
            situations: groups
                .into_iter()
                .map(|g| g.into_iter().collect())
                .collect(),
            phase: CampaignPhase::Ready(0),
            history: vec![],
            tokens: BTreeMap::new(),
            spent: 0,
            conferences: vec![],
            persistent_units: BTreeMap::new(),
            persistent_hqs: BTreeSet::new(),
            hq_levels: BTreeMap::new(),
            segment_starts: BTreeSet::new(),
            prestige_by_faction: BTreeMap::from([(player, 0)]),
            score_by_faction: BTreeMap::new(),
            player,
        })
    }
    pub fn phase(&self) -> CampaignPhase {
        self.phase
    }
    pub fn history(&self) -> &[BattleOutcome] {
        &self.history
    }
    pub fn available(&self) -> impl Iterator<Item = ScenarioId> + '_ {
        let group = match self.phase {
            CampaignPhase::Ready(i) => self.situations.get(i),
            _ => None,
        };
        group.into_iter().flatten().copied()
    }
    pub fn start(&mut self, scenario: ScenarioId) -> CampaignResult<()> {
        let CampaignPhase::Ready(i) = self.phase else {
            return Err(CampaignError::InvalidProgression);
        };
        if !self.situations[i].contains(&scenario) {
            return Err(CampaignError::UnknownScenario(scenario));
        }
        self.phase = CampaignPhase::Playing(i, scenario);
        Ok(())
    }
}

/// Only the trusted host supplies results from completed battles. The prestige
/// ledger counts objectives and conference rewards, separate from any conference spending.
pub fn commit_battle_outcome(
    campaign: &mut CampaignState,
    outcome: &BattleOutcome,
) -> CampaignResult<()> {
    let CampaignPhase::Playing(i, scenario) = campaign.phase else {
        return Err(CampaignError::InvalidProgression);
    };
    let winner = outcome.winner.ok_or(CampaignError::InvalidOutcome)?;
    if scenario != outcome.scenario
        || outcome.player != campaign.player
        || outcome.player == outcome.opponent
        || (winner != outcome.player && winner != outcome.opponent)
    {
        return Err(CampaignError::InvalidOutcome);
    }
    let total = campaign
        .prestige_by_faction
        .get(&campaign.player)
        .and_then(|p| p.checked_add(outcome.objective_prestige))
        .ok_or(CampaignError::InvariantViolation {
            reason: "invalid campaign objective prestige total",
        })?;
    campaign.prestige_by_faction.insert(campaign.player, total);
    campaign.history.push(outcome.clone());
    campaign.situations[i].remove(&scenario);
    campaign.phase = if winner != campaign.player {
        CampaignPhase::Lost(scenario)
    } else if !campaign.situations[i].is_empty() {
        CampaignPhase::Ready(i)
    } else if i + 1 < campaign.situations.len() {
        CampaignPhase::Ready(i + 1)
    } else {
        CampaignPhase::Won
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: ScenarioId = ScenarioId(1);
    const B: ScenarioId = ScenarioId(2);
    const C: ScenarioId = ScenarioId(3);
    const PLAYER: FactionId = FactionId(1);
    const OTHER: FactionId = FactionId(2);
    fn route() -> CampaignState {
        CampaignState::new(CampaignId(1), PLAYER, vec![vec![A, B], vec![C]]).expect("valid route")
    }
    fn result(scenario: ScenarioId) -> BattleOutcome {
        BattleOutcome {
            scenario,
            player: PLAYER,
            opponent: OTHER,
            winner: Some(PLAYER),
            objective_prestige: 5,
        }
    }
    #[test]
    fn choose_either_order_then_unlock_next_stage() -> CampaignResult<()> {
        for order in [[A, B], [B, A]] {
            let mut run = route();
            assert!(run.start(C).is_err());
            for s in order {
                run.start(s)?;
                assert!(run.available().next().is_none());
                commit_battle_outcome(&mut run, &result(s))?;
                assert!(run.start(s).is_err());
            }
            assert_eq!(run.available().collect::<Vec<_>>(), vec![C]);
            run.start(C)?;
            commit_battle_outcome(&mut run, &result(C))?;
            assert_eq!(run.phase(), CampaignPhase::Won);
            assert_eq!(run.history().len(), 3);
            assert_eq!(run.prestige_by_faction[&PLAYER], 15);
        }
        Ok(())
    }
    #[test]
    fn invalid_or_repeated_results_leave_state_intact() -> CampaignResult<()> {
        let mut run = route();
        run.start(A)?;
        for bad in [
            result(B),
            BattleOutcome {
                winner: None,
                ..result(A)
            },
            BattleOutcome {
                winner: Some(FactionId(7)),
                ..result(A)
            },
        ] {
            let before = run.clone();
            assert!(commit_battle_outcome(&mut run, &bad).is_err());
            assert_eq!(run, before);
        }
        let loss = BattleOutcome {
            winner: Some(OTHER),
            ..result(A)
        };
        commit_battle_outcome(&mut run, &loss)?;
        assert_eq!(run.phase(), CampaignPhase::Lost(A));
        let before = run.clone();
        assert!(commit_battle_outcome(&mut run, &loss).is_err());
        assert!(run.start(B).is_err());
        assert_eq!(run, before);
        Ok(())
    }
    #[test]
    fn rejects_duplicate_routes_and_overflow() -> CampaignResult<()> {
        for groups in [vec![], vec![vec![]], vec![vec![A], vec![A]]] {
            assert!(CampaignState::new(CampaignId(1), PLAYER, groups).is_err());
        }
        let mut run = route();
        run.start(A)?;
        run.prestige_by_faction.insert(PLAYER, i64::MAX);
        let before = run.clone();
        assert!(commit_battle_outcome(&mut run, &result(A)).is_err());
        assert_eq!(run, before);
        Ok(())
    }
}
