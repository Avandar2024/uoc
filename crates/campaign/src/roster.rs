use crate::{BattleOutcome, CampaignError, CampaignResult, CampaignState, commit_battle_outcome};
use uoc_scenario::{
    campaign_route::ReturningForces,
    scenario_rasters::battle::{BattleDocument, Specialist, Strength},
};

#[derive(Default, Debug, PartialEq, Eq)]
pub struct RosterReport {
    pub returning: usize,
    pub returning_hqs: usize,
    pub scenario_defaults: usize,
}

impl CampaignState {
    pub fn with_route_hqs(
        mut self,
        ids: std::collections::BTreeSet<uoc_domain::HqId>,
        starts: std::collections::BTreeSet<usize>,
    ) -> CampaignResult<Self> {
        if !self.history.is_empty()
            || self.phase != crate::CampaignPhase::Ready(0)
            || starts.iter().any(|&i| i == 0 || i >= self.situations.len())
        {
            return Err(CampaignError::InvalidProgression);
        }
        self.persistent_hqs = ids;
        self.segment_starts = starts;
        Ok(self)
    }

    pub fn commit_with_roster(
        &mut self,
        outcome: &BattleOutcome,
        forces: ReturningForces,
    ) -> CampaignResult<()> {
        let ReturningForces {
            tokens,
            units: roster,
            mut hqs,
        } = forces;
        hqs.retain(|id, _| self.persistent_hqs.contains(id));
        if hqs.values().any(|levels| {
            levels.len() != 5
                || levels
                    .values()
                    .any(|&(level, suppressed)| u16::from(level) + u16::from(suppressed) > 3)
        }) {
            return Err(CampaignError::InvalidOutcome);
        }
        let previous = self.phase;
        if roster.values().any(|u| {
            u.model.is_empty()
                || u.experience > 399
                || u.specialists.iter().any(|(tag, _)| tag.is_empty())
        }) {
            return Err(CampaignError::InvalidOutcome);
        }
        commit_battle_outcome(self, outcome)?;
        if outcome.winner == Some(self.player) {
            self.tokens.insert(outcome.scenario, tokens);
            self.persistent_units.extend(roster);
            self.hq_levels.extend(hqs);
            if let (crate::CampaignPhase::Playing(old, _), crate::CampaignPhase::Ready(next)) =
                (previous, self.phase)
                && old != next
                && self.segment_starts.contains(&next)
            {
                self.recover_hqs();
            }
        }
        Ok(())
    }

    /// Apply to a fresh document before Simulation builds recovery queues.
    /// Absent units remain in the campaign for later appearances.
    pub fn prepare_roster(&self, doc: &mut BattleDocument) -> RosterReport {
        let mut report = RosterReport::default();
        for hq in &doc.scenario.initial_hqs {
            if hq.faction != self.player {
                continue;
            }
            let Some(levels) = self.hq_levels.get(&hq.id) else {
                continue;
            };
            doc.branch_levels.insert(hq.id, levels.clone());
            for term in doc.terms.iter_mut().filter(|t| t.hq == hq.id) {
                if let Some(&(level, suppressed)) = levels.get(&term.branch) {
                    term.level = level;
                    term.suppressed = suppressed;
                }
            }
            report.returning_hqs += 1;
        }
        for unit in &doc.scenario.initial_units {
            if unit.faction != self.player {
                continue;
            }
            let Some(old) = self.persistent_units.get(&unit.legacy_id) else {
                continue;
            };
            let Some(row) = doc.strengths.get_mut(&unit.legacy_id) else {
                continue;
            };
            if row.campaign_identity && old.model == unit.type_name && restore(row, old) {
                report.returning += 1;
            } else {
                report.scenario_defaults += 1;
            }
        }
        report
    }
}

