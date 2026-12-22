//! An opt-in local host admits exact Memory Atlas lanes. Each admission returns
//! a fresh recipient capability through the private host route only.

pub(super) mod apply;
pub(super) mod reviews;

use super::{Checkout, http, wrong_checkout};
use crate::CliError;
use projectatlas_core::memory::{MemoryAssignmentSelector, MemoryRevision, MemoryText};
use projectatlas_service::architecture::{ActiveAssignments, ActivityStatus};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io,
    net::TcpStream,
    sync::Mutex,
    time::{Duration, Instant},
};

/// Host focus and steering expire together, including during a slow check.
const ACTIVITY_LIFETIME: Duration = Duration::from_secs(15);

/// Bounded session state. Host keys, receipt times and actor credentials never
/// enter the graph, project files or public projections.
#[derive(Default)]
pub(super) struct Agents {
    /// Host activity and recipient admission.
    lanes: Mutex<Vec<Lane>>,
    /// Deliberate, revocable sharing from a particular window.
    reviews: reviews::Windows,
}

/// A new host admission rotates the capability even for an unchanged assignment.
struct Lane {
    /// Exact lifecycle and assignment key.
    target: MemoryAssignmentSelector,
    /// Parent-owned admission revision.
    revision: MemoryRevision,
    /// This host supports explicit, deduplicated execution permits.
    apply: bool,
    /// Recipient-only authorization value.
    bearer: String,
    /// Public lifecycle identifier distinct from the credential.
    session: String,
    /// Latest monotonically ordered host event.
    event: Option<(Instant, Activity)>,
}

/// Last check reported by this participant. This is not a verification receipt.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ActivityCheck {
    /// Public check label, without log content.
    name: MemoryText,
    /// Outcome of the named check.
    passed: bool,
}

/// Explicit summary from a parent or cooperating recipient.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Activity {
    /// Per-admission monotonic event order.
    sequence: u32,
    /// Verified host status or recipient self-report.
    status: ActivityStatus,
    /// Active task if and only if running.
    current: Option<String>,
    /// Pending task titles, without private transcripts.
    open: Vec<String>,
    /// Exact repository file, never a path for filesystem access.
    file: Option<String>,
    /// Optional declaration name for the selected file.
    symbol: Option<String>,
    /// Reported branch, never used to bind a checkout.
    #[serde(skip_serializing_if = "Option::is_none")]
    branch: Option<MemoryText>,
    /// Explicitly shared obstacle, separate from a private checkpoint.
    #[serde(skip_serializing_if = "Option::is_none")]
    blocker: Option<MemoryText>,
    /// Check result independent of `OpenSpec` completion.
    #[serde(skip_serializing_if = "Option::is_none")]
    check: Option<ActivityCheck>,
    /// True only when the independently admitted parent supplied this observation.
    #[serde(skip_deserializing)]
    observed: bool,
}

/// Do not accept client-chosen identities on the recipient path.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    /// Bind one active Memory Atlas lane.
    Admit {
        /// Full assignment identity.
        target: MemoryAssignmentSelector,
        /// Current parent revision.
        revision: MemoryRevision,
        /// Earlier hosts cannot receive work that requires a start permit.
        #[serde(default)]
        apply: bool,
    },
    /// Retrieve a pending note or explicitly confirm receipt from the admitted actor.
    Inbox {
        /// Exact host session.
        session: String,
        /// Required for short commands that first verify their local root.
        project_instance: Option<projectatlas_core::graph::ProjectInstanceId>,
        /// Claim, confirm delivery, acknowledge or respond to the question.
        action: Delivery,
        /// Required except for a first claim.
        id: Option<String>,
        /// A reply is data for the originating reader, never a review decision.
        answer: Option<Box<Explanation>>,
    },
    /// Publish only the latest supported observation.
    Activity {
        /// The operator must select an admitted host session explicitly.
        session: String,
        /// Whitelisted summary.
        event: Activity,
    },
}

