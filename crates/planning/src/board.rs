//! Board is a derived, cacheable analysis of the *observation*, not another GameState.
//! Legacy Board contains Objectives, AIUnits, AIHQs, SupplyNetwork, Territory,
//! EnemyUnits, Targets, FrontLineArea; it invalidates caches after game changes.
//! Important: the legacy evaluation also directly references `_game` / AIProxy;
//! those accesses must be re-expressed as filtered observations by the trusted simulation.
use crate::error::{PlanningError, PlanningResult};
use std::collections::BTreeSet;
use uoc_domain::{HexId, UnitId};
use uoc_observation::PlayerObservation;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChangeTag {
    Ownership,
    FogOfWar,
    EnemyKilled,
    OwnUnitKilled,
    UnitMoved,
    AiSupply,
    Bridges,
    Headquarters,
    Objectives,
    TurnChanged,
    /// Unknown legacy string: cannot presume it leaves caches valid.
    Unclassified,
}
impl ChangeTag {
    pub fn legacy_name(self) -> &'static str {
        match self {
            Self::Ownership => "ownership",
            Self::FogOfWar => "fow",
            Self::EnemyKilled => "kill_enemy",
            Self::OwnUnitKilled => "own_unit_kia",
            Self::UnitMoved => "unit_move",
            Self::AiSupply => "ai_supply",
            Self::Bridges => "bridge_destroy",
            Self::Headquarters => "hq_move",
            Self::Objectives => "objective",
            Self::TurnChanged => "turn",
            Self::Unclassified => "unknown",
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct ChangeSet {
    tags: BTreeSet<ChangeTag>,
}
impl ChangeSet {
    pub fn insert(&mut self, tag: ChangeTag) {
        self.tags.insert(tag);
    }
    pub fn contains(&self, tag: ChangeTag) -> bool {
        self.tags.contains(&tag)
    }
    pub fn is_empty(&self) -> bool {
        self.tags.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = &ChangeTag> {
        self.tags.iter()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AnalysisKind {
    Objectives,
    OwnUnits,
    OwnHeadquarters,
    OwnSupply,
    OwnTerritory,
    EnemyContacts,
    EnemySupplyEstimate,
    EnemyTerritoryEstimate,
    Targets,
    FrontLine,
    Rivers,
    Threats,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetHint {
    pub at: HexId,
    pub role: TargetRole,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetRole {
    Capture,
    Defend,
    Attack,
    Kill,
    Position,
    Reconnaissance,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontAssessment {
    pub contested: BTreeSet<HexId>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupplyAssessment {
    pub known_out_of_supply: BTreeSet<UnitId>,
}

/// Implementations may only derive facts from public/owned observation fields.
/// `Unknown` information must never be replaced with actual hidden enemy state.
pub trait BoardQuery: Send + Sync {
    fn target_hints(&self) -> PlanningResult<Vec<TargetHint>>;
    fn front(&self) -> PlanningResult<FrontAssessment>;
    fn supply(&self) -> PlanningResult<SupplyAssessment>;
    fn invalidate(&mut self, changes: &ChangeSet, new_revision: u64);
}
/// The unimplemented derived-analysis backend. `revision` helps prevent stale caches.
pub struct ObservedBoard {
    revision: u64,
    invalidated: BTreeSet<AnalysisKind>,
}
impl ObservedBoard {
    pub fn from_observation(obs: &PlayerObservation) -> Self {
        Self {
            revision: obs.revision(),
            invalidated: BTreeSet::new(),
        }
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn invalidated(&self) -> &BTreeSet<AnalysisKind> {
        &self.invalidated
    }
}
impl BoardQuery for ObservedBoard {
    fn target_hints(&self) -> PlanningResult<Vec<TargetHint>> {
        Err(PlanningError::NotImplemented("Board.targets"))
    }
    fn front(&self) -> PlanningResult<FrontAssessment> {
        Err(PlanningError::NotImplemented("Board.front_line_area"))
    }
    fn supply(&self) -> PlanningResult<SupplyAssessment> {
        Err(PlanningError::NotImplemented("Board.ai_supply_network"))
    }
    fn invalidate(&mut self, changes: &ChangeSet, new_revision: u64) {
        self.revision = new_revision;
        // Conservative invalidation is correct until legacy dependency graph is established.
        if !changes.is_empty() {
            self.invalidated.extend([
                AnalysisKind::Objectives,
                AnalysisKind::OwnUnits,
                AnalysisKind::OwnHeadquarters,
                AnalysisKind::OwnSupply,
                AnalysisKind::OwnTerritory,
                AnalysisKind::EnemyContacts,
                AnalysisKind::EnemySupplyEstimate,
                AnalysisKind::EnemyTerritoryEstimate,
                AnalysisKind::Targets,
                AnalysisKind::FrontLine,
                AnalysisKind::Rivers,
                AnalysisKind::Threats,
            ]);
        }
    }
}
