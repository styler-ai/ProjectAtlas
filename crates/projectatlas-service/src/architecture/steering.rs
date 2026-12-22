//! Reviewed Apply validates current evidence. Only a cooperating host can execute it.

use super::{
    ReviewAuthority, ReviewError, ReviewState, inspect_review, monitor, proposed_scope,
    require_scope,
};
use crate::ServiceResult;
use projectatlas_core::architecture::Reviewer;
use projectatlas_core::memory::{MemoryKey, MemoryRevision, MemoryText};
use projectatlas_db::architecture::steering::{Approval, Progress, Recorded};
use projectatlas_db::{AtlasStore, DbError};
use serde::{Deserialize, Serialize};

/// The only editable field is the instruction. The immutable review supplies
/// the original assessment, alternatives and authorized evidence paths.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    /// Component or relationship selected by the operator.
    pub subject: MemoryKey,
    /// Subject revision presented for confirmation.
    pub revision: MemoryRevision,
    /// Scope and evidence at that exact revision.
    pub evidence_revision: MemoryKey,
    /// Private text that may be delivered only to the named recipient.
    pub instruction: MemoryText,
}

impl Proposal {
    /// Bind an immutable preview to the actual recipient, never to a bearer or session.
    ///
    /// # Errors
    /// Rejects missing or stale evidence, closed concerns and unauthorized assignments.
    pub fn preview(
        &self,
        store: &AtlasStore,
        apply_id: MemoryKey,
        recipient: Reviewer,
        now: i64,
    ) -> ServiceResult<Approval> {
        let bytes = serde_json::to_vec(&("projectatlas.apply.v1", &recipient, self))?;
        let approval = Approval {
            apply_id,
            subject: self.subject.clone(),
            revision: self.revision,
            evidence_revision: self.evidence_revision.clone(),
            recipient,
            digest: blake3::hash(&bytes)
                .to_hex()
                .to_string()
                .try_into()
                .map_err(DbError::from)?,
        };
        super::with_index_read_snapshot(store, || validate_pending(store, &approval, now))?;
        Ok(approval)
    }
}

impl ReviewState {
    /// A finding can be acted on before a decision or while waiting for verification.
    pub(super) const fn permits_proposal(self) -> bool {
        self.can_decide() || matches!(self, Self::AwaitingVerification)
    }
}

impl super::ReviewDetail {
    /// Only a live concern can offer a reviewed instruction.
    #[must_use]
    pub fn can_apply(&self) -> bool {
        self.state.permits_proposal() && monitor::open_finding(&self.events)
    }
}

/// A current explicit concern is required. Neither a navigation lead nor
/// an observation grants authority to change code.
fn validate_pending(store: &AtlasStore, approval: &Approval, now: i64) -> ServiceResult<()> {
    let detail = inspect_review(store, &approval.subject, None, now)?;
    if detail.revision != approval.revision
        || detail.evidence_revision != approval.evidence_revision
        || detail.missing != 0
    {
        return Err(ReviewError::Stale.into());
    }
    if !detail.can_apply() {
        return Err(ReviewError::InvalidTransition.into());
    }
    let scope = proposed_scope(&detail.events).ok_or(ReviewError::InvalidScope)?;
    require_scope(store, &approval.recipient, scope)
}

/// Inputs from the separate operator, recipient and verifier transports.
/// Report metadata is always derived from the selected store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action<'a> {
    /// Operator confirmed the immutable preview.
    Approve(&'a Proposal),
    /// Recipient requested delivery.
    Claim(&'a Proposal),
    /// Host received the payload.
    Receive(&'a Proposal),
    /// Recipient accepted it.
    Acknowledge(&'a Proposal),
    /// Request the sole execution permit.
    Start(&'a Proposal),
    /// Host finished. Current checks remain outstanding.
    Report,
    /// Withdraw before execution.
    Cancel,
    /// Confirmed failure, never an inferred timeout.
    Fail,
    /// Explicitly associate a verified review with this completion.
    Verify(MemoryRevision),
}

/// Record a transition in the caller's short, source-verified write.
/// Dispatch and execution require a successful commit and a changed receipt.
///
/// # Errors
/// Rejects role, assignment, source, scope, revision and transition mismatches.
pub fn record(
    store: &AtlasStore,
    approval: &Approval,
    authority: ReviewAuthority<'_>,
    action: Action<'_>,
    now: i64,
) -> ServiceResult<Recorded> {
    if !store.has_active_transaction() {
        return Err(ReviewError::InvalidTransition.into());
    }
    match (authority, action) {
        (ReviewAuthority::Architect, Action::Approve(_) | Action::Cancel | Action::Fail)
        | (ReviewAuthority::Verifier, Action::Verify(_)) => {}
        (
            ReviewAuthority::Agent(agent),
            Action::Claim(_)
            | Action::Receive(_)
            | Action::Acknowledge(_)
            | Action::Start(_)
            | Action::Report
            | Action::Fail,
        ) if *agent == approval.recipient => {
            store.require_active_assignment(&agent.target, agent.assignment_revision)?;
        }
        _ => return Err(ReviewError::OutsideScope.into()),
    }
    let progress = match action {
        Action::Approve(_) => Progress::Approved,
        Action::Claim(_) => Progress::Claimed,
        Action::Receive(_) => Progress::Delivered,
        Action::Acknowledge(_) => Progress::Acknowledged,
        Action::Start(_) => Progress::Started,
        Action::Cancel => Progress::Canceled,
        Action::Fail => Progress::Failed,
        Action::Report | Action::Verify(_) => {
            let current = inspect_review(store, &approval.subject, None, now)?;
            let previous = store.review_at(&approval.subject, approval.revision)?;
            if current.missing != 0 || proposed_scope(&current.events) != proposed_scope(&previous)
            {
                return Err(ReviewError::Stale.into());
            }
            if let Action::Verify(revision) = action {
                if current.state != ReviewState::Verified || current.revision != revision {
                    return Err(ReviewError::InvalidTransition.into());
                }
                Progress::Verified { revision }
            } else {
                Progress::Reported {
                    generation: current.generation,
                    revision: current.revision,
                    evidence_revision: current.evidence_revision,
                }
            }
        }
    };
    if let Action::Approve(proposal)
    | Action::Claim(proposal)
    | Action::Receive(proposal)
    | Action::Acknowledge(proposal)
    | Action::Start(proposal) = action
        && proposal.preview(
            store,
            approval.apply_id.clone(),
            approval.recipient.clone(),
            now,
        )? != *approval
    {
        return Err(ReviewError::RequestReused.into());
    }
    Ok(store.record_steering(approval, progress, now)?)
}
