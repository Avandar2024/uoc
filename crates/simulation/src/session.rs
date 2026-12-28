//! Session owns the sole authoritative state. No `read(&GameState)` public escape hatch.
mod battle;
mod campaign_exit;
mod legacy_losses;
use crate::observation::observe;
use crate::rules::{LegacyRulesUnderReconstruction, execute_with};
use crate::{GameState, ObservationError, SimulationError, Transition};
pub use campaign_exit::{CampaignExit, CampaignSource};
pub use legacy_losses::SpecialistIndex;
use uoc_domain::{ActionActor, ActionIntent, FactionId, GameAction};
use uoc_observation::PlayerObservation;

/// A COMMITTED command. Its actor and action are minted within the trusted session.
/// External callers cannot construct or edit one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssuedCommand {
    expected_revision: u64,
    actor: ActionActor,
    action: GameAction,
}
impl IssuedCommand {
    #[cfg(test)]
    pub(crate) fn for_tests(
        expected_revision: u64,
        actor: ActionActor,
        action: GameAction,
    ) -> Self {
        Self {
            expected_revision,
            actor,
            action,
        }
    }
    pub fn expected_revision(&self) -> u64 {
        self.expected_revision
    }
    pub fn actor(&self) -> &ActionActor {
        &self.actor
    }
    pub fn action(&self) -> &GameAction {
        &self.action
    }
    pub(crate) fn faction(&self) -> FactionId {
        match &self.actor {
            ActionActor::Human(f) | ActionActor::Ai(f) => *f,
            ActionActor::System => unreachable!("system actions have distinct internal dispatch"),
        }
    }
}

pub struct SimulationSession {
    state: GameState,
    source: CampaignSource,
}

