//! Source-verified delivery of one reviewed instruction to an opted-in host.
//! The durable receipt cannot reconstruct the message or grant another start.

use super::{Checkout, CliError, Lane, http, random, reviews, wrong_checkout};
use crate::architecture::now;
use crate::center::live::verified_model;
use projectatlas_core::{
    architecture::Reviewer,
    graph::ProjectInstanceId,
    memory::{MemoryKey, MemoryRevision},
};
use projectatlas_db::architecture::steering::{Approval, Progress, Receipt, Recorded};
use projectatlas_service::ServiceError::{Db, Review};
use projectatlas_service::architecture::{
    ReviewAuthority, ReviewError,
    steering::{self, Action, Proposal},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io,
    net::TcpStream,
    time::{Duration, Instant},
};

/// Derived from the loopback route, never supplied by a message.
#[derive(Clone, Copy)]
pub(in crate::center) enum Actor<'a> {
    /// Browser user holding the separate steering key.
    Operator,
    /// Host supervising this session.
    Verifier,
    /// Cooperating agent with a private lane.
    Recipient(&'a str),
}

/// An expiring invitation to collect the approved message in this session only.
pub(super) struct Pending {
    /// Agent connection at review time.
    session: String,
    /// Live publication that the operator saw.
    model: String,
    /// Private immutable instruction.
    proposal: Proposal,
    /// Exact approval identity, before or after confirmation.
    approval: Approval,
    /// Stop offering once the recipient has confirmed delivery.
    available: bool,
    /// No credentials or message replay after expiry.
    expires: Instant,
}

/// The browser cannot provide an assignment or assert a verification.
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Operator {
    /// Prepare a one-use preview from the live review.
    Preview {
        /// Opted-in recipient.
        session: String,
        /// Live map observed at selection.
        model: String,
        /// Proposed instruction and source revision.
        proposal: Proposal,
    },
    /// The reviewed proposal must be unchanged.
    Confirm {
        /// ID issued by preview.
        id: MemoryKey,
        /// Exact contents of the preview.
        proposal: Proposal,
    },
    /// Restore the last outcome for the selected review.
    Status {
        /// Selected component or relationship.
        subject: MemoryKey,
        /// Keep an uncertain submission pinned even if another window approved later.
        id: Option<MemoryKey>,
    },
    /// Withdraw this ID before the host starts.
    Cancel {
        /// Previously approved request.
        id: MemoryKey,
    },
    /// Explicit confirmation after checking the failed attempt with the host.
    ConfirmFailure {
        /// Previously approved request.
        id: MemoryKey,
    },
}

/// Only the admitted recipient can collect an approved proposal.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Delivery {
    /// Retrieve the next reviewed instruction.
    Claim,
    /// Host received the complete message.
    Receipt,
    /// Agent acknowledged the proposal.
    Ack,
    /// Ask for permission for this single attempt.
    Start,
    /// Reconcile completion, including after a reconnect.
    Report,
    /// Confirm the attempt failed.
    Fail,
}

/// The first claim takes no ID. All other steps bind the approved ID and digest.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipient {
    /// Active recipient connection.
    session: String,
    /// A short command verifies the selected checkout first.
    project_instance: Option<ProjectInstanceId>,
    /// Explicit step requested.
    action: Delivery,
    /// Absent only for pickup.
    id: Option<MemoryKey>,
    /// Exact approval fingerprint returned by pickup.
    digest: Option<MemoryKey>,
}

/// Only the private parent host can associate the resulting verification.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Verification {
    /// Original Apply request.
    id: MemoryKey,
    /// Authorization fingerprint from that same request.
    digest: MemoryKey,
    /// Passing verification on the reported evidence.
    revision: MemoryRevision,
}

/// Do not fall back to an older direction-only host.
fn admitted(lanes: &[Lane], session: &str, bearer: Option<&str>) -> Result<Reviewer, CliError> {
    if !lanes
        .iter()
        .any(|lane| lane.session == session && lane.apply)
    {
        return Err(wrong_checkout());
    }
    reviews::reviewer(lanes, session, bearer)
}

