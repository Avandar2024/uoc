//! Traversal and search interfaces ONLY. No algorithm or cost formula yet.
pub use crate::error::RoutingError;
use crate::{HexMap, topology::CsrTopology};
use uoc_domain::{FactionId, HexEdge, HexId};
use uoc_numerics::scalar::{EdgePassability, RouteLabel};

/// Policy can incorporate weather, road/rail, bridges, ownership and hidden-information policy.
/// Only the caller's supplied *view* may be used; the routing layer has no GameState authority.
pub trait EdgeCostPolicy {
    fn step_cost(&self, from: HexId, to: HexId, edge: HexEdge) -> EdgePassability;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RouteRequest {
    pub start: HexId,
    pub goal: HexId,
    pub faction: FactionId,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteResult {
    pub hexes: Vec<HexId>,
    pub final_label: RouteLabel,
}

/// A solver must explicitly resolve label ordering and special movement-cost semantics.
pub trait RouteSolver {
    fn find_route(
        &self,
        map: &HexMap,
        graph: &CsrTopology,
        request: RouteRequest,
        costs: &dyn EdgeCostPolicy,
    ) -> Result<Option<RouteResult>, RoutingError>;
}