/// Return opaque random identifiers. The public session ID is never an actor credential.
pub(super) fn random() -> Result<String, CliError> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_error| wrong_checkout())?;
    Ok(blake3::Hash::from_bytes(bytes).to_hex().to_string())
}

impl Agents {
    /// Refuse stale revisions and replayed or unauthorized observations.
    fn apply(
        &self,
        checkout: &Checkout,
        input: &Value,
        bearer: &str,
        parent: bool,
    ) -> Result<Value, CliError> {
        let request: Request = serde_json::from_value(input.clone())?;
        if let Request::Inbox {
            session,
            project_instance,
            action,
            id,
            answer,
        } = request
        {
            if project_instance.is_some_and(|p| p != checkout.project)
                || (action == Delivery::Answer) != answer.is_some()
            {
                return Err(wrong_checkout());
            }
            return checkout.inbox.recipient(
                checkout,
                bearer,
                &session,
                action,
                id.as_deref(),
                answer,
            );
        }
        let store = checkout.store()?;
        let mut lanes = self.lanes.lock().map_err(|_error| wrong_checkout())?;
        match request {
            Request::Admit {
                target,
                revision,
                apply,
            } if parent => {
                store.require_active_assignment(&target, revision)?;
                let key = random()?;
                let session = random()?;
                // A display page is not the authority for a live assignment.
                lanes.retain(|lane| {
                    lane.target != target
                        && !matches!(
                            store.require_active_assignment(&lane.target, lane.revision),
                            Err(projectatlas_db::DbError::MemoryContract(_))
                        )
                });
                if lanes.len() >= super::ASSIGNMENT_LIMIT as usize {
                    return Err(wrong_checkout());
                }
                lanes.push(Lane {
                    target,
                    revision,
                    apply,
                    bearer: format!("Bearer {key}"),
                    session: session.clone(),
                    event: None,
                });
                Ok(json!({"session":session,"recipient":key}))
            }
            Request::Activity { session, mut event } => {
                let lane = lanes
                    .iter_mut()
                    .find(|l| l.session == session && (parent || l.bearer == bearer))
                    .ok_or_else(wrong_checkout)?;
                store.require_active_assignment(&lane.target, lane.revision)?;
                if event.sequence == 0
                    || lane
                        .event
                        .as_ref()
                        .is_some_and(|(_, old)| old.sequence >= event.sequence)
                    || (event.status == ActivityStatus::Active) != event.current.is_some()
                    || event.current.as_ref().is_some_and(|v| v.trim().is_empty())
                    || (event.symbol.is_some() && event.file.is_none())
                    || event.open.len() > 12
                    || serde_json::to_vec(&event)?.len() > 2048
                {
                    return Err(wrong_checkout());
                }
                event.observed = parent;
                lane.event = Some((Instant::now(), event));
                Ok(json!({"accepted":true}))
            }
            Request::Admit { .. } | Request::Inbox { .. } => Err(wrong_checkout()),
        }
    }

    /// Join only the exact current lane. Monotonic receipt time is local to this service.
    pub(super) fn project(&self, assignments: Option<&ActiveAssignments>) -> (String, Value) {
        let mut items = Vec::new();
        let mut version = blake3::Hasher::new();
        if let Ok(lanes) = self.lanes.lock() {
            for lane in lanes.iter() {
                let Some((received, event)) = &lane.event else {
                    continue;
                };
                let age = received.elapsed();
                version.update(lane.session.as_bytes());
                version.update(&event.sequence.to_be_bytes());
                let stale = age >= ACTIVITY_LIFETIME;
                version.update(&[u8::from(stale)]);
                // A waiting tab only compares the opaque event token. The
                // assignment join remains mandatory before returning any data.
                let Some(assignments) = assignments else {
                    continue;
                };
                let Some(row) = assignments.position(&lane.target, lane.revision) else {
                    continue;
                };
                items.push(json!({"row":row,"session":lane.session,"apply":lane.apply,
                    "event":event,"age":age.as_secs(),"stale":stale,"state":event.status.observed(stale)}));
            }
        }
        (version.finalize().to_hex().to_string(), Value::Array(items))
    }
}

