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
    /// A single truck was returned to this faction's availability queue.
    TruckReorganized {
        faction: FactionId,
        available_turn: u64,
    },
    VisibilityInvalidated,
}
