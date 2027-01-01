//! Optional, trusted AI-to-runtime protocol adapter. Not registered as a Bevy system yet.
//!
//! An integration agent must create a host-owned RequestId namespace and choose an
//! authenticated AI seat. DO NOT reuse the local human faction implicitly. The
//! simulation's authoritative action path remains the only execution path.
//! This module intentionally has NO method to mutate GameState or issue system actions.
use thiserror::Error;
use uoc_domain::ActionIntent;
use uoc_planning::coordinator::RejectionClass;
use uoc_planning::{ActionCommitFeedback, ActionCommitStatus, ProposalId, ProposedAction};
use uoc_presentation::{ActionOutcome, ActionRequest, CommandStatus, RequestId, UiRejectCode};

#[derive(Debug, Error, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "No live AI request tracker yet.")
)]
pub(super) enum AiProtocolError {
    #[error("AI request correlation mismatch")]
    CorrelationMismatch,
}
/// The trusted host allocates `host_request_id`; untrusted AI cannot impersonate
/// `ActionActor::System` or supply its own authenticated faction.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "AI dispatch needs an authenticated host seat.")
)]
pub(super) fn into_player_request(
    proposal: &ProposedAction,
    host_request_id: RequestId,
) -> ActionRequest {
    ActionRequest {
        id: host_request_id,
        intent: ActionIntent::new(proposal.expected_revision, proposal.action.clone()),
    }
}
/// Report the actual authoritative commit result to AiCoordinator, never predicted
/// success. Return errors on protocol mismatch rather than silently advancing.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "No live AI outcome reader yet.")
)]
pub(super) fn from_runtime_outcome(
    outcome: &ActionOutcome,
    expected: RequestId,
    proposal: ProposalId,
) -> Result<ActionCommitFeedback, AiProtocolError> {
    if outcome.id != expected {
        return Err(AiProtocolError::CorrelationMismatch);
    }
    let status = match &outcome.status {
        CommandStatus::Accepted { committed_revision } => ActionCommitStatus::Accepted {
            revision: *committed_revision,
        },
        CommandStatus::Rejected { code } => ActionCommitStatus::Rejected {
            reason: match code {
                UiRejectCode::StaleRevision => RejectionClass::StaleRevision,
                UiRejectCode::Unauthorized => RejectionClass::PermissionDenied,
                UiRejectCode::InternalFailure => RejectionClass::InternalFailure,
                _ => RejectionClass::InvalidAction,
            },
        },
    };
    Ok(ActionCommitFeedback {
        id: proposal,
        status,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use uoc_domain::GameAction;
    use uoc_planning::MissionKind;
    #[test]
    fn proposal_remains_untrusted_until_runtime_accepted() {
        let proposed = ProposedAction {
            id: ProposalId(5),
            mission: MissionKind::RepairBridge,
            expected_revision: 11,
            action: GameAction::EndTurn,
        };
        let req = into_player_request(&proposed, RequestId(71));
        assert_eq!(req.id, RequestId(71));
        assert_eq!(req.intent.expected_revision(), 11);
        assert_eq!(req.intent.action(), &proposed.action);
        let outcome = ActionOutcome {
            id: RequestId(71),
            status: CommandStatus::Accepted {
                committed_revision: 12,
            },
        };
        let feedback = from_runtime_outcome(&outcome, RequestId(71), proposed.id).unwrap();
        assert_eq!(feedback.id, proposed.id);
        assert_eq!(
            feedback.status,
            ActionCommitStatus::Accepted { revision: 12 }
        );
        assert_eq!(
            from_runtime_outcome(&outcome, RequestId(72), proposed.id),
            Err(AiProtocolError::CorrelationMismatch)
        );
    }

    #[test]
    fn rejections_keep_the_proposal_id_and_only_the_public_reason() {
        let request = RequestId(71);
        let proposal = ProposalId(5);
        for (code, reason) in [
            (UiRejectCode::StaleRevision, RejectionClass::StaleRevision),
            (UiRejectCode::Unauthorized, RejectionClass::PermissionDenied),
            (
                UiRejectCode::InternalFailure,
                RejectionClass::InternalFailure,
            ),
            (UiRejectCode::InvalidAction, RejectionClass::InvalidAction),
            (
                UiRejectCode::VisibilityUnavailable,
                RejectionClass::InvalidAction,
            ),
            (UiRejectCode::NotInitialized, RejectionClass::InvalidAction),
            (UiRejectCode::NotImplemented, RejectionClass::InvalidAction),
        ] {
            let outcome = ActionOutcome {
                id: request,
                status: CommandStatus::Rejected { code },
            };
            assert_eq!(
                from_runtime_outcome(&outcome, request, proposal),
                Ok(ActionCommitFeedback {
                    id: proposal,
                    status: ActionCommitStatus::Rejected { reason },
                })
            );
        }
    }
}
