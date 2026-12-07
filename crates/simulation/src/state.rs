use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use uoc_domain::{
    ActionActor, AssetId, FactionId, GameAction, HexEdge, HexId, HqId, ObjectiveId, PhaseKind,
    SupplyHubId, SupplySourceId, UnitId,
};
use uoc_scenario::supply_sources::SourceKind;
use uoc_spatial::HexMap;

/// Values mirror verified legacy field names; semantics and ranges are still TODO.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitState {
    pub id: UnitId,
    pub type_tag: String,
    pub faction: FactionId,
    pub at: Option<HexId>,
    pub hq: Option<HqId>,
    pub active_steps: i32,     // legacy act_st
    pub suppressed_steps: i32, // legacy sup_st
    pub experience: i32,       // legacy xp
    pub entrenchment: i32,     // legacy entr
    pub supply_level: i32,     // legacy supply (value 3 is reported as full)
    pub move_points: i32,      // legacy mp; resolved from the unit-type catalog, not guessed
    pub action_points: i32,    // legacy ap; ap_full = 3 in source constants
    pub losses: i32,           // legacy losses
    pub ap_start_turn: bool,   // legacy ap_start_turn
    pub supplied_by: i32,      // legacy supplied_by
    pub hidden_defense: bool,  // legacy hidden_defense
    pub retreated: i32,
    pub specialists: Vec<SpecialistState>,
}
/// Legacy `factions[faction].deployed`; player-slot assignment belongs to the trusted host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactionState {
    pub deployed: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecialistState {
    pub type_tag: String,
    pub active: bool,
    pub captured: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HqState {
    pub id: HqId,
    pub faction: FactionId,
    pub at: Option<HexId>,
    pub command_points: i32,
    pub force_pool: Vec<ForcePoolEntry>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForcePoolEntry {
    pub type_tag: String,
    pub steps: i32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectiveState {
    pub id: ObjectiveId,
    pub at: Option<HexId>,
    pub controlling_faction: Option<FactionId>,
    /// Legacy `player_faction`: whose objective list this belongs to.
    pub player_faction: Option<FactionId>,
    pub primary: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupplyHubState {
    pub id: SupplyHubId,
    pub at: HexId,
    pub faction: FactionId,
    pub trucks: i32,
    pub value: i32,
    /// Stored start-of-turn supply status; unknown until authoritative calculation.
    pub(crate) in_supply: Option<bool>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupplySourceState {
    /// Stable position in the scenario declaration sequence.
    pub(crate) declaration_order: usize,
    pub id: SupplySourceId,
    pub at: HexId,
    pub faction: FactionId,
    pub source_kind: SourceKind,
    pub value: i32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StragglersState {
    pub at: HexId,
    pub faction: FactionId,
    pub steps: i32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrepositionedAssetState {
    pub id: AssetId,
    pub at: Option<HexId>,
    pub kind: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnState {
    pub turn: u32,
    pub phase_index: usize,
    pub active_faction: FactionId,
    pub phase_kind: PhaseKind,
    pub action_ordinal: u64,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnershipState {
    pub hex_owner: BTreeMap<HexId, Option<FactionId>>,
}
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
    /// A value of true means the pontoon is still being built.
    pub(crate) pontoon_bridges: BTreeMap<HexEdge, bool>,
    pub(crate) ruined_cities: BTreeSet<HexId>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeterministicRandomState {
    pub algorithm_tag: String,
    pub state_bytes: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WeatherState {
    /// An absent entry means unknown, not dry weather.
    pub per_hex: BTreeMap<HexId, WeatherKind>,
}
/// Weather values, independent of the selected game's numeric codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeatherKind {
    Dry,
    Snow,
    Mud,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardState {
    pub type_tag: String,
    pub unit: Option<UnitId>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TheaterAssetState {
    pub type_tag: String,
    pub uses_remaining: i32,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BattleResources {
    pub scores: BTreeMap<String, i64>, // original keys include objectives, enemy_kia, casualties
    pub pending_cards: Vec<CardState>,
    pub theater_assets: Vec<TheaterAssetState>,
    pub enroute_units: BTreeSet<UnitId>,
    /// Effective supply values are absent when the scenario inputs are unknown.
    pub(crate) phase_supply_values: BTreeMap<FactionId, u8>,
    /// Absence means initial truck data has not been loaded, not zero trucks.
    /// Mutation is restricted to the private simulation transaction path.
    pub(crate) truck_queues: BTreeMap<FactionId, uoc_logistics::trucks::TruckQueue>,
}

/// One committed entry of legacy `ar_list`, with the `ar_ord` assigned before it was applied.
/// Fields stay private so a viewer crate cannot forge history entries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionRecord {
    ordinal: u64,
    actor: ActionActor,
    action: GameAction,
}
impl ActionRecord {
    pub(crate) fn new(ordinal: u64, actor: ActionActor, action: GameAction) -> Self {
        Self {
            ordinal,
            actor,
            action,
        }
    }
    pub fn ordinal(&self) -> u64 {
        self.ordinal
    }
    pub fn actor(&self) -> &ActionActor {
        &self.actor
    }
    pub fn action(&self) -> &GameAction {
        &self.action
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameState {
    pub(crate) static_map: Arc<HexMap>,
    /// Immutable scenario playable mask; does not itself imply land or ownership.
    pub(crate) playable_hexes: BTreeSet<HexId>,
    /// None means the map-object baseline is not known to be complete.
    pub(crate) map_object_baseline: Option<MapObjectBaseline>,
    pub(crate) units: BTreeMap<UnitId, UnitState>,
    pub(crate) factions: BTreeMap<FactionId, FactionState>,
    /// Immutable phase order (`turn_seq`); index = phase.
    pub(crate) turn_sequence: Vec<FactionId>,
    /// Immutable per-phase deployment flag (`deployment[phase]`).
    pub(crate) deployment: Vec<bool>,
    /// Legacy `num_turns` (scenario `base_num_turns`).
    pub(crate) num_turns: u32,
    /// Legacy `ar_list`; reset by end-turn/deployment-end, never a viewer API.
    pub(crate) action_history: Vec<ActionRecord>,
    pub(crate) hqs: BTreeMap<HqId, HqState>,
    pub(crate) objectives: BTreeMap<ObjectiveId, ObjectiveState>,
    pub(crate) supply_hubs: BTreeMap<SupplyHubId, SupplyHubState>,
    /// Whether the initial hub list was explicitly supplied; immutable at bootstrap.
    pub(crate) supply_hubs_complete: bool,
    pub(crate) supply_sources_complete: bool,
    pub(crate) supply_sources: BTreeMap<SupplySourceId, SupplySourceState>,
    pub(crate) stragglers: BTreeMap<HexId, StragglersState>,
    /// Only a complete imported list can establish that a cell has no stragglers.
    pub(crate) stragglers_complete: bool,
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MapObjectBaseline {
    pub permanent_bridges: BTreeSet<HexEdge>,
    pub cities: BTreeSet<HexId>,
}
impl GameState {
    /// For test fixtures; NOT a valid playable scenario without additional setup.
    #[cfg(test)]
    pub(crate) fn empty_for_tests(map: Arc<HexMap>, turn: TurnState) -> Self {
        Self {
            static_map: map,
            playable_hexes: BTreeSet::new(),
            map_object_baseline: None,
            units: BTreeMap::new(),
            factions: BTreeMap::from([(turn.active_faction, FactionState { deployed: false })]),
            turn_sequence: vec![turn.active_faction],
            deployment: vec![false],
            num_turns: 1,
            action_history: Vec::new(),
            hqs: BTreeMap::new(),
            objectives: BTreeMap::new(),
            supply_hubs: BTreeMap::new(),
            supply_hubs_complete: false,
            supply_sources_complete: false,
            supply_sources: BTreeMap::new(),
            stragglers: BTreeMap::new(),
            stragglers_complete: false,
            prepositioned_assets: BTreeMap::new(),
            ownership: OwnershipState::default(),
            weather: WeatherState::default(),
            battle_resources: BattleResources::default(),
            visibility: VisibilityState::default(),
            infrastructure: InfrastructureState::default(),
            turn,
            rng: DeterministicRandomState {
                algorithm_tag: "unconfigured".into(),
                state_bytes: vec![],
            },
            revision: 0,
        }
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn map(&self) -> &HexMap {
        &self.static_map
    }
    pub fn units(&self) -> &BTreeMap<UnitId, UnitState> {
        &self.units
    }
    pub fn factions(&self) -> &BTreeMap<FactionId, FactionState> {
        &self.factions
    }
    pub fn turn_sequence(&self) -> &[FactionId] {
        &self.turn_sequence
    }
    pub fn num_turns(&self) -> u32 {
        self.num_turns
    }
    pub fn action_history(&self) -> &[ActionRecord] {
        &self.action_history
    }
    /// Source `deployment[phase]`, aligned with `turn_sequence`.
    pub(crate) fn deployment_enabled_at(&self, phase_index: usize) -> bool {
        self.deployment.get(phase_index).copied().unwrap_or(false)
    }
    /// Source `is_in_deployment_phase(phase)`: deployment flag set and not yet deployed.
    pub(crate) fn is_in_deployment_phase_at(&self, phase_index: usize) -> bool {
        let Some(faction) = self.turn_sequence.get(phase_index) else {
            return false;
        };
        let deployed = self
            .factions
            .get(faction)
            .map(|state| state.deployed)
            .unwrap_or(false);
        self.deployment_enabled_at(phase_index) && !deployed
    }
    pub fn headquarters(&self) -> &BTreeMap<HqId, HqState> {
        &self.hqs
    }
    pub fn objectives(&self) -> &BTreeMap<ObjectiveId, ObjectiveState> {
        &self.objectives
    }
    pub fn supply_hubs(&self) -> &BTreeMap<SupplyHubId, SupplyHubState> {
        &self.supply_hubs
    }
    /// Whether the scenario supplied a complete list of declared sources.
    pub fn supply_sources_complete(&self) -> bool {
        self.supply_sources_complete
    }

    pub fn supply_sources(&self) -> &BTreeMap<SupplySourceId, SupplySourceState> {
        &self.supply_sources
    }
    pub fn stragglers(&self) -> &BTreeMap<HexId, StragglersState> {
        &self.stragglers
    }
    pub fn ownership(&self) -> &OwnershipState {
        &self.ownership
    }
    pub fn weather(&self) -> &WeatherState {
        &self.weather
    }
    pub fn battle_resources(&self) -> &BattleResources {
        &self.battle_resources
    }
    pub fn visibility(&self) -> &VisibilityState {
        &self.visibility
    }
    pub fn infrastructure(&self) -> &InfrastructureState {
        &self.infrastructure
    }
    pub fn turn(&self) -> &TurnState {
        &self.turn
    }
    pub fn rng(&self) -> &DeterministicRandomState {
        &self.rng
    }
}
