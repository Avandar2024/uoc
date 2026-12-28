//! Sealed strategic output of a finished two-seat battle.
use super::SimulationSession;
use crate::{BattleOutcome, SimulationError, SimulationResult};
use std::collections::BTreeSet;
use uoc_domain::{FactionId, PhaseKind, UnitId};
use uoc_scenario::campaign_route::ReturningForces;

/// Process-local identity. Never serialized or used in deterministic game state.
#[derive(Clone)]
pub struct CampaignSource(std::sync::Arc<()>);

impl CampaignSource {
    pub(super) fn new() -> Self {
        Self(std::sync::Arc::new(()))
    }

    pub fn owns(&self, exit: &CampaignExit) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &exit.source.0)
    }
}

pub struct CampaignExit {
    source: CampaignSource,
    revision: u64,
    seats: [FactionId; 2],
    winner: FactionId,
    prestige: i64,
    forces: ReturningForces,
}

impl CampaignExit {
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn seats(&self) -> [FactionId; 2] {
        self.seats
    }
    pub fn winner(&self) -> FactionId {
        self.winner
    }
    pub fn prestige(&self) -> i64 {
        self.prestige
    }
    pub fn forces(&self) -> &ReturningForces {
        &self.forces
    }
    pub fn into_forces(self) -> ReturningForces {
        self.forces
    }
}

impl SimulationSession {
    pub fn campaign_source(&self) -> CampaignSource {
        self.source.clone()
    }

    pub fn campaign_exit(&self, ids: &BTreeSet<UnitId>) -> SimulationResult<CampaignExit> {
        if self.active_phase().2 != PhaseKind::Completed || self.revision() == 0 {
            return Err(SimulationError::InvalidPhase);
        }
        let &[player, opponent] = self.state.turn_sequence() else {
            return Err(SimulationError::InvalidPhase);
        };
        let winner = match self.battle_result() {
            Some((BattleOutcome::Victory, None)) => player,
            Some((BattleOutcome::Defeat, None)) => opponent,
            Some((BattleOutcome::Surrender, Some(side))) if side == player => opponent,
            Some((BattleOutcome::Surrender, Some(side))) if side == opponent => player,
            _ => return Err(SimulationError::InvalidPhase),
        };
        let mut forces = ReturningForces::default();
        if winner == player {
            forces = self.campaign_forces(player)?;
            forces.units.retain(|id, _| ids.contains(id));
        }
        Ok(CampaignExit {
            source: self.campaign_source(),
            revision: self.revision(),
            seats: [player, opponent],
            winner,
            prestige: self
                .objective_prestige(player)
                .ok_or(SimulationError::InvalidPhase)?,
            forces,
        })
    }
}