/// No host data is reflected on a failed authorization.
pub(super) fn respond(
    stream: &mut TcpStream,
    checkout: &Checkout,
    input: &Value,
    bearer: &str,
    parent: bool,
    deadline: Instant,
) -> io::Result<()> {
    if input.to_string().len() > 8192 || Instant::now() >= deadline {
        return Ok(());
    }
    if input["op"] == "reviews" {
        return reviews::respond(stream, checkout, input, Some((bearer, parent)), deadline);
    }
    match checkout.agents.apply(checkout, input, bearer, parent) {
        Ok(value) if Instant::now() < deadline => {
            http::reply(stream, "200 OK", "application/json", &value.to_string())
        }
        _ => http::reply(
            stream,
            "403 Forbidden",
            "text/plain",
            "Unavailable assignment",
        ),
    }
}

/// Bounded session inbox. Retain the same request ID across retries and claims.
/// Ending the service destroys both the messages and the admission credentials.
#[derive(Default)]
pub(super) struct Inbox {
    /// Ordinary directions and questions, including pre-Apply clients.
    messages: Mutex<Vec<Direction>>,
    /// Reviewed instructions are never delivered as ordinary messages.
    approvals: Mutex<Vec<apply::Pending>>,
}

/// Only the admitted recipient can act on its own request.
#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Delivery {
    /// Retrieve a pending request, with idempotent redelivery.
    Claim,
    /// Confirm receipt at the host.
    Receipt,
    /// The agent acknowledged the request.
    Ack,
    /// Return a complete explanation.
    Answer,
    /// The recipient could not complete its review.
    Fail,
}

/// Acknowledgement does not establish that an answer has arrived.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
enum Stage {
    /// Private immutable preview.
    Drafted,
    /// Operator confirmed the preview.
    Queued,
    /// Available for idempotent pickup.
    Claimed,
    /// The host received it.
    Delivered,
    /// The recipient explicitly acknowledged it.
    Acknowledged,
    /// A correlated reply is available.
    Answered,
    /// The reader withdrew this question.
    Canceled,
    /// The agent declined or failed to answer.
    Failed,
}

/// A response belongs to the reviewed question and its single approved source.
/// No field is interpreted as a command, link or accepted project rationale.
#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Explanation {
    /// What inspection established.
    observations: MemoryText,
    /// Recorded decision or its absence.
    intent: MemoryText,
    /// Reasoning, patterns, alternatives and trade-offs.
    interpretation: MemoryText,
    /// Conflicts and missing evidence.
    unknowns: MemoryText,
    /// Only the exact source approved for this question, when available.
    source: Option<projectatlas_core::memory::MemorySourcePath>,
}

/// A question can refer to a diagram or edge without an executable selector.
#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Question {
    /// Which part of the current view the user chose.
    target: QuestionTarget,
    /// The verified path shown before the request was sent.
    source: Option<projectatlas_core::memory::MemorySourcePath>,
}

/// Distinguish an edge from a component even if their names match.
#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum QuestionTarget {
    /// The whole diagram.
    View,
    /// An exact diagram element.
    Component,
    /// An exact directed connection, including parallel and reverse edges.
    Relationship {
        /// Origin component.
        from: String,
        /// Destination component.
        to: String,
    },
}

/// A preview is an issued ID for one immutable draft, not permission to retarget it.
struct Direction {
    /// Unpredictable session-local request ID.
    id: String,
    /// Expiry measured without trusting the client clock.
    expires: Instant,
    /// Immutable destination and content.
    draft: Draft,
    /// Receipt state visible to the authorized operator.
    state: Stage,
    /// Never part of the shared model or returned by a claim.
    answer: Option<Box<Explanation>>,
}

