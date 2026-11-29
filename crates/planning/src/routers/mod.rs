//! Dedicated path-search interfaces, no `petgraph` dependency.
//! Legacy algorithms: unit_move, unit_move_clear, unit_move_reverse,
//! unit_type_move and routers.calculate_route_2. Return results with explicit
//! uncertainty; never assume an unseen hex is empty.
use crate::error::{PlanningError, PlanningResult};
use uoc_domain::{HexId, UnitId};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoutePurpose {
    UnitMove,
    ClearRoute,
    ReverseDistance,
    UnitTypeDistance,
    SupplyAccess,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObstaclePolicy {
    VisibleOnly,
    HypotheticalCleared,
    UnknownAsBlocked,
}
#[derive(Clone, Debug)]
pub struct RouteRequest {
    pub unit: Option<UnitId>,
    pub from: HexId,
    pub destination: HexId,
    pub purpose: RoutePurpose,
    pub obstacles: ObstaclePolicy,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteCertainty {
    VerifiedKnown,
    PotentiallyBlocked,
}
#[derive(Clone, Debug)]
pub struct RouteCandidate {
    pub hexes: Vec<HexId>,
    pub certainty: RouteCertainty,
    /// Scores and special movement markers are not comparable without verified rules.
    pub cost: Option<uoc_numerics::scalar::RouteLabel>,
}
pub trait AiRouteService: Send + Sync {
    fn route(
        &self,
        observed: &uoc_observation::PlayerObservation,
        request: &RouteRequest,
    ) -> PlanningResult<Option<RouteCandidate>>;
}
pub struct NoRouteEngine;
impl AiRouteService for NoRouteEngine {
    fn route(
        &self,
        _obs: &uoc_observation::PlayerObservation,
        _req: &RouteRequest,
    ) -> PlanningResult<Option<RouteCandidate>> {
        Err(PlanningError::NotImplemented("AI routers"))
    }
}