/// A borrowed, scoped authority capability. It cannot outlive the mutable session loan.
/// Cannot be created by user-facing crates because its fields are private.
pub struct PlayerSeat<'a> {
    session: &'a mut SimulationSession,
    actor: ActionActor,
}
impl PlayerSeat<'_> {
    pub fn submit(&mut self, intent: ActionIntent) -> Result<Transition, SimulationError> {
        let command = IssuedCommand {
            expected_revision: intent.expected_revision(),
            actor: self.actor.clone(),
            action: intent.into_action(),
        };
        execute_with(
            &mut self.session.state,
            command,
            &LegacyRulesUnderReconstruction,
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InitialSupplyCondition {
    pub level: u8,
    pub xp: u16,
    pub ap: i32,
    pub mp: i32,
}
impl SimulationSession {
    /// Bootstrap authoritative state from a validated scenario document.
    /// Validation is re-run here because scenario data is untrusted input; a rejected
    /// scenario never yields a session. Gameplay rules, weather and RNG remain unported.
    pub fn from_scenario(
        scenario: &uoc_scenario::ScenarioDefinition,
    ) -> Result<Self, SimulationError> {
        Ok(Self::from_state(crate::bootstrap::state_from_scenario(
            scenario,
        )?))
    }

    fn from_state(state: GameState) -> Self {
        Self {
            state,
            source: CampaignSource::new(),
        }
    }
    /// Initialize a fresh battle with a caller-resolved campaign deck and prestige.
    /// No mutable handle to that deck is retained outside the session.
    pub fn from_scenario_with_cards(
        scenario: &uoc_scenario::ScenarioDefinition,
        cards: crate::BattleCardBudget,
    ) -> Result<Self, SimulationError> {
        Self::from_scenario(scenario)?.with_card_budget(cards)
    }

    /// Attach a conference budget to a fresh battle, including routed sessions.
    pub fn with_card_budget(
        mut self,
        cards: crate::BattleCardBudget,
    ) -> Result<Self, SimulationError> {
        if self.revision() != 0
            || self.state.battle_resources.cards.is_some()
            || self
                .state
                .turn_sequence
                .first()
                .is_some_and(|f| self.state.battle_resources.theater_assets.contains_key(f))
        {
            return Err(SimulationError::UnsupportedAction(
                "conflicting battle budget".into(),
            ));
        }
        self.state.battle_resources.cards = Some(cards);
        Ok(self)
    }
    /// Bind the active conference and decoded catalog once, before play.
    pub fn with_store_catalog(
        mut self,
        catalog: crate::StoreCatalog,
    ) -> Result<Self, SimulationError> {
        if self.revision() != 0
            || self.state.store_catalog.is_some()
            || catalog.front.is_empty()
            || catalog.units.iter().any(|(id, terms)| {
                self.state
                    .units
                    .get(id)
                    .is_none_or(|u| u.has_equipment != terms.equipment.is_some())
                    || terms.nationality.0.is_empty()
                    || terms
                        .equipment
                        .as_ref()
                        .is_some_and(|(name, _)| name.is_empty() || name == "infantry")
            })
        {
            return Err(SimulationError::UnsupportedAction(
                "invalid store catalog".into(),
            ));
        }
        self.state.store_catalog = Some(std::sync::Arc::new(catalog));
        Ok(self)
    }

    /// Complete prepositioned asset inventory for new supply hub placement.
    pub fn with_initial_prepositioned_assets(
        mut self,
        entries: impl IntoIterator<Item = crate::PrepositionedAssetState>,
    ) -> Result<Self, SimulationError> {
        if self.revision() != 0 || self.state.assets_complete {
            return Err(SimulationError::UnsupportedAction(
                "asset inventory already sealed".into(),
            ));
        }
        let mut occupied = std::collections::BTreeSet::new();
        for entry in entries {
            if entry
                .at
                .is_some_and(|at| !self.state.map().has_hex(at) || !occupied.insert(at))
                || self
                    .state
                    .prepositioned_assets
                    .insert(entry.id, entry)
                    .is_some()
            {
                return Err(SimulationError::UnsupportedAction(
                    "invalid prepositioned asset".into(),
                ));
            }
        }
        self.state.assets_complete = true;
        Ok(self)
    }

    /// Attach a verified initial HQ router area and template lookup. Never reuse
    /// the area across commits: live HQ routing is not yet ported.
    pub fn with_emergency_hq_inputs(
        mut self,
        id: uoc_domain::HqId,
        inputs: crate::EmergencyHqInputs,
    ) -> Result<Self, SimulationError> {
        if self.revision() != 0
            || !self.state.hqs.contains_key(&id)
            || !inputs
                .area
                .iter()
                .all(|h| self.state.map().cells().contains_key(h))
        {
            return Err(SimulationError::UnsupportedAction(
                "invalid initial HQ supply inputs".into(),
            ));
        }
        self.state.emergency_hqs.insert(id, inputs);
        Ok(self)
    }
    /// Attach one complete initial aggregate per occupied hex. An explicitly
    /// empty inventory proves absence. Omission leaves truck sites unknown.
    pub fn with_initial_stragglers(
        mut self,
        entries: impl IntoIterator<Item = crate::StragglersState>,
    ) -> Result<Self, SimulationError> {
        if self.revision() != 0 || self.state.stragglers_complete {
            return Err(SimulationError::UnsupportedAction(
                "initial stragglers already sealed".into(),
            ));
        }
        let mut inventory = std::collections::BTreeMap::new();
        for entry in entries {
            if !self.state.map().has_hex(entry.at)
                || !self.state.factions.contains_key(&entry.faction)
                || !(1..=3).contains(&entry.steps)
                || inventory.insert(entry.at, entry).is_some()
            {
                return Err(SimulationError::UnsupportedAction(
                    "invalid initial straggler aggregate".into(),
                ));
            }
        }
        self.state.stragglers = inventory;
        self.state.stragglers_complete = true;
        Ok(self)
    }

    /// Install decoded battle-start weather and unit supply counters. Omitted
    /// weather stays unknown; omitted units retain their scenario defaults.
    /// Initial deployment keeps AP and MP at zero for both factions.
    pub fn with_supply_conditions(
        mut self,
        weather: crate::WeatherState,
        units: std::collections::BTreeMap<uoc_domain::UnitId, InitialSupplyCondition>,
    ) -> Result<Self, SimulationError> {
        if self.revision() != 0
            || !weather
                .per_hex
                .keys()
                .all(|id| self.state.map().has_hex(*id))
        {
            return Err(SimulationError::UnsupportedAction(
                "invalid initial weather".into(),
            ));
        }
        let deploying = self.state.turn().phase_kind == uoc_domain::PhaseKind::Deployment;
        for (id, row) in units {
            let u = self
                .state
                .units
                .get_mut(&id)
                .ok_or(crate::RuleRejection::UnknownUnit(id))?;
            if uoc_domain::SupplyLevel::checked(row.level).is_none()
                || uoc_domain::UnitExperience::checked(row.xp).is_none()
            {
                return Err(SimulationError::UnsupportedAction(
                    "invalid initial unit supply condition".into(),
                ));
            }
            u.supply_level = i32::from(row.level);
            // A late supply attachment must respect the initial deployment reset.
            if deploying {
                u.enter_deployment();
            } else {
                u.action_points = row.ap;
                u.move_points = row.mp;
            }
            u.experience = i32::from(row.xp);
        }
        self.state.weather = weather;
        Ok(self)
    }
    /// Attach resolved losses at bootstrap. Indices refer to `specialists` in
    /// legacy roster order; callers must translate sparse source keys first.
    pub fn with_unit_losses(
        mut self,
        id: uoc_domain::UnitId,
        active_steps: i32,
        specialists: Vec<crate::SpecialistState>,
        queue: crate::RecoveryQueue,
    ) -> Result<Self, SimulationError> {
        let steps = queue
            .inactive
            .iter()
            .filter(|l| matches!(l, crate::RecoveryLoss::Step))
            .count();
        if self.revision() != 0 || active_steps < 0 || !queue.matches(steps, &specialists) {
            return Err(SimulationError::UnsupportedAction(
                "invalid initial unit losses".into(),
            ));
        }
        let unit = self
            .state
            .units
            .get_mut(&id)
            .ok_or(crate::RuleRejection::UnknownUnit(id))?;
        unit.suppressed_steps = i32::try_from(steps)
            .map_err(|_| SimulationError::UnsupportedAction("too many initial losses".into()))?;
        unit.active_steps = active_steps;
        unit.specialists = specialists;
        unit.recovery_queue = Some(queue);
        Ok(self)
    }
    /// Air supply needs stock even in sessions without reconnaissance geometry.
    pub fn with_theater_stocks(
        mut self,
        stocks: std::collections::BTreeMap<FactionId, Vec<crate::TheaterAssetState>>,
    ) -> Result<Self, SimulationError> {
        if self.revision() != 0
            || stocks.keys().any(|f| {
                !self.state.turn_sequence.contains(f)
                    || self.state.battle_resources.theater_assets.contains_key(f)
                    || (self.state.battle_resources.cards.is_some()
                        && self.state.turn_sequence.first() == Some(f))
            })
        {
            return Err(SimulationError::UnsupportedAction(
                "conflicting theater stock".into(),
            ));
        }
        self.state.battle_resources.theater_assets.extend(stocks);
        Ok(self)
    }

    /// Attach verified raster geometry and phase stocks before issuing any commands.
    /// When a deck is attached its phase-zero asset list is authoritative.
    pub fn with_recon_inputs(
        mut self,
        grid: uoc_spatial::legacy_grid::LegacyGrid,
        stocks: std::collections::BTreeMap<uoc_domain::FactionId, Vec<crate::TheaterAssetState>>,
    ) -> Result<Self, SimulationError> {
        let (w, h) = grid.shape();
        let cells = self.state.map().cells();
        if self.state.revision() != 0
            || cells.len() != w * h
            || cells.iter().any(|(id, c)| {
                !grid.uv(*id).is_ok_and(|uv| {
                    usize::try_from(c.coord.u) == Ok(uv.u) && usize::try_from(c.coord.v) == Ok(uv.v)
                }) || (self.state.playable_hexes.contains(id) && c.land_sea.is_none())
            })
        {
            return Err(SimulationError::UnsupportedAction(
                "incompatible recon inputs".into(),
            ));
        }
        self.state.recon_grid = Some(grid);
        self.with_theater_stocks(stocks)
    }
    /// Bootstrap with the explicitly selected legacy map and effective supply rules.
    /// Unlike `from_scenario`, this requires enough input to resolve every active
    /// hub's initial stored supply status. No partial session escapes on error.
    pub fn from_scenario_with_supply_network(
        scenario: &uoc_scenario::ScenarioDefinition,
        layers: &uoc_scenario::scenario_rasters::ScenarioRasters,
        table: &uoc_scenario::terrain_supply::TerrainSupplyTable,
        config: &uoc_scenario::supply_config::SupplyConfig,
    ) -> Result<Self, SimulationError> {
        Self::from_scenario_with_routed_hqs(scenario, layers, table, config, Default::default())
    }
    /// Route HQ areas at command preparation on the validated battle rasters. Range
    /// and selected template terms come from the HQ catalog, not unit supply.
    pub fn from_scenario_with_routed_hqs(
        scenario: &uoc_scenario::ScenarioDefinition,
        layers: &uoc_scenario::scenario_rasters::ScenarioRasters,
        table: &uoc_scenario::terrain_supply::TerrainSupplyTable,
        config: &uoc_scenario::supply_config::SupplyConfig,
        hqs: std::collections::BTreeMap<uoc_domain::HqId, (u32, Option<crate::HqActionTerms>)>,
    ) -> Result<Self, SimulationError> {
        if layers.map_name() != scenario.map_name.as_str() {
            return Err(SimulationError::InvariantViolation {
                reason: "supply rasters belong to another map",
            });
        }
        let mut state = crate::bootstrap::state_from_scenario(scenario)?;
        crate::bootstrap::initialize_hub_network(&mut state, layers, table, config, hqs)?;
        Ok(Self::from_state(state))
    }
    #[cfg(test)]
    pub(crate) fn state_for_tests(&self) -> &GameState {
        &self.state
    }
    pub fn revision(&self) -> u64 {
        self.state.revision()
    }
    pub fn observe(&self, viewer: FactionId) -> Result<PlayerObservation, ObservationError> {
        observe(&self.state, viewer)
    }
    /// The authority layer authenticates the connection and binds its faction once.
    /// `PlayerSeat` checks active faction at commit; faction enrollment remains TODO.
    pub fn player_seat(&mut self, faction: FactionId) -> PlayerSeat<'_> {
        PlayerSeat {
            session: self,
            actor: ActionActor::Human(faction),
        }
    }
    /// Trusted runtime only; never expose this from UI or networking crates.
    pub fn ai_seat(&mut self, faction: FactionId) -> PlayerSeat<'_> {
        PlayerSeat {
            session: self,
            actor: ActionActor::Ai(faction),
        }
    }
}

