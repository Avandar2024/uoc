use crate::{FactionId, HexId, HqId, UnitId};

/// Domain facts produced by a committed transition. Events are NOT state patches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DomainEvent {
    VisibilityChanged {
        faction: FactionId,
    },
    UnitMoved {
        unit: UnitId,
        to: HexId,
    },
    CombatOccurred {
        attacker: UnitId,
        defender: UnitId,
    },
    TrucksChanged {
        faction: FactionId,
    },
    UnitSupplied {
        unit: UnitId,
    },
    UnitMotorPoolChanged {
        unit: UnitId,
    },
    HqChanged {
        hq: HqId,
    },
    TurnBoundary,
    CardDeckChanged,
    TheaterAssetReward {
        asset: String,
        number: u32,
        total_uses: bool,
    },
    PrestigeChanged,
    SupplyInvalidated,
    /// First increased return slot, before any same-command deployment debit.
    TruckReorganized {
        trucks: u32,
        faction: FactionId,
        available_turn: u64,
    },
    VisibilityInvalidated,
}
