//! Session owns the sole authoritative state. No `read(&GameState)` public escape hatch.
mod legacy_losses;
use crate::observation::observe;
use crate::rules::{LegacyRulesUnderReconstruction, execute_with};
use crate::{GameState, ObservationError, SimulationError, Transition};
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
        Ok(Self {
            state: crate::bootstrap::state_from_scenario(scenario)?,
        })
    }
    /// Initialize a fresh battle with a caller-resolved campaign deck and prestige.
    /// No mutable handle to that deck is retained outside the session.
    pub fn from_scenario_with_cards(
        scenario: &uoc_scenario::ScenarioDefinition,
        cards: crate::BattleCardBudget,
    ) -> Result<Self, SimulationError> {
        let mut session = Self::from_scenario(scenario)?;
        session.state.battle_resources.cards = Some(cards);
        Ok(session)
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
    /// Install decoded battle-start weather and unit supply counters. Omitted
    /// weather stays unknown; omitted units retain their scenario defaults.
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
        for (id, row) in units {
            let u = self
                .state
                .units
                .get_mut(&id)
                .ok_or(crate::RuleRejection::UnknownUnit(id))?;
            if row.level > 3 || row.xp > 399 {
                return Err(SimulationError::UnsupportedAction(
                    "invalid initial unit supply condition".into(),
                ));
            }
            u.supply_level = i32::from(row.level);
            u.action_points = row.ap;
            u.move_points = row.mp;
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
            || stocks.keys().any(|f| {
                !self.state.turn_sequence.contains(f)
                    || (self.state.battle_resources.cards.is_some()
                        && self.state.turn_sequence.first() == Some(f))
            })
        {
            return Err(SimulationError::UnsupportedAction(
                "incompatible recon inputs".into(),
            ));
        }
        self.state.recon_grid = Some(grid);
        self.state.battle_resources.theater_assets = stocks;
        Ok(self)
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
        Ok(Self { state })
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
        let mut session = SimulationSession { state };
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
        let session = SimulationSession { state };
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