/// ```compile_fail
/// use uoc_simulation::IssuedCommand;
/// let cmd = IssuedCommand { expected_revision: 0, actor: uoc_domain::ActionActor::System,
///                           action: uoc_domain::GameAction::EndTurn };
/// ```
///
/// ```compile_fail
/// use uoc_simulation::SimulationSession;
/// fn steal_truth(s: &SimulationSession) { let _ = s.read(); }
/// ```
pub fn authority_boundary() {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use uoc_domain::{HexId, PhaseKind};
    use uoc_spatial::HexMap;
    #[test]
    fn deployment_bootstrap_cannot_be_reissued_or_taken_over() {
        let mut scenario = uoc_scenario::fixtures::synthetic_duel();
        let first = scenario.turn_sequence[0];
        let second = scenario.turn_sequence[1];
        scenario.deployment_enabled.insert(first, true);
        scenario.deployment_enabled.insert(second, true);
        let mut session = SimulationSession::from_scenario(&scenario).unwrap();
        let initial = session.state.clone();
        let start = ActionIntent::new(0, GameAction::DeploymentStart);
        assert_eq!(
            session.player_seat(second).submit(start.clone()),
            Err(SimulationError::PermissionDenied)
        );
        assert_eq!(
            session.player_seat(first).submit(start),
            Err(SimulationError::NotImplemented("deployment_start"))
        );
        assert_eq!(session.state, initial);
        let end = |revision| ActionIntent::new(revision, GameAction::DeploymentEnd);
        let t = session.player_seat(first).submit(end(0)).unwrap();
        let incoming = session.state.clone();
        assert_eq!(
            session.player_seat(first).submit(end(1)),
            Err(SimulationError::PermissionDenied)
        );
        assert_eq!(
            session.player_seat(second).submit(end(0)),
            Err(SimulationError::StaleCommand {
                expected: 0,
                actual: 1
            })
        );
        assert_eq!(session.state, incoming);
        crate::transition::undo_delta(&mut session.state, t.delta()).unwrap();
        assert_eq!(session.state, initial);
    }

    #[test]
    fn initial_stragglers_require_one_valid_aggregate_per_hex() {
        let fresh =
            || SimulationSession::from_scenario(&uoc_scenario::fixtures::synthetic_duel()).unwrap();
        let entry = crate::StragglersState {
            at: HexId(1),
            faction: FactionId(1),
            steps: 3,
        };
        assert!(!fresh().state.stragglers_complete);
        let session = fresh().with_initial_stragglers([entry.clone()]).unwrap();
        assert_eq!(session.state.stragglers[&entry.at], entry);
        assert!(session.with_initial_stragglers([]).is_err());
        for invalid in [
            crate::StragglersState {
                at: HexId(999),
                ..entry.clone()
            },
            crate::StragglersState {
                faction: FactionId(999),
                ..entry.clone()
            },
            crate::StragglersState {
                steps: 0,
                ..entry.clone()
            },
            crate::StragglersState {
                steps: 4,
                ..entry.clone()
            },
        ] {
            assert!(fresh().with_initial_stragglers([invalid]).is_err());
        }
        assert!(
            fresh()
                .with_initial_stragglers([entry.clone(), entry])
                .is_err()
        );
        let mut started = fresh();
        started.state.revision = 1;
        assert!(started.with_initial_stragglers([]).is_err());
    }

    #[test]
    fn initial_supply_checks_identity_before_counter_bounds() {
        let load = |id, level, xp| {
            let row = InitialSupplyCondition {
                level,
                xp,
                ap: 0,
                mp: 0,
            };
            SimulationSession::from_scenario(&uoc_scenario::fixtures::synthetic_duel())
                .unwrap()
                .with_supply_conditions(Default::default(), [(id, row)].into())
        };
        let id = uoc_domain::UnitId(1);
        for (level, xp) in [(0, 0), (3, 399)] {
            let session = load(id, level, xp).unwrap();
            let unit = &session.state.units[&id];
            assert_eq!(unit.supply_level, i32::from(level));
            assert_eq!(unit.experience, i32::from(xp));
        }
        for (level, xp) in [(4, 399), (3, 400)] {
            assert!(matches!(
                load(id, level, xp),
                Err(SimulationError::UnsupportedAction(_))
            ));
        }
        let unknown = uoc_domain::UnitId(999);
        assert_eq!(
            load(unknown, 4, 400).err(),
            Some(crate::RuleRejection::UnknownUnit(unknown).into())
        );
    }

    #[test]
    fn unauthorized_faction_is_rejected_before_unimplemented_rules() {
        let state = GameState::empty_for_tests(
            Arc::new(HexMap::empty_for_tests()),
            crate::TurnState {
                turn: 1,
                phase_index: 0,
                active_faction: FactionId(1),
                phase_kind: PhaseKind::Playing,
                action_ordinal: 0,
            },
        );
        let mut session = SimulationSession::from_state(state);
        let result = session.player_seat(FactionId(2)).submit(ActionIntent::new(
            0,
            GameAction::Move {
                unit_id: uoc_domain::UnitId(1),
                route: vec![HexId(1)],
            },
        ));
        assert_eq!(result, Err(SimulationError::PermissionDenied));
        assert_eq!(session.revision(), 0);
    }
    #[test]
    fn observation_without_fog_data_fails_closed() {
        let state = GameState::empty_for_tests(
            Arc::new(HexMap::empty_for_tests()),
            crate::TurnState {
                turn: 1,
                phase_index: 0,
                active_faction: FactionId(1),
                phase_kind: PhaseKind::Playing,
                action_ordinal: 0,
            },
        );
        let session = SimulationSession::from_state(state);
        let view = session.observe(FactionId(1)).expect("own faction is known");
        assert!(view.visible_hexes().is_empty());
        assert!(view.own_units().is_empty());
    }
    #[test]
    fn bootstrapped_session_observes_and_still_rejects_unported_rules() {
        let mut session =
            SimulationSession::from_scenario(&uoc_scenario::fixtures::synthetic_duel())
                .expect("fixture scenario is valid");
        assert_eq!(session.revision(), 0);
        let view = session.observe(FactionId(1)).unwrap();
        assert_eq!(view.revision(), 0);
        assert_eq!(view.own_units().len(), 1);
        let result = session.player_seat(FactionId(1)).submit(ActionIntent::new(
            0,
            GameAction::Move {
                unit_id: uoc_domain::UnitId(1),
                route: vec![HexId(1)],
            },
        ));
        assert_eq!(result, Err(SimulationError::NotImplemented("action_move")));
        assert_eq!(session.revision(), 0);
    }
}