// UNVERIFIED for replacements, KIA recovery and model changes. Leave the
// entire new placement intact when a compatible survivor cannot be established.
fn restore(row: &mut Strength, old: &uoc_scenario::campaign_route::ReturningUnit) -> bool {
    if old.steps == 0
        || !row.max_steps.is_some_and(|max| old.steps <= max)
        || old.specialists.len() > usize::from(row.max_specialists)
    {
        return false;
    }
    row.active = old.steps;
    row.suppressed = 0;
    row.experience = old.experience;
    row.supply = 3;
    row.specialists = old
        .specialists
        .iter()
        .map(|(tag, captured)| Specialist {
            idx: None,
            tag: tag.clone(),
            active: true,
            captured: *captured,
        })
        .collect();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use uoc_domain::{CampaignId, FactionId, ScenarioId, UnitId};
    use uoc_scenario::campaign_route::ReturningUnit;
    fn veteran() -> ReturningUnit {
        ReturningUnit {
            model: "infantry".into(),
            steps: 5,
            experience: 245,
            specialists: vec![("engineer".into(), true)],
        }
    }
    #[test]
    fn recovery_keeps_placement_terms_and_rejects_incompatible_strength() {
        let mut row = Strength {
            campaign_identity: true,
            max_steps: Some(6),
            active: 2,
            suppressed: 1,
            supply: 1,
            experience: 0,
            entrenchment: 2,
            movement: 4,
            max_specialists: 1,
            specialists: vec![],
        };
        for steps in [0, 7] {
            assert!(!restore(&mut row, &ReturningUnit { steps, ..veteran() }));
            assert_eq!((row.active, row.suppressed, row.supply), (2, 1, 1));
            assert!(row.specialists.is_empty());
        }
        assert!(restore(&mut row, &veteran()));
        assert_eq!(
            (row.active, row.suppressed, row.experience, row.supply),
            (5, 0, 245, 3)
        );
        assert_eq!((row.entrenchment, row.movement), (2, 4));
        assert!(row.specialists[0].active && row.specialists[0].captured);
    }
    #[test]
    fn absence_preserves_veterans_and_zero_strength_supersedes_them() -> CampaignResult<()> {
        let player = FactionId(1);
        let id = UnitId(4);
        let mut state = CampaignState::new(
            CampaignId(1),
            player,
            vec![vec![ScenarioId(1), ScenarioId(2), ScenarioId(3)]],
        )?;
        for n in 1..=3 {
            let scenario = ScenarioId(n);
            state.start(scenario)?;
            let outcome = BattleOutcome {
                scenario,
                player,
                opponent: FactionId(2),
                winner: Some(player),
                objective_prestige: 1,
            };
            let mut roster = ReturningForces::default();
            if n != 2 {
                roster.units.insert(
                    id,
                    ReturningUnit {
                        steps: if n == 3 { 0 } else { 5 },
                        ..veteran()
                    },
                );
            }
            state.commit_with_roster(&outcome, roster)?;
            let before = state.clone();
            assert!(
                state
                    .commit_with_roster(
                        &outcome,
                        ReturningForces {
                            units: [(id, veteran())].into(),
                            ..Default::default()
                        }
                    )
                    .is_err()
            );
            assert_eq!(state, before);
            assert_eq!(
                state.persistent_units[&id].steps,
                if n == 3 { 0 } else { 5 }
            );
        }
        Ok(())
    }

    #[test]
    fn only_selected_hqs_recover_at_segment_boundaries() -> CampaignResult<()> {
        use uoc_domain::HqId;
        use uoc_scenario::scenario_rasters::battle::HqBranch::*;
        let player = FactionId(1);
        let id = HqId(2);
        let mut state = CampaignState::new(
            CampaignId(1),
            player,
            vec![
                vec![ScenarioId(1)],
                vec![ScenarioId(2)],
                vec![ScenarioId(3), ScenarioId(4)],
            ],
        )?
        .with_route_hqs([id].into(), [2].into())?;
        for n in 1..=4 {
            let scenario = ScenarioId(n);
            state.start(scenario)?;
            let result = BattleOutcome {
                scenario,
                player,
                opponent: FactionId(2),
                winner: Some(player),
                objective_prestige: 1,
            };
            let mut forces = ReturningForces::default();
            if n == 1 || n == 3 {
                let levels = uoc_scenario::campaign_route::BranchLevels::from([
                    (ForcePool, (1, 0)),
                    (Intel, (1, 0)),
                    (Operations, (1, 2)),
                    (Logistics, (2, 0)),
                    (Engineering, (1, 0)),
                ]);
                forces.hqs.insert(id, levels.clone());
                forces.hqs.insert(HqId(5), levels);
                let mut invalid = forces.clone();
                invalid
                    .hqs
                    .get_mut(&id)
                    .expect("fixture")
                    .insert(Operations, (2, 2));
                let before = state.clone();
                assert!(state.commit_with_roster(&result, invalid).is_err());
                assert_eq!(state, before);
            }
            state.commit_with_roster(&result, forces)?;
            assert_eq!(state.hq_levels.len(), 1);
            assert_eq!(
                state.hq_levels[&id][&Operations],
                if n == 2 { (3, 0) } else { (1, 2) }
            );
        }
        Ok(())
    }
}
