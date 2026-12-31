//! Trusted boundary from decoded scenario rows to the opt-in original model.
use super::SimulationSession;
use crate::{
    HqActionTerms, ObjectiveState, OrderInputs, RecoveryLoss, RecoveryQueue, SimulationError,
    SpecialistState, StragglersState, TheaterAssetState, WeatherKind, WeatherState,
};
use std::collections::{BTreeMap, BTreeSet};
use uoc_domain::ActionKind;
use uoc_scenario::{
    scenario_rasters::{ScenarioRasters, battle::BattleDocument},
    supply_config::SupplyConfig,
    terrain_supply::TerrainSupplyTable,
};

impl SimulationSession {
    /// No command may supply catalog values. The host explicitly chooses the
    /// weather and range policy for HQ templates with no fixed_range.
    #[expect(
        clippy::too_many_arguments,
        reason = "Preserve the public battle bootstrap signature used by existing hosts."
    )]
    pub fn from_battle_document(
        doc: BattleDocument,
        layers: &ScenarioRasters,
        terrain: &TerrainSupplyTable,
        config: &SupplyConfig,
        seed: u64,
        weather: WeatherKind,
        default_hq_range: u32,
        stragglers: impl IntoIterator<Item = StragglersState>,
    ) -> Result<Self, SimulationError> {
        let invalid = || SimulationError::UnsupportedAction("inconsistent battle roster".into());
        let mut orders = OrderInputs::default();
        let mut branches = BTreeMap::new();
        if !doc.branch_levels.keys().eq(doc.ranges.keys()) {
            return Err(invalid());
        }
        for (hq, rows) in doc.pools {
            if !doc.ranges.contains_key(&hq) {
                return Err(invalid());
            }
            let stock = orders.pools.entry(hq).or_default();
            for row in rows {
                let item = match (row.equipment, row.spec) {
                    (Some(tag), None) if tag == "infantry" => crate::StoreItem::Step,
                    (Some(tag), None) => crate::StoreItem::Equipment(tag),
                    (None, Some(tag)) => crate::StoreItem::Specialist(tag),
                    _ => return Err(invalid()),
                };
                stock.entry(row.delay).or_default().push(crate::StoreOffer {
                    item,
                    nationality: uoc_domain::NationalityCode(row.nationality),
                    quantity: row.quantity,
                    price: 0,
                });
            }
        }
        for (id, levels) in doc.branch_levels {
            if levels.len() != 5 {
                return Err(invalid());
            }
            let mut roster = BTreeMap::new();
            for (branch, (level, suppressed)) in levels {
                let full = uoc_domain::full_branch_level(level, suppressed).ok_or_else(invalid)?;
                roster.insert(
                    branch,
                    crate::state::HqBranchState {
                        level,
                        full,
                        actions: BTreeSet::new(),
                    },
                );
            }
            branches.insert(id, roster);
        }
        for t in doc.terms {
            let Some(kind) = ActionKind::ALL.into_iter().find(|kind| {
                kind.spec().source_method.strip_prefix("action_") == Some(t.action.as_str())
            }) else {
                // The source catalog can include abilities outside the action inventory.
                continue;
            };
            let full = uoc_domain::full_branch_level(t.level, t.suppressed).ok_or_else(invalid)?;
            match branches.get_mut(&t.hq).and_then(|b| b.get_mut(&t.branch)) {
                Some(b) if b.level == t.level && b.full == full => {
                    b.actions.insert(kind);
                }
                _ => return Err(invalid()),
            }
            let terms = HqActionTerms {
                level: t.level,
                required_level: t.required,
                cost: t.cost,
            };
            if orders.terms.insert((t.hq, kind), terms).is_some() {
                return Err(invalid());
            }
        }
        let ranges = doc
            .ranges
            .into_iter()
            .map(|(id, range)| {
                let emergency = orders
                    .terms
                    .get(&(id, ActionKind::EmergencySupply))
                    .cloned();
                (id, (range.unwrap_or(default_hq_range), emergency))
            })
            .collect();
        let mut session =
            Self::from_scenario_with_routed_hqs(&doc.scenario, layers, terrain, config, ranges)?
                .with_initial_stragglers(stragglers)?;
        if session.state.units.len() != doc.strengths.len() {
            return Err(invalid());
        }
        session.state.weather = WeatherState {
            per_hex: session
                .state
                .playable_hexes
                .iter()
                .map(|&h| (h, weather))
                .collect(),
        };
        let deploying = session.state.turn().phase_kind == uoc_domain::PhaseKind::Deployment;
        for (id, row) in doc.strengths {
            let unit = session.state.units.get_mut(&id).ok_or_else(invalid)?;
            if uoc_domain::UnitExperience::checked(row.experience).is_none()
                || uoc_domain::SupplyLevel::checked(row.supply).is_none()
                || row.entrenchment > uoc_domain::MAX_ENTRENCHMENT
                || (row.active == 0 && row.suppressed == 0)
            {
                return Err(invalid());
            }
            unit.experience = i32::from(row.experience);
            unit.supply_level = i32::from(row.supply);
            unit.entrenchment = i32::from(row.entrenchment);
            unit.action_points = if row.active == 0 { 0 } else { 3 };
            unit.ap_start_turn = row.active != 0;
            unit.move_points = match (row.active, row.supply) {
                (0, _) => 0,
                (_, 0) => i32::from(row.movement / 2),
                _ => i32::from(row.movement),
            };
            if deploying {
                unit.enter_deployment();
            }
            orders.movement.insert(id, row.movement);
            orders.specialist_limits.insert(id, row.max_specialists);
            // Keep explicitly indexed rows in declaration order, followed by
            // unindexed rows. This fresh scenario has no saved towing exclusions.
            let mut roster = row.specialists;
            roster.sort_by_key(|spec| spec.idx.is_none());
            let specialists: Vec<_> = roster
                .into_iter()
                .map(|sp| SpecialistState {
                    type_tag: sp.tag,
                    active: sp.active,
                    captured: sp.captured,
                })
                .collect();
            let mut inactive = vec![RecoveryLoss::Step; usize::from(row.suppressed)];
            inactive.extend(
                specialists
                    .iter()
                    .enumerate()
                    .filter(|(_, sp)| !sp.active)
                    .map(|(slot, _)| RecoveryLoss::Specialist(slot)),
            );
            session = session.with_unit_losses(
                id,
                i32::from(row.active),
                specialists,
                RecoveryQueue {
                    inactive,
                    tow_blocked: BTreeSet::new(),
                },
            )?;
        }
        if doc
            .defenses
            .keys()
            .chain(&doc.dumps)
            .any(|id| !session.state.units.contains_key(id))
        {
            return Err(invalid());
        }
        session.state.battle_resources.orders.defenses = doc.defenses;
        session.state.battle_resources.orders.dumps = doc.dumps;
        let mut stocks = BTreeMap::new();
        for (side, rows) in doc.assets {
            let assets = rows
                .into_iter()
                .map(|row| TheaterAssetState {
                    type_tag: row.asset,
                    uses_turn: row.uses_turn,
                    uses_total: row.uses_total,
                    to_use: row
                        .uses_total
                        .map_or(row.uses_turn, |n| n.min(row.uses_turn)),
                    to_use_not_used: None,
                })
                .collect();
            stocks.insert(side, assets);
        }
        if !doc.objectives.keys().eq(doc.objective_rules.keys()) {
            return Err(invalid());
        }
        use uoc_scenario::scenario_rasters::battle::{GoalCondition, ObjectiveTarget};
        // The first seat's theater inventory has a single owner. Move it into
        // the deck budget only for battles that can award playable cards.
        if doc.objective_rules.values().any(|rule| {
            matches!(
                &rule.reward,
                Some(uoc_scenario::scenario_rasters::battle::Reward::DeckCard(_))
            )
        }) {
            let first = layers.turn_sequence[0];
            session = session.with_card_budget(crate::BattleCardBudget {
                deck: BTreeMap::new(),
                prestige: 0,
                player_assets: stocks.remove(&first).ok_or_else(invalid)?,
                pending_rewards: None,
                conference_stores: None,
            })?;
        }
        let mut objectives = Vec::new();
        for (id, rule) in doc.objective_rules {
            let &(target, player, primary) = doc.objectives.get(&id).ok_or_else(invalid)?;
            let at = match (target, rule.condition) {
                (ObjectiveTarget::Unit(unit), GoalCondition::UnitKill) => {
                    let target = session.state.units.get(&unit).ok_or_else(invalid)?;
                    if target.faction == player || target.at.is_none() {
                        return Err(invalid());
                    }
                    session.state.battle_resources.kill_targets.insert(id, unit);
                    None
                }
                (ObjectiveTarget::Location(hex), condition)
                    if condition != GoalCondition::UnitKill =>
                {
                    Some(hex)
                }
                _ => return Err(invalid()),
            };
            session.state.battle_resources.goals.insert(
                id,
                crate::BattleGoal {
                    primary,
                    rule,
                    status: crate::GoalStatus::Pending,
                },
            );
            objectives.push(ObjectiveState {
                id,
                at,
                player_faction: Some(player),
                primary,
                controlling_faction: at
                    .and_then(|h| doc.scenario.initial_ownership.get(&h).copied().flatten()),
            });
        }
        session = session
            .with_recon_inputs(layers.terrain.grid(), stocks)?
            .with_routed_combat(orders, seed, objectives)?;
        // Only the original scenario entry point creates initial sight. Ordinary
        // sessions with no fog input still see no enemy contacts.
        let state = &mut session.state;
        state.battle_resources.orders.branches = branches;
        crate::rules::action_rules::deployment::hq::initialize(state)?;
        let map = state
            .battle_resources
            .orders
            .inputs
            .as_deref()
            .and_then(|data| data.combat.as_ref())
            .ok_or_else(invalid)?;
        for &faction in &state.turn_sequence {
            if state.visibility.hidden_hexes.contains_key(&faction) {
                continue;
            }
            let seen = crate::rules::action_rules::combat::refresh::sight(state, map, faction)?;
            let hidden = state
                .map()
                .cells()
                .keys()
                .copied()
                .filter(|h| !seen.contains(h))
                .collect();
            state.visibility.hidden_hexes.insert(faction, hidden);
        }
        Ok(session)
    }
}