impl Checkout {
    /// Keep slow source preparation outside host and writer locks. Validate
    /// the same admission and checkout immediately before the final commit.
    fn apply_step(
        &self,
        approval: &Approval,
        action: Action<'_>,
        lane: Option<(&str, Option<&str>)>,
        deadline: Instant,
    ) -> Result<Recorded, CliError> {
        self.verify_route()?;
        let writer = crate::runtime::open_current_store(&self.db, &self.root)?;
        self.verify_store(&writer)?;
        let check = |lanes: &[Lane]| -> Result<(), CliError> {
            if Instant::now() >= deadline {
                return Err(wrong_checkout());
            }
            if let Some((session, bearer)) = lane
                && admitted(lanes, session, bearer)? != approval.recipient
            {
                return Err(wrong_checkout());
            }
            self.verify_store(&writer)
        };
        {
            let lanes = self.agents.lanes.lock().map_err(|_e| wrong_checkout())?;
            check(&lanes)?;
        }
        let witness = if matches!(action, Action::Cancel | Action::Fail) {
            None
        } else {
            let control = crate::runtime::standalone_index_work_control()
                .with_timeout_ceiling(deadline.saturating_duration_since(Instant::now()));
            Some(self.observations.admit_mutation(
                &self.db,
                &self.root,
                self.config.as_deref(),
                &control,
            )?)
        };
        let lanes = self.agents.lanes.lock().map_err(|_e| wrong_checkout())?;
        let actor = match lane {
            Some((_, Some(_))) => ReviewAuthority::Agent(&approval.recipient),
            None if matches!(action, Action::Verify(_)) => ReviewAuthority::Verifier,
            _ => ReviewAuthority::Architect,
        };
        self.with_registration(|| {
            crate::with_source_commit(&writer, || {
                check(&lanes)?;
                let recorded = steering::record(&writer, approval, actor, action, now()?)?;
                if let Some(witness) = witness {
                    witness.verify(&writer)?;
                }
                check(&lanes)?;
                Ok(recorded)
            })
        })
    }

    /// A preview has no durable effects. Only successful confirmation makes
    /// its private text available to the matching live recipient.
    fn apply_operator(&self, input: Operator, deadline: Instant) -> Result<Value, CliError> {
        let mut drafts = self.inbox.approvals.lock().map_err(|_e| wrong_checkout())?;
        drafts.retain(|d| d.expires > Instant::now());
        let store = self.store()?;
        match input {
            Operator::Preview {
                session,
                model,
                proposal,
            } => {
                if drafts.len() >= 128 {
                    return Err(wrong_checkout());
                }
                let reviewer = {
                    let lanes = self.agents.lanes.lock().map_err(|_e| wrong_checkout())?;
                    admitted(&lanes, &session, None)?
                };
                verified_model(self, &store, &model)?;
                let id = MemoryKey::try_from(format!("apply-{}", random()?))
                    .map_err(projectatlas_db::DbError::from)?;
                let approval = proposal.preview(&store, id, reviewer, now()?)?;
                let result = json!({"approval":approval});
                drafts.push(Pending {
                    session,
                    model,
                    proposal,
                    approval,
                    available: false,
                    expires: Instant::now() + Duration::from_secs(300),
                });
                Ok(result)
            }
            Operator::Confirm { id, proposal } => {
                let pending = drafts
                    .iter_mut()
                    .find(|row| row.approval.apply_id == id && row.proposal == proposal)
                    .ok_or_else(wrong_checkout)?;
                if let Some(recorded) = store.steering_receipt(&id)? {
                    if recorded.approval != pending.approval {
                        return Err(wrong_checkout());
                    }
                    return Ok(json!({"receipt":recorded}));
                }
                verified_model(self, &store, &pending.model)?;
                let result = self.apply_step(
                    &pending.approval,
                    Action::Approve(&pending.proposal),
                    Some((&pending.session, None)),
                    deadline.min(pending.expires),
                )?;
                pending.available = result.changed;
                Ok(json!({"receipt":result.receipt}))
            }
            Operator::Status { subject, id } => {
                let receipt = match id {
                    Some(id) => store
                        .steering_receipt(&id)?
                        .filter(|r| r.approval.subject == subject),
                    None => store.latest_steering(&subject)?,
                };
                let lanes = self.agents.lanes.lock().map_err(|_e| wrong_checkout())?;
                let connected = receipt.as_ref().is_some_and(|r| {
                    drafts.iter().any(|d| {
                        d.approval == r.approval
                            && admitted(&lanes, &d.session, None)
                                .as_ref()
                                .is_ok_and(|recipient| *recipient == r.approval.recipient)
                            && store
                                .require_active_assignment(
                                    &r.approval.recipient.target,
                                    r.approval.recipient.assignment_revision,
                                )
                                .is_ok()
                    })
                });
                Ok(json!({"receipt":receipt,"connected":connected}))
            }
            Operator::Cancel { ref id } | Operator::ConfirmFailure { ref id } => {
                let approval = store
                    .steering_receipt(id)?
                    .ok_or_else(wrong_checkout)?
                    .approval;
                let action = if matches!(input, Operator::Cancel { .. }) {
                    Action::Cancel
                } else {
                    Action::Fail
                };
                let result = self.apply_step(&approval, action, None, deadline)?;
                drafts.retain(|row| row.approval.apply_id != *id);
                Ok(json!({"receipt":result.receipt}))
            }
        }
    }