/// All strings refer to a server-resolved target. No executable actions.
#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Draft {
    /// Recipient enrollment, unique even after reassignment.
    session: String,
    /// Pinned graph and purpose binding.
    revision: String,
    /// Diagram containing the recipient's selected target.
    view: String,
    /// Element ID within this diagram.
    element: String,
    /// Literal operator instruction.
    text: String,
    /// Omitted for the original declaration-only direction protocol.
    #[serde(skip_serializing_if = "Option::is_none")]
    question: Option<Question>,
}

impl Draft {
    /// Resolve within a verified publication. Never turn an arbitrary browser
    /// path into evidence, even for an authenticated operator.
    fn matches(&self, view: &Value) -> bool {
        let node = || {
            view["elements"]
                .as_array()?
                .iter()
                .find(|row| row["id"] == self.element)
        };
        let Some(question) = &self.question else {
            return node().is_some_and(|row| row["binding"]["line"].is_u64());
        };
        let row = match &question.target {
            QuestionTarget::View if self.element == self.view => Some(&view["explanation"]),
            QuestionTarget::View => None,
            QuestionTarget::Component => node(),
            QuestionTarget::Relationship { from, to } => {
                view["edges"].as_array().and_then(|edges| {
                    edges.iter().enumerate().find_map(|(i, edge)| {
                        let selected = edge["review"]["subject"].as_str().map_or_else(
                            || i.to_string() == self.element,
                            |subject| subject == self.element,
                        );
                        (selected && edge["from"] == *from && edge["to"] == *to).then_some(edge)
                    })
                })
            }
        };
        let Some(row) = row else {
            return false;
        };
        let source = if row["binding"]["line"].is_u64() {
            if question.target == QuestionTarget::View {
                row["specification"].as_str()
            } else {
                row["source"]["path"].as_str()
            }
        } else {
            None
        };
        question.source.as_ref().map(|p| p.path().as_str()) == source
    }
}

/// Separate request and status actions prevent a reconnect from resubmitting text.
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Steering {
    /// Issue a short-lived request ID for the reviewed draft.
    Preview {
        /// Complete immutable draft.
        draft: Draft,
    },
    /// Enqueue once after explicit operator confirmation.
    Send {
        /// Identifier issued at preview.
        id: String,
        /// Must match the preview exactly.
        draft: Draft,
    },
    /// Stop delivery or decline any subsequent reply to this question.
    Cancel {
        /// Identifier previously issued to the reader.
        id: String,
    },
    /// Query only a previously issued direction.
    Status {
        /// Identifier issued at preview.
        id: String,
    },
}

impl Checkout {
    /// Short control-first exclusion, matching registration retirement order.
    /// No network I/O or source traversal while a writer is held.
    fn authorize_direction(
        &self,
        draft: &Draft,
        recipient: Option<&str>,
        require_mapping: bool,
    ) -> Result<(), CliError> {
        let lanes = self
            .agents
            .lanes
            .lock()
            .map_err(|_error| wrong_checkout())?;
        let lane = lanes
            .iter()
            .find(|l| l.session == draft.session && recipient.is_none_or(|key| l.bearer == key))
            .ok_or_else(wrong_checkout)?;
        let (received, event) = lane.event.as_ref().ok_or_else(wrong_checkout)?;
        if received.elapsed() >= ACTIVITY_LIFETIME || event.status == ActivityStatus::Disconnected {
            return Err(wrong_checkout());
        }
        self.verify_route()?;
        let writer = crate::runtime::open_current_store(&self.db, &self.root)?;
        self.verify_store(&writer)?;
        let local = || -> Result<(), CliError> {
            writer.with_active_assignment(
                &lane.target,
                lane.revision,
                || -> Result<(), CliError> {
                    self.verify_store(&writer)?;
                    if let Some(question) = &draft.question {
                        let reviewer = projectatlas_core::architecture::Reviewer {
                            target: lane.target.clone(),
                            assignment_revision: lane.revision,
                        };
                        projectatlas_service::architecture::require_evidence_scope(
                            &writer,
                            &reviewer,
                            &question.source,
                        )?;
                    }
                    if require_mapping
                        && !super::live::verified_target(
                            self,
                            &writer,
                            &draft.revision,
                            &draft.view,
                            |view| draft.matches(view),
                        )
                        || received.elapsed() >= ACTIVITY_LIFETIME
                    {
                        return Err(wrong_checkout());
                    }
                    Ok(())
                },
            )?
        };
        self.with_registration(local)
    }
}