impl SimulationSession {
    /// Only expose goals belonging to the current seat until play is over.
    pub fn battle_goals(
        &self,
        viewer: uoc_domain::FactionId,
    ) -> impl Iterator<Item = (uoc_domain::ObjectiveId, &crate::BattleGoal)> + '_ {
        self.state
            .battle_resources
            .goals
            .iter()
            .filter_map(move |(&id, goal)| {
                let obj = self.state.objectives.get(&id)?;
                (obj.player_faction == Some(viewer)
                    && (viewer == self.state.turn.active_faction
                        || self.state.turn.phase_kind == uoc_domain::PhaseKind::Completed))
                    .then_some((id, goal))
            })
    }

    /// Earned in this battle only. Use the same seat policy as battle_goals.
    pub fn objective_prestige(&self, viewer: uoc_domain::FactionId) -> Option<i64> {
        (self.state.factions.contains_key(&viewer)
            && (viewer == self.state.turn.active_faction
                || self.state.turn.phase_kind == uoc_domain::PhaseKind::Completed))
            .then(|| {
                self.state
                    .battle_resources
                    .objective_prestige
                    .get(&viewer)
                    .copied()
                    .unwrap_or(0)
            })
    }

    /// Outcome is relative to the first faction. Surrender identifies the conceding seat.
    pub fn battle_result(&self) -> Option<(crate::BattleOutcome, Option<uoc_domain::FactionId>)> {
        let resources = &self.state.battle_resources;
        Some((resources.outcome?, resources.surrendered_by))
    }
}