impl SimulationSession {
    /// Only a freshly bootstrapped session can anchor a complete journal.
    pub fn replay_origin(&self) -> Result<crate::ReplayOrigin<'_>, SimulationError> {
        crate::ReplayOrigin::new(&self.state)
    }

    /// Trusted persistence export. Must serialize ALL authority fields, RNG, and revision,
    /// using an explicit stable versioned DTO; do not derive Serialize on GameState.
    pub fn export_checkpoint(&self) -> Result<crate::CommittedCheckpoint, SimulationError> {
        Err(SimulationError::NotImplemented(
            "authoritative checkpoint export",
        ))
    }
    /// Restore accepts UNTRUSTED data and MUST validate schema, scenario/ruleset hash,
    /// foreign references, deterministic RNG state and domain invariants before returning.
    /// There is no public unchecked from_state constructor.
    pub fn restore_checkpoint(
        _scenario: &uoc_scenario::ScenarioDefinition,
        _snapshot_format: u32,
        _snapshot_bytes: &[u8],
        _ruleset_digest: [u8; 32],
    ) -> Result<Self, SimulationError> {
        Err(SimulationError::NotImplemented(
            "validated authoritative checkpoint restore",
        ))
    }
}

impl SimulationSession {
    /// Initial effective catalogs are independent of player command payloads.
    pub fn with_order_inputs(
        mut self,
        inputs: crate::OrderInputs,
    ) -> Result<Self, SimulationError> {
        let state = &mut self.state;
        if state.revision() != 0
            || state.battle_resources.orders.inputs.is_some()
            || inputs.terms.keys().any(|(h, _)| !state.hqs.contains_key(h))
            || inputs
                .oversupply
                .iter()
                .any(|id| !state.hqs.contains_key(id))
            || inputs
                .specializations
                .keys()
                .any(|key| !inputs.terms.contains_key(key))
            || inputs.rivers.iter().any(|e| {
                e.low >= e.high || !state.map().has_hex(e.low) || !state.map().has_hex(e.high)
            })
            || inputs
                .elastic_terrain
                .iter()
                .any(|h| !state.map().has_hex(*h))
            || inputs.enemy_zoc.iter().any(|(f, area)| {
                !state.factions.contains_key(f) || area.iter().any(|h| !state.map().has_hex(*h))
            })
            || inputs.upgrades.keys().any(|h| !state.hqs.contains_key(h))
            || inputs.arrivals.iter().any(|(id, a)| {
                a.unit.id != *id
                    || a.unit.active_steps < 0
                    || u16::try_from(a.unit.suppressed_steps).is_err()
                    || uoc_domain::UnitExperience::checked(a.unit.experience).is_none()
                    || state.units.contains_key(id)
                    || !inputs.movement.contains_key(id)
                    || !state.factions.contains_key(&a.unit.faction)
                    || a.unit.hq.is_some_and(|h| {
                        !state
                            .hqs
                            .get(&h)
                            .is_some_and(|hq| hq.faction == a.unit.faction)
                    })
                    || a.positions.iter().any(|h| !state.map().has_hex(*h))
            })
        {
            return Err(SimulationError::UnsupportedAction(
                "invalid initial order inputs".into(),
            ));
        }
        state.battle_resources.enroute_units = inputs.arrivals.keys().copied().collect();
        state.battle_resources.orders.inputs = Some(std::sync::Arc::new(inputs));
        Ok(self)
    }
}

