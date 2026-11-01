use std::{collections::{BTreeMap, BTreeSet}, sync::Arc};
use uoc_domain::{AssetId, FactionId, HexEdge, HexId, HqId, ObjectiveId, PhaseKind, SupplyHubId, SupplySourceId, UnitId};
use uoc_spatial::HexMap;

/// Values mirror verified legacy field names; semantics and ranges are still TODO.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitState {
    pub id: UnitId,
    pub type_tag: String,
    pub faction: FactionId,
    pub at: Option<HexId>,
    pub hq: Option<HqId>,
    pub active_steps: i32,        // legacy act_st
    pub suppressed_steps: i32,    // legacy sup_st
    pub experience: i32,          // legacy xp
    pub entrenchment: i32,        // legacy entr
    pub supply_level: i32,        // legacy supply (value 3 is reported as full)
    pub move_points: i32,         // legacy mp; precise units TBD
    pub action_points: i32,       // legacy ap; constants TBD
    pub retreated: i32,
    pub specialists: Vec<SpecialistState>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecialistState { pub type_tag: String, pub active: bool, pub captured: bool }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HqState {
    pub id: HqId, pub faction: FactionId, pub at: Option<HexId>,
    pub command_points: i32, pub force_pool: Vec<ForcePoolEntry>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForcePoolEntry { pub type_tag: String, pub steps: i32 }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectiveState {
    pub id: ObjectiveId, pub at: Option<HexId>, pub controlling_faction: Option<FactionId>,
    pub primary: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupplyHubState { pub id: SupplyHubId, pub at: HexId, pub faction: FactionId, pub trucks: i32, pub value: i32 }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupplySourceState { pub id: SupplySourceId, pub at: HexId, pub faction: FactionId, pub source_kind: String, pub value: i32 }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StragglersState { pub at: HexId, pub faction: FactionId, pub steps: i32 }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrepositionedAssetState { pub id: AssetId, pub at: Option<HexId>, pub kind: String }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnState {
    pub turn: u32, pub phase_index: usize, pub active_faction: FactionId,
    pub phase_kind: PhaseKind, pub action_ordinal: u64,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnershipState { pub hex_owner: BTreeMap<HexId, Option<FactionId>> }
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VisibilityState {
    /// Explicitly modeled rather than assuming any absent hex is visible.
    pub hidden_hexes: BTreeMap<FactionId, BTreeSet<HexId>>,
    pub intel_markers: BTreeMap<FactionId, BTreeSet<HexId>>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InfrastructureState {
    pub destroyed_bridges: BTreeSet<HexEdge>,
    pub destroyed_hexes: BTreeSet<HexId>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeterministicRandomState { pub algorithm_tag: String, pub state_bytes: Vec<u8> }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WeatherState {
    pub per_hex: BTreeMap<HexId, String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardState { pub type_tag: String, pub unit: Option<UnitId> }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TheaterAssetState { pub type_tag: String, pub uses_remaining: i32 }
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BattleResources {
    pub scores: BTreeMap<String, i64>, // original keys include objectives, enemy_kia, casualties
    pub pending_cards: Vec<CardState>,
    pub theater_assets: Vec<TheaterAssetState>,
    pub enroute_units: BTreeSet<UnitId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameState {
    pub(crate) static_map: Arc<HexMap>,
    pub(crate) units: BTreeMap<UnitId, UnitState>,
    pub(crate) hqs: BTreeMap<HqId, HqState>,
    pub(crate) objectives: BTreeMap<ObjectiveId, ObjectiveState>,
    pub(crate) supply_hubs: BTreeMap<SupplyHubId, SupplyHubState>,
    pub(crate) supply_sources: BTreeMap<SupplySourceId, SupplySourceState>,
    pub(crate) stragglers: BTreeMap<HexId, StragglersState>,
    pub(crate) prepositioned_assets: BTreeMap<AssetId, PrepositionedAssetState>,
    pub(crate) ownership: OwnershipState,
    pub(crate) weather: WeatherState,
    pub(crate) battle_resources: BattleResources,
    pub(crate) visibility: VisibilityState,
    pub(crate) infrastructure: InfrastructureState,
    pub(crate) turn: TurnState,
    pub(crate) rng: DeterministicRandomState,
    pub(crate) revision: u64,
}
impl GameState {
    /// For test fixtures; NOT a valid playable scenario without additional setup.
    #[cfg(test)]
    pub(crate) fn empty_for_tests(map: Arc<HexMap>, turn: TurnState) -> Self {
        Self {
            static_map: map, units: BTreeMap::new(), hqs: BTreeMap::new(),
            objectives: BTreeMap::new(), supply_hubs: BTreeMap::new(), supply_sources: BTreeMap::new(),
            stragglers: BTreeMap::new(), prepositioned_assets: BTreeMap::new(),
            ownership: OwnershipState::default(), weather: WeatherState::default(),
            battle_resources: BattleResources::default(), visibility: VisibilityState::default(),
            infrastructure: InfrastructureState::default(), turn,
            rng: DeterministicRandomState { algorithm_tag: "unconfigured".into(), state_bytes: vec![] }, revision: 0,
        }
    }
    pub fn revision(&self) -> u64 { self.revision }
    pub fn map(&self) -> &HexMap { &self.static_map }
    pub fn units(&self) -> &BTreeMap<UnitId, UnitState> { &self.units }
    pub fn headquarters(&self) -> &BTreeMap<HqId, HqState> { &self.hqs }
    pub fn objectives(&self) -> &BTreeMap<ObjectiveId, ObjectiveState> { &self.objectives }
    pub fn supply_hubs(&self) -> &BTreeMap<SupplyHubId, SupplyHubState> { &self.supply_hubs }
    pub fn supply_sources(&self) -> &BTreeMap<SupplySourceId, SupplySourceState> { &self.supply_sources }
    pub fn stragglers(&self) -> &BTreeMap<HexId, StragglersState> { &self.stragglers }
    pub fn ownership(&self) -> &OwnershipState { &self.ownership }
    pub fn weather(&self) -> &WeatherState { &self.weather }
    pub fn battle_resources(&self) -> &BattleResources { &self.battle_resources }
    pub fn visibility(&self) -> &VisibilityState { &self.visibility }
    pub fn infrastructure(&self) -> &InfrastructureState { &self.infrastructure }
    pub fn turn(&self) -> &TurnState { &self.turn }
    pub fn rng(&self) -> &DeterministicRandomState { &self.rng }
}
