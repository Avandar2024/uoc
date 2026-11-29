//! Integer-scaled costs and scores for reproducible rule evaluation.
//! Original game uses special movement markers such as 'A'; mapping is NOT verified.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MovementPoints(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Disruption(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeCharge {
    pub movement: MovementPoints,
    pub disruption: Disruption,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgePassability {
    Blocked,
    Cost(EdgeCharge),
    /// Legacy special markers must be mapped only after validating semantics.
    UnresolvedSpecialRule,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EvaluationScore(pub i64);

/// IMPORTANT: no implicit ordering for multi-criterion route labels.
/// Never quietly compare (movement, disruption) lexicographically until verified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RouteLabel {
    pub movement: MovementPoints,
    pub disruption: Disruption,
    pub length: u32,
}
