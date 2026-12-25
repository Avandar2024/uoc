//! Project journal v1. Explicit method tags, independent of enum order.
use super::*;
use crate::{JOURNAL_FORMAT_VERSION, JournalMeta, chain_hash};
use serde::{Deserialize, Serialize};
use uoc_domain::*;
use uoc_simulation::SimulationSession;

const LIMIT: u64 = 4 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u32,
    expected: u64,
    revision: u64,
    actor: Seat,
    action: Action,
    rng: Vec<(String, Vec<u8>, String, Vec<u8>)>,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Seat {
    Human(u32),
    Ai(u32),
}

trait Field: Sized {
    type Stored;
    fn save(self) -> Self::Stored;
    fn load(raw: Self::Stored) -> PersistenceResult<Self>;
}
macro_rules! scalar {
    ($($ty:ty),*)=>{$(impl Field for $ty {
        type Stored=Self;
        fn save(self)->Self {self}
        fn load(raw:Self)->PersistenceResult<Self>{Ok(raw)}
    })*}
}
scalar!(bool, i32, String);
macro_rules! wrapper {
    ($($ty:ident:$wire:ty),*)=>{$(impl Field for $ty {
        type Stored=$wire;
        fn save(self)->Self::Stored {self.0}
        fn load(raw:Self::Stored)->PersistenceResult<Self>{Ok(Self(raw))}
    })*}
}
wrapper!(UnitId:u32,HexId:u32,HqId:u32,ForcePoolIdentifier:String,UpgradeDescription:String,NationalityCode:String,CardTypeTag:String);
impl Field for CardPosition {
    type Stored = u64;
    fn save(self) -> u64 {
        self.0 as u64
    }
    fn load(raw: u64) -> PersistenceResult<Self> {
        Ok(Self(
            usize::try_from(raw).map_err(|_| PersistenceError::InvalidFormat)?,
        ))
    }
}
impl Field for LegacyUvt {
    type Stored = (i32, i32, i32);
    fn save(self) -> Self::Stored {
        (self.u, self.v, self.t)
    }
    fn load((u, v, t): Self::Stored) -> PersistenceResult<Self> {
        Ok(Self { u, v, t })
    }
}
impl Field for TruckAllocation {
    type Stored = (u32, i32);
    fn save(self) -> Self::Stored {
        (self.hex.0, self.change)
    }
    fn load((hex, change): Self::Stored) -> PersistenceResult<Self> {
        Ok(Self {
            hex: HexId(hex),
            change,
        })
    }
}
impl<T: Field> Field for Option<T> {
    type Stored = Option<T::Stored>;
    fn save(self) -> Self::Stored {
        self.map(T::save)
    }
    fn load(raw: Self::Stored) -> PersistenceResult<Self> {
        raw.map(T::load).transpose()
    }
}
impl<T: Field> Field for Vec<T> {
    type Stored = Vec<T::Stored>;
    fn save(self) -> Self::Stored {
        self.into_iter().map(T::save).collect()
    }
    fn load(raw: Self::Stored) -> PersistenceResult<Self> {
        raw.into_iter().map(T::load).collect()
    }
}

