//! Source-informed action catalog. Generated from docs/action_inventory.csv.
//! Field TYPES are an API design choice, not a claim about the legacy serialization.
//! Unimplemented actions MUST fail explicitly in the simulation.
use crate::action_catalog::{ActionKind, ActionPhaseFamily, ActionSpec};
use crate::action_payloads::*;
use crate::{HexId, HqId, UnitId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhaseKind {
    Deployment,
    AwaitingTurnStart,
    Playing,
    Completed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionActor {
    Human(crate::FactionId),
    Ai(crate::FactionId),
    System,
}

/// The caller supplies only an intent; trusted runtime binds authenticated actor.
/// ```compile_fail
/// use uoc_domain::{ActionIntent,ActionActor,GameAction};
/// let forbidden = ActionIntent { expected_revision:0, actor:ActionActor::System,action:GameAction::EndTurn };
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionIntent {
    expected_revision: u64,
    action: GameAction,
}
impl ActionIntent {
    pub fn new(expected_revision: u64, action: GameAction) -> Self {
        Self {
            expected_revision,
            action,
        }
    }
    pub fn expected_revision(&self) -> u64 {
        self.expected_revision
    }
    pub fn action(&self) -> &GameAction {
        &self.action
    }
    pub fn into_action(self) -> GameAction {
        self.action
    }
}

/// One variant per confirmed source method (63).
/// This is a command schema, NOT implemented game rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameAction {
    DeploymentStart,
    DeploymentEnd,
    StoreDeployUnit {
        unit_id: UnitId,
        fp_identifier: ForcePoolIdentifier,
    },
    EliteStoreDeployUnit {
        unit_id: UnitId,
        fp_identifier: ForcePoolIdentifier,
    },
    StartTurn {
        complete: bool,
    },
    EndTurn,
    EndGame,
    Surrender,
    DebugEndGame {
        objectives: DebugObjectivesUnresolved,
    },
    Move {
        unit_id: UnitId,
        route: Vec<HexId>,
    },
    Combat {
        att_id: UnitId,
        dfe_id: UnitId,
    },
    DeployTruck {
        uv: HexId,
    },
    ReorganizeTruck {
        uv: HexId,
    },
    SetTrucks {
        trucks: Vec<TruckAllocation>,
    },
    EnrouteUnit {
        unit_id: UnitId,
        uv: HexId,
    },
    EnrouteHq {
        hq_id: HqId,
        uv: HexId,
    },
    HqMove {
        hq_id: HqId,
        uv: HexId,
    },
    HqReorganize {
        hq_id: HqId,
    },
    HqUpgrade {
        hq_id: HqId,
        desc: UpgradeDescription,
    },
    BridgeRepair {
        hq_id: HqId,
        uvt: LegacyUvt,
    },
    BridgeDestroy {
        hq_id: HqId,
        uvt: LegacyUvt,
    },
    BridgeCreate {
        hq_id: HqId,
        uvt: LegacyUvt,
    },
    RiverCrossing {
        hq_id: HqId,
        unit_id: UnitId,
        uv: HexId,
    },
    AssaultCrossing {
        hq_id: HqId,
        att_id: UnitId,
        dfe_id: UnitId,
    },
    Entrench {
        hq_id: HqId,
        unit_id: UnitId,
    },
    EmergencySupply {
        hq_id: HqId,
        unit_id: UnitId,
    },
    MotorPool {
        hq_id: HqId,
        unit_id: UnitId,
    },
    SupplyDump {
        hq_id: HqId,
        unit_id: UnitId,
    },
    Pindown {
        hq_id: HqId,
        att_id: UnitId,
        dfe_id: UnitId,
    },
    SetPieceAttack {
        hq_id: HqId,
        att_id: UnitId,
        dfe_id: UnitId,
    },
    SuppressiveFire {
        hq_id: HqId,
        att_id: UnitId,
        dfe_id: UnitId,
    },
    NoRetreat {
        hq_id: HqId,
        unit_id: UnitId,
    },
    Rearguard {
        hq_id: HqId,
        unit_id: UnitId,
    },
    ElasticDefense {
        hq_id: HqId,
        unit_id: UnitId,
    },
    ReconInForce {
        hq_id: HqId,
        unit_id: UnitId,
        uv: HexId,
    },
    Deploy {
        hq_id: HqId,
        unit_id: UnitId,
        fp_identifier: ForcePoolIdentifier,
    },
    Reorg {
        hq_id: HqId,
        unit_id: UnitId,
        fp_identifier: ForcePoolIdentifier,
    },
    Transfer {
        hq_id: HqId,
        from_unit_id: UnitId,
        to_unit_id: UnitId,
        fp_identifier: ForcePoolIdentifier,
    },
    SecurityUnit {
        hq_id: HqId,
        nationality: NationalityCode,
        uv: HexId,
        steps: i32,
        name_brief: String,
        name_full: String,
    },
    AirAttack {
        dfe_id: UnitId,
    },
    SaturationStrike {
        dfe_id: UnitId,
    },
    FlyingArtillery {
        dfe_id: UnitId,
    },
    PrecisionBombing {
        uv: Option<HexId>,
        uvt: Option<LegacyUvt>,
    },
    NavalBombardment {
        dfe_id: UnitId,
    },
    AirSupply {
        unit_id: UnitId,
    },
    LongRangeRecon {
        uv: HexId,
    },
    NavalLanding {
        unit_id: UnitId,
        uv: HexId,
    },
    NavalAssault {
        att_id: UnitId,
        dfe_id: UnitId,
    },
    ParaDrop {
        unit_id: UnitId,
        uv: HexId,
    },
    RecoupCard {
        position: CardPosition,
    },
    ChangeCardPosition {
        from_position: CardPosition,
        to_position: CardPosition,
    },
    AddPendingCard {
        position: CardPosition,
        card_type: CardTypeTag,
        unit_id: Option<UnitId>,
    },
    PlayCard {
        position: CardPosition,
    },
    CardTruck {
        position: CardPosition,
        hq_id: HqId,
    },
    CardPowerHq {
        position: CardPosition,
        hq_id: HqId,
    },
    CardEliteStore {
        position: CardPosition,
    },
    CardEspionage {
        position: CardPosition,
    },
    CardArtyPrep {
        position: CardPosition,
    },
    CardSabotage {
        position: CardPosition,
        uv: Option<HexId>,
        uvt: Option<LegacyUvt>,
    },
    TacticalNavalLanding {
        position: CardPosition,
        uv: HexId,
    },
    TacticalNavalAssault {
        position: CardPosition,
        dfe_id: UnitId,
    },
    TacticalNavalInFog {
        position: CardPosition,
        uv: HexId,
    },
    TacticalParaDrop {
        position: CardPosition,
        uv: HexId,
    },
}

impl GameAction {
    pub fn kind(&self) -> ActionKind {
        match self {
            Self::DeploymentStart => ActionKind::DeploymentStart,
            Self::DeploymentEnd => ActionKind::DeploymentEnd,
            Self::StoreDeployUnit { .. } => ActionKind::StoreDeployUnit,
            Self::EliteStoreDeployUnit { .. } => ActionKind::EliteStoreDeployUnit,
            Self::StartTurn { .. } => ActionKind::StartTurn,
            Self::EndTurn => ActionKind::EndTurn,
            Self::EndGame => ActionKind::EndGame,
            Self::Surrender => ActionKind::Surrender,
            Self::DebugEndGame { .. } => ActionKind::DebugEndGame,
            Self::Move { .. } => ActionKind::Move,
            Self::Combat { .. } => ActionKind::Combat,
            Self::DeployTruck { .. } => ActionKind::DeployTruck,
            Self::ReorganizeTruck { .. } => ActionKind::ReorganizeTruck,
            Self::SetTrucks { .. } => ActionKind::SetTrucks,
            Self::EnrouteUnit { .. } => ActionKind::EnrouteUnit,
            Self::EnrouteHq { .. } => ActionKind::EnrouteHq,
            Self::HqMove { .. } => ActionKind::HqMove,
            Self::HqReorganize { .. } => ActionKind::HqReorganize,
            Self::HqUpgrade { .. } => ActionKind::HqUpgrade,
            Self::BridgeRepair { .. } => ActionKind::BridgeRepair,
            Self::BridgeDestroy { .. } => ActionKind::BridgeDestroy,
            Self::BridgeCreate { .. } => ActionKind::BridgeCreate,
            Self::RiverCrossing { .. } => ActionKind::RiverCrossing,
            Self::AssaultCrossing { .. } => ActionKind::AssaultCrossing,
            Self::Entrench { .. } => ActionKind::Entrench,
            Self::EmergencySupply { .. } => ActionKind::EmergencySupply,
            Self::MotorPool { .. } => ActionKind::MotorPool,
            Self::SupplyDump { .. } => ActionKind::SupplyDump,
            Self::Pindown { .. } => ActionKind::Pindown,
            Self::SetPieceAttack { .. } => ActionKind::SetPieceAttack,
            Self::SuppressiveFire { .. } => ActionKind::SuppressiveFire,
            Self::NoRetreat { .. } => ActionKind::NoRetreat,
            Self::Rearguard { .. } => ActionKind::Rearguard,
            Self::ElasticDefense { .. } => ActionKind::ElasticDefense,
            Self::ReconInForce { .. } => ActionKind::ReconInForce,
            Self::Deploy { .. } => ActionKind::Deploy,
            Self::Reorg { .. } => ActionKind::Reorg,
            Self::Transfer { .. } => ActionKind::Transfer,
            Self::SecurityUnit { .. } => ActionKind::SecurityUnit,
            Self::AirAttack { .. } => ActionKind::AirAttack,
            Self::SaturationStrike { .. } => ActionKind::SaturationStrike,
            Self::FlyingArtillery { .. } => ActionKind::FlyingArtillery,
            Self::PrecisionBombing { .. } => ActionKind::PrecisionBombing,
            Self::NavalBombardment { .. } => ActionKind::NavalBombardment,
            Self::AirSupply { .. } => ActionKind::AirSupply,
            Self::LongRangeRecon { .. } => ActionKind::LongRangeRecon,
            Self::NavalLanding { .. } => ActionKind::NavalLanding,
            Self::NavalAssault { .. } => ActionKind::NavalAssault,
            Self::ParaDrop { .. } => ActionKind::ParaDrop,
            Self::RecoupCard { .. } => ActionKind::RecoupCard,
            Self::ChangeCardPosition { .. } => ActionKind::ChangeCardPosition,
            Self::AddPendingCard { .. } => ActionKind::AddPendingCard,
            Self::PlayCard { .. } => ActionKind::PlayCard,
            Self::CardTruck { .. } => ActionKind::CardTruck,
            Self::CardPowerHq { .. } => ActionKind::CardPowerHq,
            Self::CardEliteStore { .. } => ActionKind::CardEliteStore,
            Self::CardEspionage { .. } => ActionKind::CardEspionage,
            Self::CardArtyPrep { .. } => ActionKind::CardArtyPrep,
            Self::CardSabotage { .. } => ActionKind::CardSabotage,
            Self::TacticalNavalLanding { .. } => ActionKind::TacticalNavalLanding,
            Self::TacticalNavalAssault { .. } => ActionKind::TacticalNavalAssault,
            Self::TacticalNavalInFog { .. } => ActionKind::TacticalNavalInFog,
            Self::TacticalParaDrop { .. } => ActionKind::TacticalParaDrop,
        }
    }
    pub fn spec(&self) -> &'static ActionSpec {
        self.kind().spec()
    }
    pub fn allowed_phase_family(&self) -> ActionPhaseFamily {
        self.spec().phase
    }
}
