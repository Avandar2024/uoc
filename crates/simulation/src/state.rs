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
    pub recovery_movement: Option<uoc_scenario::RecoveryMovement>,
    pub id: UnitId,
    pub type_tag: String,
    pub faction: FactionId,
    pub at: Option<HexId>,
    pub hq: Option<HqId>,
    pub has_equipment: bool,
    pub has_defense_flag: bool,
    pub motor_pool: Option<MotorPoolState>,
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
    pub(crate) recovery_queue: Option<RecoveryQueue>,
}

impl UnitState {
    /// Game.set_units_hidden_defense and set_units_data_deployment
    /// (game.py:1402-1404,1543-1548). ap_none is zero (constants.py:17).
    /// The separate ap_start_turn snapshot is not assigned by these methods.
    pub(crate) fn enter_deployment(&mut self) {
        self.action_points = 0;
        self.move_points = 0;
        self.hidden_defense = true;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotorPoolState {
    Available,
    Used,
}
/// Legacy `factions[faction].deployed`; player-slot assignment belongs to the trusted host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactionState {
    pub deployed: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryLoss {
    Step,
    Specialist(usize),
}
/// Inactive subsequence of the loss queue. Specialist slots reference the supplied
/// roster in original dictionary iteration order (not legacy dictionary keys).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveryQueue {
    pub inactive: Vec<RecoveryLoss>,
    pub tow_blocked: BTreeSet<usize>,
}
impl RecoveryQueue {
    pub(crate) fn matches(&self, steps: usize, specialists: &[SpecialistState]) -> bool {
        let mut seen = BTreeSet::new();
        let mut ordinary = 0;
        for loss in &self.inactive {
            match loss {
                RecoveryLoss::Step => ordinary += 1,
                RecoveryLoss::Specialist(i) => {
                    if !specialists.get(*i).is_some_and(|s| !s.active) || !seen.insert(*i) {
                        return false;
                    }
                }
            }
        }
        ordinary == steps
            && seen.len() == specialists.iter().filter(|s| !s.active).count()
            && self.tow_blocked.iter().all(|i| *i < specialists.len())
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecialistState {
    pub type_tag: String,
    pub active: bool,
    pub captured: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmergencyHqInputs {
    /// None denotes a verified absent template action, not an unknown catalog.
    pub action: Option<HqActionTerms>,
    pub area: BTreeSet<HexId>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HqActionTerms {
    pub level: u8,
    pub required_level: u8,
    pub cost: u16,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HqState {
    pub id: HqId,
    pub faction: FactionId,
    pub at: Option<HexId>,
    pub command_points: i32,
    pub max_cp: i32,
    pub motor_pool_branch: Option<(u8, u8)>,
    pub motor_pool_flag: bool,
    pub supply: u8,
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
    pub intel_positions: BTreeMap<FactionId, BTreeSet<HexId>>,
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

pub(crate) const COMBAT_STREAM: &str = "combat-splitmix64-v1";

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
pub struct PendingCardInput {
    /// Resolved card catalog entry and optional reward unit.
    pub card: BattleDeckCard,
    /// Resolved campaign document defaults for a not-yet-created reward unit.
    pub new_unit: Option<CardUnitRecord>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardUnitRecord {
    pub unit_type: String,
    pub name_brief: String,
    pub name_full: String,
    pub active_steps: u8,
    pub xp: u32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingCardBudget {
    pub deck_limit: usize,
    pub pending: Vec<PendingCardInput>,
    pub units: BTreeMap<UnitId, CardUnitRecord>,
    pub used_units_by_type: BTreeMap<String, Vec<UnitId>>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TheaterAssetState {
    pub type_tag: String,
    pub uses_total: Option<u32>,
    pub uses_turn: u32,
    pub to_use: u32,
    pub to_use_not_used: Option<u32>,
}
/// Card fields carried into this battle. Position is the deck map key (never
/// duplicated on the card). `recoup` is the selected type catalog's amount.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleDeckCard {
    pub card_type: uoc_domain::CardTypeTag,
    /// Effective catalog properties, distinct from the card type identifier.
    pub meta_type: String,
    pub persistent: bool,
    /// Resolved primary and optional complete secondary reward/asset pairs.
    pub reward: Option<AssetCardReward>,
    pub secondary_reward: Option<AssetCardReward>,
    pub unit: Option<UnitId>,
    pub used: bool,
    pub is_free: bool,
    pub recoup: i64,
}

pub use uoc_scenario::scenario_rasters::battle::AssetCardReward;

/// Resolved unit type and nationality rows, keyed by the battle's unit IDs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreUnitTerms {
    pub nationality: uoc_domain::NationalityCode,
    pub parent: Option<uoc_domain::NationalityCode>,
    pub equipment: Option<(String, std::num::NonZeroU32)>,
    pub max_steps: std::num::NonZeroU32,
    pub max_specialists: u32,
}

/// Current campaign front and effective constants, never supplied by an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreCatalog {
    pub front: String,
    pub standard_xp_loss: u16,
    pub elite_xp_loss: u16,
    pub units: BTreeMap<UnitId, StoreUnitTerms>,
    pub specialists: BTreeMap<String, (FactionId, uoc_domain::NationalityCode)>,
}

/// A row in the conference store schema (spec and equipment are exclusive).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreItem {
    Step,
    Equipment(String),
    Specialist(String),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreOffer {
    pub item: StoreItem,
    pub nationality: uoc_domain::NationalityCode,
    pub quantity: std::num::NonZeroU32,
    pub price: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConferenceInventory {
    pub store: Vec<StoreOffer>,
    pub elite_store: Option<Vec<StoreOffer>>,
}
/// Only participating fronts that declare the current conference belong here.
/// NoFront is the explicit source no-op, distinct from missing campaign input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BattleConferenceStores {
    NoFront,
    Active(BTreeMap<String, ConferenceInventory>),
}

/// Explicit battle-local input from the campaign, not a persistent campaign.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleCardBudget {
    pub deck: BTreeMap<uoc_domain::CardPosition, BattleDeckCard>,
    pub prestige: i64,
    /// Active player's phase-zero theater asset counters, in declaration order.
    pub player_assets: Vec<TheaterAssetState>,
    pub pending_rewards: Option<PendingCardBudget>,
    pub conference_stores: Option<BattleConferenceStores>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BattleResources {
    /// Private target identities never enter a viewer's goal description.
    pub(crate) kill_targets: BTreeMap<ObjectiveId, UnitId>,
    pub(crate) objective_prestige: BTreeMap<FactionId, i64>,
    pub(crate) goals: BTreeMap<ObjectiveId, BattleGoal>,
    pub(crate) surrendered_by: Option<FactionId>,
    pub(crate) command_bonus: BTreeMap<FactionId, i32>,
    pub(crate) specialist_reserves: BTreeMap<FactionId, Vec<String>>,
    /// Outcome for `turn_seq[0]`, independently of the phasing faction.
    pub outcome: Option<BattleOutcome>,
    pub(crate) orders: Orders,
    /// None for a standalone battle with no attached campaign deck.
    pub(crate) cards: Option<BattleCardBudget>,
    /// Stocks not represented by the attached phase-zero campaign budget.
    pub(crate) theater_assets: BTreeMap<FactionId, Vec<TheaterAssetState>>,
    /// Game.new starts without the artillery preparation flag.
    pub(crate) arty_prep: bool,
    pub scores: BTreeMap<String, i64>, // original keys include objectives, enemy_kia, casualties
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
    /// Immutable routing inputs shared across transactional snapshots.
    pub(crate) hub_routes: Option<Arc<crate::supply_search::HubRoutes>>,
    pub(crate) hq_network: Option<Arc<crate::supply_search::HqNetwork>>,
    pub(crate) emergency_hqs: BTreeMap<HqId, EmergencyHqInputs>,
    pub(crate) relief: Arc<BTreeMap<HexId, uoc_scenario::terrain_supply::TerrainRelief>>,
    pub(crate) recon_grid: Option<uoc_spatial::legacy_grid::LegacyGrid>,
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
    pub(crate) store_catalog: Option<Arc<StoreCatalog>>,
    pub(crate) assets_complete: bool,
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
            hub_routes: None,
            hq_network: None,
            emergency_hqs: Default::default(),
            relief: Default::default(),
            recon_grid: None,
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
            store_catalog: None,
            assets_complete: false,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BattleOutcome {
    Victory,
    Defeat,
    Surrender,
}

/// Effective branch levels after the host resolves HQMove's suppression roll.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HqMobility {
    pub moved: bool,
    pub destinations: BTreeSet<HexId>,
    pub enroute_land: BTreeSet<HexId>,
    pub suppressed_levels: BTreeMap<uoc_domain::ActionKind, u8>,
}

/// Trusted front-line search output. Target existence is checked live.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SabotageTargets {
    pub bridges: BTreeSet<HexEdge>,
    pub hubs: BTreeSet<HexId>,
}

/// Effective HQ catalog and pending offers supplied by the trusted scenario host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OrderInputs {
    pub specialist_limits: BTreeMap<UnitId, u16>,
    pub combat: Option<CombatMap>,
    pub mobility: BTreeMap<HqId, HqMobility>,
    pub sabotage: BTreeMap<FactionId, SabotageTargets>,
    /// Delay -> physical inventory. HQ rows have zero price.
    pub pools: BTreeMap<HqId, BTreeMap<u8, Vec<StoreOffer>>>,
    /// Resolved end-game capture flags, not current hex ownership.
    pub final_captures: BTreeMap<ObjectiveId, bool>,
    pub terms: BTreeMap<(HqId, uoc_domain::ActionKind), HqActionTerms>,
    pub motor_pool_mp: Option<u16>,
    pub oversupply: BTreeSet<HqId>,
    pub movement: BTreeMap<UnitId, u16>,
    pub mobile_armor: BTreeSet<UnitId>,
    /// CLR, DES and HIL only.
    pub elastic_terrain: BTreeSet<HexId>,
    /// Vector river types 1 and 2 only.
    pub rivers: BTreeSet<HexEdge>,
    pub enemy_zoc: BTreeMap<FactionId, BTreeSet<HexId>>,
    pub specializations: BTreeMap<(HqId, uoc_domain::ActionKind), u16>,
    pub upgrades: BTreeMap<HqId, std::collections::VecDeque<UpgradeOffer>>,
    pub arrivals: BTreeMap<UnitId, Arrival>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpgradeOffer {
    /// Effective costs indexed by current max CP, with catalog fallback resolved.
    pub cp_costs: BTreeMap<i32, u32>,
    /// Ordered by prior specializations, including the catalog default fallback.
    pub paid: Option<(uoc_domain::ActionKind, Vec<u32>)>,
    pub free: Option<uoc_domain::ActionKind>,
    pub prestige: Option<u32>,
}
/// Host resolves campaign renames, type and loss data before entering simulation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrival {
    pub unit: UnitState,
    pub positions: BTreeSet<HexId>,
    pub already_in_campaign: bool,
}
impl Arrival {
    /// For campaign veterans, populate the resolved counters and roster before bootstrap.
    pub fn from_record(
        record: &uoc_scenario::InitialUnit,
        positions: BTreeSet<HexId>,
        already_in_campaign: bool,
    ) -> Self {
        let mut unit = crate::bootstrap::initial_unit(record);
        unit.at = None;
        Self {
            unit,
            positions,
            already_in_campaign,
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Orders {
    /// Generated on the first weighted HQ outage. Reused for this battle.
    pub hq_salt: Option<u32>,
    pub branches:
        BTreeMap<HqId, BTreeMap<uoc_scenario::scenario_rasters::battle::HqBranch, HqBranchState>>,
    /// Full levels for suppressed action terms. Cleared on recovery or HQ reorganization.
    pub recovery_levels: BTreeMap<HqId, BTreeMap<uoc_domain::ActionKind, u8>>,
    pub disbanded: BTreeMap<HqId, u32>,
    pub inputs: Option<Arc<OrderInputs>>,
    pub defenses: BTreeMap<UnitId, uoc_domain::ActionKind>,
    pub dumps: BTreeSet<UnitId>,
    pub entrenched: BTreeSet<UnitId>,
    pub repairing: BTreeSet<HexEdge>,
    pub new_campaign_units: BTreeSet<UnitId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HqBranchState {
    pub level: u8,
    pub full: u8,
    pub actions: BTreeSet<uoc_domain::ActionKind>,
}

/// Opt-in original rules. Edges are the complete directed combat topology.
/// A missing cover rating is unknown. An omitted coastal hex is inland.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CombatMap {
    pub topology: uoc_spatial::topology::CsrTopology,
    pub cover: BTreeMap<HexId, u8>,
    pub coast: BTreeSet<HexId>,
    pub roads: BTreeSet<HexEdge>,
    pub blocked: BTreeSet<HexEdge>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalStatus {
    Pending,
    Holding { since: u32 },
    Achieved,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleGoal {
    pub primary: bool,
    pub rule: uoc_scenario::scenario_rasters::battle::ObjectiveRule,
    pub status: GoalStatus,
}
