use crate::{BattleOutcome, CampaignError, CampaignResult, CampaignState, commit_battle_outcome};
use uoc_scenario::{
    campaign_route::ReturningForces,
    scenario_rasters::battle::{BattleDocument, Specialist, Strength},
};

#[derive(Default, Debug, PartialEq, Eq)]
pub struct RosterReport {
    pub rebuilt: usize,
    pub pool_steps: u64,
    pub granted_steps: u64,
    pub returning: usize,
    pub returning_hqs: usize,
    pub scenario_defaults: usize,
}

impl CampaignState {
    /// Apply once when entering a segment. Preserve the original unit as in
    /// Campaign._upgrade_units_for_segment and UnitState.copy_entity.
    pub fn upgrade_segment_units(&mut self, changes: &uoc_scenario::campaign_route::SegmentUnits) {
        for (from, to, model) in changes.transfers() {
            if let Some(mut unit) = self.persistent_units.get(&from).cloned() {
                unit.model = model.to_owned();
                self.persistent_units.insert(to, unit);
            }
        }
    }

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
                || levels.values().any(|&(level, suppressed)| {
                    uoc_domain::full_branch_level(level, suppressed).is_none()
                })
        }) {
            return Err(CampaignError::InvalidOutcome);
        }
        let previous = self.phase;
        if roster.values().any(|u| {
            u.model.is_empty()
                || uoc_domain::UnitExperience::checked(u.experience).is_none()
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
            if row.campaign_identity && old.steps == 0 {
                if let Some(stock) = unit.hq.and_then(|hq| doc.pools.get_mut(&hq))
                    && let Some(terms) = doc.recovery_terms.get(&unit.legacy_id)
                    && let Some(taken) = rebuild(row, old, terms, stock)
                {
                    report.rebuilt += 1;
                    report.pool_steps += u64::from(taken);
                    report.granted_steps += u64::from(3 - taken);
                } else {
                    report.scenario_defaults += 1;
                }
            } else if row.campaign_identity && restore(row, old) {
                report.returning += 1;
            } else {
                report.scenario_defaults += 1;
            }
        }
        report
    }
}

// game_adjust_data.pyc _take_force_for_kia and take_steps_for_recovery.
// Cumulative deployment uses every delay. Infantry is national, additional
// equipment can also come from the parent (decompiled_force_pool.py:303-319,402-466).
fn rebuild(
    row: &mut Strength,
    old: &uoc_scenario::campaign_route::ReturningUnit,
    terms: &uoc_scenario::scenario_rasters::battle::RecoveryTerms,
    stock: &mut Vec<uoc_scenario::scenario_rasters::battle::PoolStock>,
) -> Option<u32> {
    if old.steps != 0 || row.max_steps? < 3 {
        return None;
    }
    let matches = |item: &uoc_scenario::scenario_rasters::battle::PoolStock, tag: &str| {
        item.equipment.as_deref() == Some(tag)
            && (item.nationality == terms.nationality
                || (tag != "infantry" && terms.parent.as_ref() == Some(&item.nationality)))
    };
    let count = |tag: &str| {
        stock
            .iter()
            .filter(|item| matches(item, tag))
            .fold(0u32, |n, item| n.saturating_add(item.quantity.get()))
    };
    let mut taken = count("infantry").min(3);
    if let Some((tag, q)) = &terms.equipment {
        taken = taken.min(count(tag) / u32::from(q.get()));
    }
    let mut remove = |tag: &str, mut needed: u32| {
        stock.retain_mut(|item| {
            if needed == 0 || !matches(item, tag) {
                return true;
            }
            let n = item.quantity.get();
            if let Some(left) = n.checked_sub(needed).and_then(std::num::NonZeroU32::new) {
                item.quantity = left;
                needed = 0;
                true
            } else {
                needed -= n;
                false
            }
        });
    };
    remove("infantry", taken);
    if let Some((tag, q)) = &terms.equipment {
        remove(tag, taken * u32::from(q.get()));
    }
    row.active = 3;
    row.suppressed = 0;
    row.supply = uoc_domain::SupplyLevel::Full.get();
    row.specialists.clear();
    row.experience = old.experience.min(100);
    Some(taken)
}