    /// The original host may report an outcome after reconnecting. Neither
    /// an ID nor a digest can recover the delivery capability after restart.
    fn apply_recipient(
        &self,
        bearer: &str,
        input: &Recipient,
        deadline: Instant,
    ) -> Result<Value, CliError> {
        if input.project_instance.is_some_and(|p| p != self.project) {
            return Err(wrong_checkout());
        }
        let lane = Some((input.session.as_str(), Some(bearer)));
        let mut drafts = self.inbox.approvals.lock().map_err(|_e| wrong_checkout())?;
        drafts.retain(|d| d.expires > Instant::now());
        if matches!(input.action, Delivery::Report | Delivery::Fail) {
            let id = input.id.as_ref().ok_or_else(wrong_checkout)?;
            let receipt = self.bound_receipt(id, input.digest.as_ref())?;
            let action = if input.action == Delivery::Report {
                Action::Report
            } else {
                Action::Fail
            };
            let result = self.apply_step(&receipt.approval, action, lane, deadline)?;
            drafts.retain(|d| d.approval.apply_id != *id);
            return Ok(json!({"receipt":result.receipt}));
        }
        if input.action == Delivery::Claim {
            if input.id.is_some() || input.digest.is_some() {
                return Err(wrong_checkout());
            }
            // Another Center can cancel a claimed request. A duplicate receipt
            // is not permission to redeliver it or block the next approval.
            for pending in drafts
                .iter_mut()
                .filter(|d| d.session == input.session && d.available)
            {
                let step = self.apply_step(
                    &pending.approval,
                    Action::Claim(&pending.proposal),
                    lane,
                    deadline.min(pending.expires),
                );
                match step {
                    Ok(result)
                        if matches!(result.receipt.latest()?.progress, Progress::Claimed) =>
                    {
                        return Ok(json!({"receipt":result.receipt, "proposal":pending.proposal}));
                    }
                    Ok(_)
                    | Err(CliError::Service(
                        Db(projectatlas_db::DbError::ReviewConflict)
                        | Review(
                            ReviewError::Stale
                            | ReviewError::Retired
                            | ReviewError::InvalidTransition,
                        ),
                    )) => {
                        pending.available = false;
                    }
                    Err(error) => return Err(error),
                }
            }
            return Err(wrong_checkout());
        }
        let pending = drafts
            .iter_mut()
            .find(|d| {
                d.session == input.session
                    && Some(&d.approval.apply_id) == input.id.as_ref()
                    && Some(&d.approval.digest) == input.digest.as_ref()
            })
            .ok_or_else(wrong_checkout)?;
        let action = match input.action {
            Delivery::Receipt => Action::Receive(&pending.proposal),
            Delivery::Ack => Action::Acknowledge(&pending.proposal),
            Delivery::Start => Action::Start(&pending.proposal),
            _ => return Err(wrong_checkout()),
        };
        let result = self.apply_step(
            &pending.approval,
            action,
            lane,
            deadline.min(pending.expires),
        )?;
        let mut response = json!({"receipt":result.receipt});
        if input.action == Delivery::Receipt {
            pending.available = false;
        }
        if input.action == Delivery::Start {
            response["permit"] = json!(result.changed);
        }
        Ok(response)
    }

    /// Validate both persistent keys before exposing the recorded outcome.
    fn bound_receipt(
        &self,
        id: &MemoryKey,
        digest: Option<&MemoryKey>,
    ) -> Result<Receipt, CliError> {
        self.store()?
            .steering_receipt(id)?
            .filter(|r| Some(&r.approval.digest) == digest)
            .ok_or_else(wrong_checkout)
    }
}

/// Keep credentials and the editable instruction out of all failed responses.
pub(in crate::center) fn respond(
    stream: &mut TcpStream,
    checkout: &Checkout,
    input: Value,
    actor: Actor<'_>,
    deadline: Instant,
) -> io::Result<()> {
    let dispatch = || -> Result<Value, CliError> {
        if Instant::now() >= deadline {
            return Err(wrong_checkout());
        }
        match actor {
            Actor::Operator => checkout.apply_operator(serde_json::from_value(input)?, deadline),
            Actor::Recipient(key) => {
                checkout.apply_recipient(key, &serde_json::from_value(input)?, deadline)
            }
            Actor::Verifier => {
                let record: Verification = serde_json::from_value(input)?;
                let receipt = checkout.bound_receipt(&record.id, Some(&record.digest))?;
                let verified = checkout.apply_step(
                    &receipt.approval,
                    Action::Verify(record.revision),
                    None,
                    deadline,
                )?;
                Ok(json!({"receipt":verified.receipt}))
            }
        }
    };
    match dispatch() {
        Ok(value) if Instant::now() < deadline => {
            http::reply(stream, "200 OK", "application/json", &value.to_string())
        }
        _ => http::reply(
            stream,
            "409 Conflict",
            "text/plain",
            "Recheck the approval, assignment and current evidence.",
        ),
    }
}
