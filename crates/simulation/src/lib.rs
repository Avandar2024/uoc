#![forbid(unsafe_code)]
//! The ONLY authoritative mutable state crate. There is no public state-mutation API.
mod balance;
mod bootstrap;
mod checkpoint;
mod local_battle;
pub use local_battle::{BoardTerrain, LocalBattle, LocalBattleError};
pub mod error;
mod observation;
mod rules;
mod session;
mod state;
mod supply_search;
mod transition;
pub use error::{ObservationError, RuleRejection, SimulationError, SimulationResult, ViewResult};
pub use state::{
    Arrival, AssetCardReward, BattleCardBudget, BattleConferenceStores, BattleDeckCard, BattleGoal,
    BattleOutcome, BattleResources, CardUnitRecord, CombatMap, ConferenceInventory,
    DeterministicRandomState, EmergencyHqInputs, FactionState, GameState, GoalStatus,
    HqActionTerms, HqMobility, HqState, ObjectiveState, OrderInputs, PendingCardBudget,
    PendingCardInput, PrepositionedAssetState, RecoveryLoss, RecoveryQueue, SabotageTargets,
    SpecialistState, StoreCatalog, StoreItem, StoreOffer, StoreUnitTerms, StragglersState,
    SupplyHubState, SupplySourceState, TheaterAssetState, TurnState, UnitState, UpgradeOffer,
    WeatherKind, WeatherState,
};
pub use transition::{StateDelta, Transition};

pub use balance::balance_identity;
pub use checkpoint::{CommittedCheckpoint, ReplayOrigin};
pub use session::{
    CampaignExit, CampaignSource, InitialSupplyCondition, IssuedCommand, PlayerSeat,
    SimulationSession, SpecialistIndex,
};

#[cfg(test)]
mod card_action_tests;
#[cfg(test)]
mod error_tests;
#[cfg(test)]
mod legacy_terrain_search_tests;
#[cfg(test)]
mod test_support;

#[cfg(test)]
mod order_tests;
#[cfg(test)]
mod store_action_tests;