impl Direction {
    /// The caller holds inbox exclusion throughout admission and publication.
    /// Both local and control transactions must have succeeded first.
    fn advance(&mut self, next: Stage, committed: Result<(), CliError>) -> Result<(), CliError> {
        committed?;
        if self.expires <= Instant::now() {
            return Err(wrong_checkout());
        }
        self.state = next;
        Ok(())
    }
}

impl Inbox {
    /// Never reuse an expired ID, even after the bounded queue drops its entry.
    fn operator(&self, checkout: &Checkout, input: Steering) -> Result<Value, CliError> {
        let mut notes = self.messages.lock().map_err(|_error| wrong_checkout())?;
        notes.retain(|d| d.expires > Instant::now());
        let note = match input {
            Steering::Preview { draft } => {
                if notes.len() >= 128
                    || draft.text.trim().is_empty()
                    || serde_json::to_vec(&draft)?.len() > 1600
                {
                    return Err(wrong_checkout());
                }
                checkout.authorize_direction(&draft, None, true)?;
                notes.push(Direction {
                    id: random()?,
                    expires: Instant::now() + Duration::from_secs(300),
                    draft,
                    state: Stage::Drafted,
                    answer: None,
                });
                notes.last().ok_or_else(wrong_checkout)?
            }
            Steering::Send { id, draft } => {
                let note = notes
                    .iter_mut()
                    .find(|n| n.id == id && n.draft == draft)
                    .ok_or_else(wrong_checkout)?;
                if note.state == Stage::Drafted {
                    note.advance(
                        Stage::Queued,
                        checkout.authorize_direction(&draft, None, true),
                    )?;
                }
                note
            }
            Steering::Cancel { id } => {
                let note = notes
                    .iter_mut()
                    .find(|n| n.id == id && n.draft.question.is_some())
                    .ok_or_else(wrong_checkout)?;
                if !matches!(note.state, Stage::Answered | Stage::Failed) {
                    note.state = Stage::Canceled;
                }
                note
            }
            Steering::Status { id } => {
                let Some(note) = notes.iter().find(|n| n.id == id) else {
                    return Ok(json!({"state":"Expired"}));
                };
                if let Some(answer) = &note.answer {
                    if checkout
                        .authorize_direction(&note.draft, None, true)
                        .is_err()
                        || note.expires <= Instant::now()
                    {
                        return Ok(json!({"state":"Unavailable","id":id}));
                    }
                    return Ok(json!({"state":note.state,"id":id,"answer":answer}));
                }
                note
            }
        };
        Ok(json!({"state":note.state,"id":note.id}))
    }