impl SimulationSession {
    /// Same filtered choices for both human and AI seats. The host must request
    /// a new projection after each commit.
    pub fn tactical_observation(
        &self,
        side: uoc_domain::FactionId,
    ) -> Result<uoc_observation::PlayerObservation, SimulationError> {
        if side != self.state.turn.active_faction {
            return Err(SimulationError::PermissionDenied);
        }
        if self.state.turn.phase_kind != uoc_domain::PhaseKind::Playing
            || self.state.rng.algorithm_tag != crate::state::COMBAT_STREAM
        {
            return Err(SimulationError::InvalidPhase);
        }
        let view = self
            .observe(side)
            .map_err(|_| SimulationError::InvalidPatch("tactical view"))?;
        let options = crate::rules::action_rules::combat::tactical_options(&self.state, &view)?;
        Ok(view.with_tactics(options))
    }
}

impl SimulationSession {
    /// Export only the campaign seat's final roster. A zero-step entry
    /// supersedes any earlier survivor record for the same identity.
    pub fn campaign_forces(
        &self,
        player: uoc_domain::FactionId,
    ) -> Result<uoc_scenario::campaign_route::ReturningForces, SimulationError> {
        use uoc_scenario::campaign_route::ReturningUnit;
        if self.state.turn().phase_kind != uoc_domain::PhaseKind::Completed
            || self.state.turn_sequence().first() != Some(&player)
        {
            return Err(SimulationError::PermissionDenied);
        }
        let invalid = || SimulationError::UnsupportedAction("invalid final unit counters".into());
        let mut roster = BTreeMap::new();
        for (&id, unit) in &self.state.units {
            if unit.faction != player {
                continue;
            }
            let active = u16::try_from(unit.active_steps).map_err(|_| invalid())?;
            let suppressed = u16::try_from(unit.suppressed_steps).map_err(|_| invalid())?;
            let steps = active.checked_add(suppressed).ok_or_else(invalid)?;
            let experience = uoc_domain::UnitExperience::checked(unit.experience)
                .ok_or_else(invalid)?
                .get();
            roster.insert(
                id,
                ReturningUnit {
                    model: unit.type_tag.clone(),
                    steps,
                    experience,
                    specialists: unit
                        .specialists
                        .iter()
                        .map(|s| (s.type_tag.clone(), s.captured))
                        .collect(),
                },
            );
        }
        let mut hqs = BTreeMap::new();
        for (&id, hq) in &self.state.hqs {
            if hq.faction != player {
                continue;
            }
            let Some(branches) = self.state.battle_resources.orders.branches.get(&id) else {
                return Err(SimulationError::UnsupportedAction(
                    "missing final HQ branches".into(),
                ));
            };
            let mut levels = BTreeMap::new();
            for (&branch, row) in branches {
                let suppressed = row.full.checked_sub(row.level).ok_or_else(|| {
                    SimulationError::UnsupportedAction("inconsistent final HQ branches".into())
                })?;
                levels.insert(branch, (row.level, suppressed));
            }
            hqs.insert(id, levels);
        }
        let tokens = self
            .battle_goals(player)
            .filter_map(|(_, goal)| match (&goal.rule.reward, goal.status) {
                (
                    Some(uoc_scenario::scenario_rasters::battle::Reward::Token { token }),
                    crate::GoalStatus::Achieved,
                ) => Some(token.clone()),
                _ => None,
            })
            .collect();
        Ok(uoc_scenario::campaign_route::ReturningForces {
            tokens,
            units: roster,
            hqs,
        })
    }
}
