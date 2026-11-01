use crate::{HexId, HqId, UnitId};

/// Domain facts produced by a committed transition. Events are NOT state patches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DomainEvent {
    UnitMoved { unit: UnitId, to: HexId },
    CombatOccurred { attacker: UnitId, defender: UnitId },
    HqChanged { hq: HqId },
    TurnBoundary,
    SupplyInvalidated,
    VisibilityInvalidated,
}