    /// The first claim is replayable and never constitutes a delivery receipt.
    fn recipient(
        &self,
        checkout: &Checkout,
        bearer: &str,
        session: &str,
        action: Delivery,
        id: Option<&str>,
        answer: Option<Box<Explanation>>,
    ) -> Result<Value, CliError> {
        use Stage::{
            Acknowledged, Answered, Canceled, Claimed, Delivered, Drafted, Failed, Queued,
        };
        let mut notes = self.messages.lock().map_err(|_error| wrong_checkout())?;
        notes.retain(|d| d.expires > Instant::now());
        // An obsolete unclaimed question must not starve newer requests.
        // Explicit receipts for existing directions survive the recipient's edits.
        let model = checkout.live.model_id();
        let note = notes
            .iter_mut()
            .find(|n| {
                n.draft.session == session
                    && !matches!(n.state, Drafted | Canceled)
                    && id.map_or(
                        action == Delivery::Claim
                            && matches!(n.state, Queued | Claimed | Delivered)
                            && (n.draft.question.is_none() && n.state != Queued
                                || model.as_ref() == Some(&n.draft.revision)),
                        |id| id == n.id,
                    )
            })
            .ok_or_else(wrong_checkout)?;
        let question = note.draft.question.as_ref();
        let next = match (action, note.state) {
            (Delivery::Claim, Queued) => Claimed,
            (Delivery::Claim, Claimed)
            | (Delivery::Claim | Delivery::Receipt, Delivered | Acknowledged) => note.state,
            (Delivery::Receipt, Claimed) => Delivered,
            (Delivery::Ack, Claimed | Delivered | Acknowledged) => Acknowledged,
            (Delivery::Fail, Claimed | Delivered | Acknowledged | Failed) if question.is_some() => {
                Failed
            }
            (Delivery::Answer, Acknowledged | Answered)
                if question.is_some_and(|q| {
                    answer
                        .as_ref()
                        .is_some_and(|reply| reply.source == q.source)
                }) && (note.state != Answered || note.answer == answer) =>
            {
                Answered
            }
            _ => return Err(wrong_checkout()),
        };
        let approved = checkout.authorize_direction(
            &note.draft,
            Some(bearer),
            question.is_some() || note.state == Queued,
        );
        note.advance(next, approved)?;
        if action == Delivery::Claim {
            return Ok(json!({"id":note.id,"draft":note.draft,"state":note.state}));
        }
        if action == Delivery::Answer {
            note.answer = answer;
        }
        Ok(json!({"id":note.id,"state":note.state}))
    }
}

/// Keep error responses independent of message contents.
pub(super) fn steer(
    stream: &mut TcpStream,
    checkout: &Checkout,
    input: Value,
    deadline: Instant,
) -> io::Result<()> {
    let request = serde_json::from_value(input).map_err(CliError::from);
    match request.and_then(|request| checkout.inbox.operator(checkout, request)) {
        Ok(value) if Instant::now() < deadline => {
            http::reply(stream, "200 OK", "application/json", &value.to_string())
        }
        _ => http::reply(
            stream,
            "409 Conflict",
            "text/plain",
            "Recheck destination, authorization and current revision.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_authorization_commit_and_expiry_preserve_prior_state() -> Result<(), CliError> {
        let mut note = Direction {
            id: random()?,
            expires: Instant::now() + Duration::from_secs(30),
            state: Stage::Drafted,
            answer: None,
            draft: Draft {
                question: None,
                session: random()?,
                revision: "graph".into(),
                view: "system".into(),
                element: "reader".into(),
                text: "inspect".into(),
            },
        };
        for next in [
            Stage::Queued,
            Stage::Claimed,
            Stage::Delivered,
            Stage::Acknowledged,
        ] {
            let previous = note.state;
            for error in [
                wrong_checkout(),
                CliError::Io {
                    path: "control".into(),
                    source: io::Error::other("commit failed"),
                },
            ] {
                if note.advance(next, Err(error)).is_ok() || note.state != previous {
                    return Err(CliError::InvalidInput("failed commit changed note".into()));
                }
            }
            note.advance(next, Ok(()))?;
        }
        note.expires = Instant::now();
        if note.advance(Stage::Queued, Ok(())).is_ok() || note.state != Stage::Acknowledged {
            return Err(CliError::InvalidInput("expired note changed state".into()));
        }
        Ok(())
    }
}
