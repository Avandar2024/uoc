//! Public, untrusted interaction protocol between UI, runtime and presentation.
//! No type here grants simulation authority or exposes a StateDelta.
use bevy::prelude::Message;
use uoc_domain::ActionIntent;

/// Correlation only, NOT authentication. The runtime supplies the authenticated faction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RequestId(pub u64);

#[derive(Message, Clone, Debug)]
pub struct ActionRequest {
    pub id: RequestId,
    pub intent: ActionIntent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiRejectCode {
    NotInitialized,
    NotImplemented,
    StaleRevision,
    Unauthorized,
    InvalidAction,
    VisibilityUnavailable,
    InternalFailure,
}

/// Never contains the originating command's private actor, hidden state or rule error text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandStatus {
    Accepted { committed_revision: u64 },
    Rejected { code: UiRejectCode },
}

#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ActionOutcome {
    pub id: RequestId,
    pub status: CommandStatus,
}

#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ViewAvailability {
    pub available: bool,
}

/// Read-only query scoped to the frame used to choose the unit and destination.
#[derive(Message, Clone, Debug)]
pub struct RouteRequest {
    pub id: RequestId,
    pub epoch: u64,
    pub revision: u64,
    pub unit: uoc_domain::UnitId,
    pub destination: uoc_domain::HexId,
}

#[derive(Message, Clone, Debug)]
pub struct RouteOutcome {
    pub request: RouteRequest,
    pub route: Result<Vec<uoc_domain::HexId>, UiRejectCode>,
}