macro_rules! actions {
    ($($tag:literal => $kind:ident $({$($field:ident:$ty:ty),*})?),* $(,)?)=>{
        #[derive(Serialize,Deserialize)]
        #[serde(deny_unknown_fields)]
        enum Action {
            $(#[serde(rename=$tag)] $kind $({$($field:<$ty as Field>::Stored),*})?),*
        }
        impl Action {
            fn from_committed(action:GameAction)->PersistenceResult<Self>{
                match action {
                    $(GameAction::$kind $({$($field),*})? => Ok(Self::$kind $({$($field:$field.save()),*})?)),*,
                    GameAction::DebugEndGame{..} => Err(PersistenceError::NotImplemented("unresolved debug objectives")),
                }
            }
            fn decode(self)->PersistenceResult<GameAction>{
                Ok(match self {
                    $(Self::$kind $({$($field),*})? => GameAction::$kind $({$($field:<$ty as Field>::load($field)?),*})?),*
                })
            }
        }
    }
}
actions! {
    "deployment_start" => DeploymentStart,
    "deployment_end" => DeploymentEnd,
    "deployment_store_deploy_to_unit" => StoreDeployUnit { unit_id: UnitId, fp_identifier: ForcePoolIdentifier },
    "action_elite_store_deploy_to_unit" => EliteStoreDeployUnit { unit_id: UnitId, fp_identifier: ForcePoolIdentifier },
    "action_start_turn" => StartTurn { complete: bool },
    "action_end_turn" => EndTurn,
    "action_end_game" => EndGame,
    "action_surrender_game" => Surrender,
    "action_move" => Move { unit_id: UnitId, route: Vec<HexId> },
    "action_combat" => Combat { att_id: UnitId, dfe_id: UnitId },
    "action_deploy_truck" => DeployTruck { uv: HexId },
    "action_reorg_truck" => ReorganizeTruck { uv: HexId },
    "action_set_trucks" => SetTrucks { trucks: Vec<TruckAllocation> },
    "action_enroute_unit" => EnrouteUnit { unit_id: UnitId, uv: HexId },
    "action_enroute_hq" => EnrouteHq { hq_id: HqId, uv: HexId },
    "action_hq_move" => HqMove { hq_id: HqId, uv: HexId },
    "action_hq_reorg" => HqReorganize { hq_id: HqId },
    "action_hq_upgrade" => HqUpgrade { hq_id: HqId, desc: UpgradeDescription },
    "action_bridge_repair" => BridgeRepair { hq_id: HqId, uvt: LegacyUvt },
    "action_bridge_destroy" => BridgeDestroy { hq_id: HqId, uvt: LegacyUvt },
    "action_bridge_create" => BridgeCreate { hq_id: HqId, uvt: LegacyUvt },
    "action_river_crossing" => RiverCrossing { hq_id: HqId, unit_id: UnitId, uv: HexId },
    "action_assault_crossing" => AssaultCrossing { hq_id: HqId, att_id: UnitId, dfe_id: UnitId },
    "action_entrenchment" => Entrench { hq_id: HqId, unit_id: UnitId },
    "action_supply_emergency" => EmergencySupply { hq_id: HqId, unit_id: UnitId },
    "action_motor_pool" => MotorPool { hq_id: HqId, unit_id: UnitId },
    "action_supply_dump" => SupplyDump { hq_id: HqId, unit_id: UnitId },
    "action_pindown" => Pindown { hq_id: HqId, att_id: UnitId, dfe_id: UnitId },
    "action_set_piece_attack" => SetPieceAttack { hq_id: HqId, att_id: UnitId, dfe_id: UnitId },
    "action_suppressive_fire" => SuppressiveFire { hq_id: HqId, att_id: UnitId, dfe_id: UnitId },
    "action_no_retreat" => NoRetreat { hq_id: HqId, unit_id: UnitId },
    "action_rearguard" => Rearguard { hq_id: HqId, unit_id: UnitId },
    "action_elastic_defense" => ElasticDefense { hq_id: HqId, unit_id: UnitId },
    "action_recon_in_force" => ReconInForce { hq_id: HqId, unit_id: UnitId, uv: HexId },
    "action_deploy" => Deploy { hq_id: HqId, unit_id: UnitId, fp_identifier: ForcePoolIdentifier },
    "action_reorg" => Reorg { hq_id: HqId, unit_id: UnitId, fp_identifier: ForcePoolIdentifier },
    "action_transfer" => Transfer { hq_id: HqId, from_unit_id: UnitId, to_unit_id: UnitId, fp_identifier: ForcePoolIdentifier },
    "action_security_unit" => SecurityUnit { hq_id: HqId, nationality: NationalityCode, uv: HexId, steps: i32, name_brief: String, name_full: String },
    "action_air_attack" => AirAttack { dfe_id: UnitId },
    "action_saturation_strike" => SaturationStrike { dfe_id: UnitId },
    "action_flying_artillery" => FlyingArtillery { dfe_id: UnitId },
    "action_precision_bombing" => PrecisionBombing { uv: Option<HexId>, uvt: Option<LegacyUvt> },
    "action_naval_bombardment" => NavalBombardment { dfe_id: UnitId },
    "action_air_supply" => AirSupply { unit_id: UnitId },
    "action_long_range_recon" => LongRangeRecon { uv: HexId },
    "action_naval_landing" => NavalLanding { unit_id: UnitId, uv: HexId },
    "action_naval_assault" => NavalAssault { att_id: UnitId, dfe_id: UnitId },
    "action_para_drop" => ParaDrop { unit_id: UnitId, uv: HexId },
    "action_recoup_card" => RecoupCard { position: CardPosition },
    "action_change_card_position" => ChangeCardPosition { from_position: CardPosition, to_position: CardPosition },
    "action_add_pending_card" => AddPendingCard { position: CardPosition, card_type: CardTypeTag, unit_id: Option<UnitId> },
    "action_play_card" => PlayCard { position: CardPosition },
    "action_card_truck" => CardTruck { position: CardPosition, hq_id: HqId },
    "action_power_hq" => CardPowerHq { position: CardPosition, hq_id: HqId },
    "action_card_elite_store" => CardEliteStore { position: CardPosition },
    "action_card_espionage" => CardEspionage { position: CardPosition },
    "action_card_arty_prep" => CardArtyPrep { position: CardPosition },
    "action_card_sabotage" => CardSabotage { position: CardPosition, uv: Option<HexId>, uvt: Option<LegacyUvt> },
    "action_tactical_naval_landing" => TacticalNavalLanding { position: CardPosition, uv: HexId },
    "action_tactical_naval_assault" => TacticalNavalAssault { position: CardPosition, dfe_id: UnitId },
    "action_tactical_naval_in_fow" => TacticalNavalInFog { position: CardPosition, uv: HexId },
    "action_tactical_para_drop" => TacticalParaDrop { position: CardPosition, uv: HexId },
}

struct Limited(Vec<u8>);
impl std::io::Write for Limited {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > LIMIT as usize - self.0.len() {
            return Err(std::io::Error::other("journal entry exceeds limit"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
impl JournalCodec for CborActionCodec {
    fn encode_transition(
        &self,
        transition: &Transition,
        previous_digest: Digest,
    ) -> PersistenceResult<EncodedJournalEntry> {
        let command = transition.command();
        let expected = command.expected_revision();
        let revision = transition.delta().after_revision();
        if transition.delta().before_revision() != expected
            || expected.checked_add(1) != Some(revision)
        {
            return Err(PersistenceError::JournalSequence { revision });
        }
        let actor = match command.actor() {
            ActionActor::Human(id) => Seat::Human(id.0),
            ActionActor::Ai(id) => Seat::Ai(id.0),
            ActionActor::System => return Err(PersistenceError::NotImplemented("system dispatch")),
        };
        let record = Record {
            version: JOURNAL_FORMAT_VERSION,
            expected,
            revision,
            actor,
            action: Action::from_committed(command.action().clone())?,
            rng: transition
                .rng_changes()
                .map(|(a, b)| {
                    (
                        a.algorithm_tag.clone(),
                        a.state_bytes.clone(),
                        b.algorithm_tag.clone(),
                        b.state_bytes.clone(),
                    )
                })
                .collect(),
        };
        let mut out = Limited(Vec::new());
        ciborium::into_writer(&record, &mut out)
            .map_err(|_| PersistenceError::SizeLimit { limit_bytes: LIMIT })?;
        let digest = chain_hash(previous_digest, revision, &out.0);
        Ok(EncodedJournalEntry {
            meta: JournalMeta {
                expected_revision: expected,
                committed_revision: revision,
                format_version: record.version,
                previous_digest: previous_digest.0,
                record_digest: digest.0,
            },
            encoded_action: out.0,
        })
    }
}

impl CborActionCodec {
    /// Takes ownership of an independently reconstructed, trusted anchor.
    /// On failure no partially advanced session escapes. Callers must verify
    /// scenario/ruleset provenance before replay and the final state separately.
    pub fn replay_tail(
        &self,
        mut session: SimulationSession,
        mut head: Digest,
        entries: &[EncodedJournalEntry],
        expected_revision: u64,
        expected_digest: Digest,
    ) -> PersistenceResult<SimulationSession> {
        for entry in entries {
            let m = entry.metadata();
            let revision = m.committed_revision;
            if entry.encoded_action.len() as u64 > LIMIT {
                return Err(PersistenceError::SizeLimit { limit_bytes: LIMIT });
            }
            if m.format_version != JOURNAL_FORMAT_VERSION {
                return Err(PersistenceError::UnsupportedVersion {
                    kind: "journal",
                    found: m.format_version,
                    current: JOURNAL_FORMAT_VERSION,
                });
            }
            if m.expected_revision != session.revision()
                || session.revision().checked_add(1) != Some(revision)
            {
                return Err(PersistenceError::JournalSequence { revision });
            }
            let digest = chain_hash(head, revision, &entry.encoded_action);
            if m.previous_digest != head.0 || digest.0 != m.record_digest {
                return Err(PersistenceError::IntegrityMismatch);
            }
            let mut input = entry.encoded_action.as_slice();
            let record: Record =
                ciborium::from_reader(&mut input).map_err(|_| PersistenceError::InvalidFormat)?;
            if !input.is_empty()
                || record.version != m.format_version
                || record.expected != m.expected_revision
                || record.revision != revision
            {
                return Err(PersistenceError::InvalidFormat);
            }
            let intent = ActionIntent::new(record.expected, record.action.decode()?);
            let transition = match record.actor {
                Seat::Human(f) => session.player_seat(FactionId(f)).submit(intent),
                Seat::Ai(f) => session.ai_seat(FactionId(f)).submit(intent),
            }
            .map_err(|_| PersistenceError::ReplayDivergence { revision })?;
            // Byte comparison checks every actual RNG change, including order.
            if &self.encode_transition(&transition, head)? != entry
                || session.revision() != revision
            {
                return Err(PersistenceError::ReplayDivergence { revision });
            }
            head = digest;
        }
        if head != expected_digest || session.revision() != expected_revision {
            return Err(PersistenceError::IntegrityMismatch);
        }
        Ok(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_tag_and_payload_roundtrips() -> PersistenceResult<()> {
        let mut tag = Vec::new();
        ciborium::into_writer(&Action::Surrender, &mut tag).expect("unit tag");
        assert_eq!(tag, b"uaction_surrender_game");
        for a in [
            GameAction::Move {
                unit_id: UnitId(7),
                route: vec![HexId(5), HexId(2)],
            },
            GameAction::SetTrucks {
                trucks: vec![TruckAllocation {
                    hex: HexId(2),
                    change: -3,
                }],
            },
            GameAction::CardSabotage {
                position: CardPosition(1),
                uv: None,
                uvt: Some(LegacyUvt { u: 3, v: -1, t: 0 }),
            },
        ] {
            let mut data = Vec::new();
            ciborium::into_writer(&Action::from_committed(a.clone())?, &mut data).expect("encode");
            let decoded: Action = ciborium::from_reader(data.as_slice()).expect("decode");
            assert_eq!(decoded.decode()?, a);
        }
        Ok(())
    }
    #[test]
    fn replay_requires_complete_untampered_chain() -> PersistenceResult<()> {
        let scenario = uoc_scenario::fixtures::synthetic_duel();
        let fresh = || SimulationSession::from_scenario(&scenario);
        let mut session = fresh()?;
        let t = session
            .player_seat(FactionId(1))
            .submit(ActionIntent::new(0, GameAction::Surrender))?;
        let mut e = CborActionCodec.encode_transition(&t, Digest::ZERO)?;
        let end = Digest(e.meta.record_digest);
        let restored = CborActionCodec.replay_tail(
            fresh()?,
            Digest::ZERO,
            std::slice::from_ref(&e),
            1,
            end,
        )?;
        assert_eq!(restored.active_phase(), session.active_phase());
        assert_eq!(restored.battle_result(), session.battle_result());
        assert!(
            CborActionCodec
                .replay_tail(fresh()?, Digest::ZERO, &[], 1, end)
                .is_err()
        );
        e.encoded_action.push(0);
        assert!(
            CborActionCodec
                .replay_tail(fresh()?, Digest::ZERO, &[e], 1, end)
                .is_err()
        );
        Ok(())
    }
}
