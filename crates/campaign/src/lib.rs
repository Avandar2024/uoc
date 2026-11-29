#![forbid(unsafe_code)]
//! Across-scenario strategic state. Separate from one battle's GameState.
pub mod error;
pub use error::*;
use std::collections::{BTreeMap, BTreeSet};
use uoc_domain::{CampaignId, FactionId, HqId, ScenarioId, UnitId};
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
    pub id: CampaignId,
    pub scenario_progress: BTreeMap<ScenarioId, String>,
    pub conferences: Vec<ConferenceState>,
    pub persistent_units: BTreeSet<UnitId>,
    pub persistent_hqs: BTreeSet<HqId>,
    pub prestige_by_faction: BTreeMap<FactionId, i64>,
    pub score_by_faction: BTreeMap<FactionId, i64>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleOutcome {
    pub scenario: ScenarioId,
    pub winner: Option<FactionId>,
}

/// Legacy conference/segment/track/rewards rules to be verified before implementation.
pub fn commit_battle_outcome(
    _campaign: &mut CampaignState,
    _outcome: &BattleOutcome,
) -> Result<(), CampaignError> {
    Err(CampaignError::NotImplemented)
}