impl SimulationSession {
    /// Enable the original battle model only for a fully configured host.
    pub fn with_combat_seed(
        mut self,
        seed: u64,
        objectives: impl IntoIterator<Item = crate::ObjectiveState>,
    ) -> Result<Self, SimulationError> {
        let s = &mut self.state;
        let invalid = || SimulationError::UnsupportedAction("invalid combat setup".into());
        let orders = s
            .battle_resources
            .orders
            .inputs
            .as_ref()
            .ok_or_else(invalid)?;
        let map = orders.combat.as_ref().ok_or_else(invalid)?;
        if s.revision() != 0
            || s.rng.algorithm_tag != "unconfigured"
            || !s.supply_hubs_complete
            || !s.stragglers_complete
            || s.map_object_baseline.is_none()
            || map.topology.node_count() != s.map().cells().len()
            || s.map().cells().keys().any(|h| !map.topology.contains(*h))
            || s.playable_hexes.iter().any(|h| {
                !matches!(map.cover.get(h), Some(0..=3)) || !s.ownership.hex_owner.contains_key(h)
            })
            || !map.coast.is_subset(&s.playable_hexes)
            || map
                .roads
                .iter()
                .chain(&map.blocked)
                .any(|e| e.low >= e.high || !s.map().has_hex(e.low) || !s.map().has_hex(e.high))
        {
            return Err(invalid());
        }
        for obj in objectives {
            let valid_target = match obj.at {
                Some(h) => {
                    s.playable_hexes.contains(&h)
                        && !s.battle_resources.kill_targets.contains_key(&obj.id)
                }
                None => {
                    s.battle_resources.kill_targets.contains_key(&obj.id)
                        && obj.controlling_faction.is_none()
                }
            };
            if !valid_target
                || [obj.controlling_faction, obj.player_faction]
                    .into_iter()
                    .flatten()
                    .any(|f| !s.factions.contains_key(&f))
                || s.objectives.insert(obj.id, obj).is_some()
            {
                return Err(invalid());
            }
        }
        s.rng = crate::DeterministicRandomState {
            algorithm_tag: crate::state::COMBAT_STREAM.into(),
            state_bytes: seed.to_le_bytes().to_vec(),
        };
        Ok(self)
    }

