//! Legacy boundary payloads; never assume the wire representation is identical.
use crate::{HexId, ObjectiveId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CardPosition(pub usize);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForcePoolIdentifier(pub String);
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpgradeDescription(pub String);
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NationalityCode(pub String);
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardTypeTag(pub String);

/// SetTrucks supplies signed deltas, not unsigned counts: negatives withdraw trucks.
/// Legacy input uses `(uv, n)` pairs. `uv` must be mapped to a stable HexId by the gateway.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TruckAllocation {
    pub hex: HexId,
    pub change: i32,
}

/// The legacy `uvt` address (u,v,t) identifies a directed hexside feature.
/// `t` orientation semantics remain UNVERIFIED. Keep it distinct from unordered HexEdge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegacyUvt {
    pub u: i32,
    pub v: i32,
    pub t: i32,
}

/// Debug objective payload: the source only confirms an opaque `objectives` argument.
/// No public constructor until the original schema is audited. Debug actions are not
/// available through a normal PlayerSeat, regardless of the payload type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugObjectivesUnresolved {
    _private: (),
}

/// Mapping of legacy Python `uv` coordinates to HexId belongs in scenario import.
/// Explicit helper for evidence tracking only, not a live converter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegacyUv {
    pub u: i32,
    pub v: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyObjectiveReference {
    pub id: ObjectiveId,
}