// UNVERIFIED for card replacements and over-capacity conversions. Leave the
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
    row.supply = uoc_domain::SupplyLevel::Full.get();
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
    fn rebuilding_spends_complete_steps_in_order_and_caps_experience() {
        use uoc_scenario::scenario_rasters::battle::{PoolStock, RecoveryTerms};
        let mut row = Strength {
            campaign_identity: true,
            max_steps: Some(7),
            active: 6,
            suppressed: 1,
            supply: 0,
            experience: 250,
            entrenchment: 2,
            movement: 5,
            max_specialists: 1,
            specialists: vec![Specialist {
                idx: None,
                tag: "gun".into(),
                active: true,
                captured: false,
            }],
        };
        let terms = RecoveryTerms {
            nationality: "child".into(),
            parent: Some("parent".into()),
            equipment: Some(("armor".into(), 2.try_into().unwrap())),
        };
        let stock = |nation: &str, tag: &str, delay, n: u32| PoolStock {
            delay,
            nationality: nation.into(),
            equipment: Some(tag.into()),
            spec: None,
            quantity: n.try_into().unwrap(),
        };
        let mut pool = vec![
            stock("child", "infantry", 2, 1),
            stock("child", "infantry", 3, 3),
            stock("parent", "infantry", 0, 5),
            stock("parent", "armor", 1, 3),
            stock("child", "armor", 0, 2),
            stock("other", "armor", 0, 6),
        ];
        let mut kia = ReturningUnit {
            steps: 0,
            ..veteran()
        };
        let original = pool.clone();
        row.max_steps = Some(2);
        assert_eq!(rebuild(&mut row, &kia, &terms, &mut pool), None);
        assert_eq!(pool, original);
        assert_eq!(row.active, 6);
        row.max_steps = Some(7);
        assert_eq!(rebuild(&mut row, &kia, &terms, &mut pool), Some(2));
        assert_eq!(
            (row.active, row.suppressed, row.supply, row.experience),
            (3, 0, 3, 100)
        );
        assert_eq!((row.movement, row.entrenchment), (5, 2));
        assert!(row.specialists.is_empty());
        assert_eq!(
            pool,
            vec![
                stock("child", "infantry", 3, 2),
                stock("parent", "infantry", 0, 5),
                stock("child", "armor", 0, 1),
                stock("other", "armor", 0, 6)
            ]
        );
        kia.experience = 45;
        let before = pool.clone();
        assert_eq!(rebuild(&mut row, &kia, &terms, &mut pool), Some(0));
        assert_eq!(row.experience, 45);
        assert_eq!(pool, before);
        let infantry = RecoveryTerms {
            equipment: None,
            ..terms
        };
        assert_eq!(rebuild(&mut row, &kia, &infantry, &mut pool), Some(2));
        assert_eq!(pool[0].nationality, "parent");
    }

    #[test]
    #[ignore = "requires installed Don, West and Zitadelle segment data"]
    fn installed_segment_models_and_unit_transfers() -> Result<(), Box<dyn std::error::Error>> {
        use uoc_scenario::campaign_route::SegmentUnits;
        let root = std::path::PathBuf::from(std::env::var_os("UOC_SOURCE_ROOT").unwrap());
        let load = |dir: &str, front: &str, segment: &str| {
            SegmentUnits::load(&root, std::path::Path::new(dir), front, segment)
        };
        let don = load(
            "_packages/dlc5/data/campaigns/don.usc",
            "south",
            "s_43_01_south",
        )?;
        let mut state = CampaignState::new(CampaignId(1), FactionId(1), vec![vec![ScenarioId(1)]])?;
        let original = ReturningUnit {
            model: "sov_winf_dlc5".into(),
            ..veteran()
        };
        state.persistent_units.insert(UnitId(228), original.clone());
        state.upgrade_segment_units(&don);
        assert_eq!(state.persistent_units[&UnitId(228)], original);
        assert_eq!(
            state.persistent_units[&UnitId(287)],
            ReturningUnit {
                model: "sov_gwinf_dlc5".into(),
                ..original
            }
        );
        assert_eq!(state.persistent_units.len(), 2);
        let west = load(
            "_packages/base/data/campaigns/west.usc",
            "italy",
            "s_44_05_italy",
        )?;
        assert_eq!(west.model(UnitId(98)), Some("nz_arm_43"));
        let north = load(
            "_packages/dlc8/data/campaigns/zitadelle.usc",
            "north",
            "s_03_north_A",
        )?;
        assert!(
            north
                .transfers()
                .any(|(a, b, _)| a == UnitId(171) && b == UnitId(636))
        );
        assert!((1..1000).any(|id| north.model(UnitId(id)) == Some("ger_winf_dlc8")));
        Ok(())
    }

    #[test]
    #[ignore = "requires installed Ardennes campaign and converted Parquet maps"]
    fn installed_rebuild_uses_incoming_battle_inputs() -> Result<(), Box<dyn std::error::Error>> {
        use std::{
            collections::BTreeMap,
            path::{Path, PathBuf},
        };
        use uoc_scenario::{scenario_rasters::ScenarioRasters, terrain_supply::TerrainSupplyTable};
        let source = PathBuf::from(std::env::var_os("UOC_SOURCE_ROOT").unwrap());
        let parquet = PathBuf::from(std::env::var_os("UOC_PARQUET_ROOT").unwrap());
        let player = FactionId(2);
        let layers = ScenarioRasters::load(
            &source,
            &parquet,
            Path::new("_packages/dlc10/data/campaigns/ardennes.usc/scenarios/unternnordwind"),
            &BTreeMap::from([("axis", player), ("allies", FactionId(1))]),
            1_000_000,
        )?;
        let table = TerrainSupplyTable::load(&source.join("_packages/base/config/terrain"))?;
        let mut doc = layers.load_battle(
            ScenarioId(2),
            &table,
            &source.join("_packages/base/data/entity_types"),
        )?;
        let unit = doc
            .scenario
            .initial_units
            .iter()
            .find(|u| {
                u.faction == player
                    && u.hq.is_some()
                    && doc.strengths[&u.legacy_id].campaign_identity
                    && doc.strengths[&u.legacy_id]
                        .max_steps
                        .is_some_and(|n| n >= 3)
            })
            .unwrap();
        let id = unit.legacy_id;
        let mut state = CampaignState::new(
            CampaignId(1),
            player,
            vec![vec![ScenarioId(1)], vec![ScenarioId(2)]],
        )?;
        state.start(ScenarioId(1))?;
        let mut forces = ReturningForces::default();
        forces.units.insert(
            id,
            ReturningUnit {
                model: unit.type_name.clone(),
                steps: 0,
                ..veteran()
            },
        );
        state.commit_with_roster(
            &BattleOutcome {
                scenario: ScenarioId(1),
                player,
                opponent: FactionId(1),
                winner: Some(player),
                objective_prestige: 30,
            },
            forces,
        )?;
        let report = state.prepare_roster(&mut doc);
        assert_eq!(report.rebuilt, 1);
        assert_eq!(report.pool_steps + report.granted_steps, 3);
        assert_eq!(state.balance(0)?, 30);
        let row = &doc.strengths[&id];
        assert_eq!(
            (row.active, row.suppressed, row.experience, row.supply),
            (3, 0, 100, 3)
        );
        assert!(row.specialists.is_empty());
        Ok(())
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
    fn invalid_experience_leaves_battle_open_for_a_corrected_roster() -> CampaignResult<()> {
        let player = FactionId(1);
        let scenario = ScenarioId(1);
        let id = UnitId(4);
        let mut state = CampaignState::new(CampaignId(1), player, vec![vec![scenario]])?;
        state.start(scenario)?;
        let outcome = BattleOutcome {
            scenario,
            player,
            opponent: FactionId(2),
            winner: Some(player),
            objective_prestige: 1,
        };
        let forces = |experience| ReturningForces {
            units: [(
                id,
                ReturningUnit {
                    experience,
                    ..veteran()
                },
            )]
            .into(),
            ..Default::default()
        };
        let before = state.clone();
        assert!(matches!(
            state.commit_with_roster(&outcome, forces(400)),
            Err(CampaignError::InvalidOutcome)
        ));
        assert_eq!(state, before);
        state.commit_with_roster(&outcome, forces(399))?;
        assert_eq!(state.persistent_units[&id].experience, 399);
        Ok(())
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