    /// Trusted forecast. Run the same validation and draws on an isolated copy,
    /// and project only the active faction's observation.
    pub fn preview_combat(
        &self,
        intent: ActionIntent,
    ) -> Result<PlayerObservation, SimulationError> {
        use uoc_domain::ActionKind::*;
        if !matches!(
            intent.action().kind(),
            Combat
                | AssaultCrossing
                | Pindown
                | SetPieceAttack
                | SuppressiveFire
                | NavalAssault
                | AirAttack
                | SaturationStrike
                | FlyingArtillery
                | NavalBombardment
        ) {
            return Err(crate::RuleRejection::UnitIneligible.into());
        }
        let actor = self.state.turn().active_faction;
        let mut copy = Self::from_state(self.state.clone());
        copy.player_seat(actor).submit(intent)?;
        copy.observe(actor)
            .map_err(|_| SimulationError::InvalidPatch("combat projection failed"))
    }
}

#[cfg(test)]
mod combat_tests;

impl SimulationSession {
    /// Opt into the portfolio battle model using the geometry and vectors already
    /// checked by from_scenario_with_supply_network or from_scenario_with_routed_hqs.
    /// Gameplay catalogs and initial visibility remain explicit host inputs.
    pub fn with_routed_combat(
        self,
        mut orders: crate::OrderInputs,
        seed: u64,
        objectives: impl IntoIterator<Item = crate::ObjectiveState>,
    ) -> Result<Self, SimulationError> {
        use uoc_logistics::supply_cost::{Barrier, Traffic, static_edge_features};
        use uoc_scenario::terrain_supply::{TerrainRelief, TerrainSupplyCost};
        use uoc_spatial::LandSea;
        let s = &self.state;
        let invalid = || {
            SimulationError::UnsupportedAction("incomplete or conflicting combat rasters".into())
        };
        let routes = s.hub_routes.as_ref().ok_or_else(invalid)?;
        if orders.combat.is_some() || !orders.rivers.is_empty() {
            return Err(invalid());
        }
        let mut map = crate::CombatMap {
            topology: routes.topology.clone(),
            cover: Default::default(),
            coast: Default::default(),
            roads: Default::default(),
            blocked: Default::default(),
        };
        for &at in &s.playable_hexes {
            let code = routes.terrain.resolved_code_at(at).map_err(|_| invalid())?;
            let terrain = routes.table.properties(code).ok_or_else(invalid)?;
            let cover = match terrain.relief {
                TerrainRelief::Other => 0,
                TerrainRelief::Mountain => 2,
                TerrainRelief::Alpine => 3,
            };
            map.cover.insert(at, cover);
            if terrain.sea {
                continue;
            }
            for (to, edge) in map.topology.neighbors(at).ok_or_else(invalid)? {
                if s.map().land_sea(to) == Some(LandSea::Sea) {
                    map.coast.insert(at);
                }
                if !s.playable_hexes.contains(&to) || s.map().land_sea(to) != Some(LandSea::Land) {
                    continue;
                }
                if terrain.movement == TerrainSupplyCost::Blocked {
                    map.blocked.insert(edge);
                }
                if at > to {
                    continue;
                }
                let (barrier, traffic) =
                    static_edge_features(routes.vectors.edge(at, to).map_err(|_| invalid())?)?;
                if traffic != Traffic::None {
                    map.roads.insert(edge);
                }
                match barrier {
                    Barrier::MajorRiver | Barrier::MinorRiver => {
                        orders.rivers.insert(edge);
                    }
                    Barrier::OtherRiver => {
                        map.blocked.insert(edge);
                    }
                    Barrier::Escarpment if traffic == Traffic::None => {
                        map.blocked.insert(edge);
                    }
                    _ => {}
                }
            }
        }
        orders.combat = Some(map);
        self.with_order_inputs(orders)?
            .with_combat_seed(seed, objectives)
    }
}

impl SimulationSession {
    /// The returned path includes the origin. Only the current faction can plan.
    pub fn movement_route(
        &self,
        viewer: FactionId,
        unit: uoc_domain::UnitId,
        destination: uoc_domain::HexId,
    ) -> Result<Option<Vec<uoc_domain::HexId>>, SimulationError> {
        if viewer != self.state.turn().active_faction {
            return Err(SimulationError::PermissionDenied);
        }
        crate::rules::action_rules::combat::route_to(&self.state, unit, destination)
    }
}

impl SimulationSession {
    /// Public scheduler facts only. Issuing a command still requires a seat
    /// and the matching revision.
    pub fn active_phase(&self) -> (u32, FactionId, uoc_domain::PhaseKind) {
        let turn = self.state.turn();
        (turn.turn, turn.active_faction, turn.phase_kind)
    }
}
