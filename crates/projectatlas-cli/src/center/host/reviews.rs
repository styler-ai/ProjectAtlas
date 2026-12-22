//! A window shares one inspected subject explicitly. The private parent grants
//! a single role for this context. Neither capability travels with the model.

use super::{ACTIVITY_LIFETIME, Checkout, CliError, Lane, http, random, wrong_checkout};
use crate::{architecture::PreparedReview, center::live::verified_model};
use projectatlas_core::{
    architecture::{Boundary, ReviewAction, ReviewRequest, Reviewer},
    graph::ProjectInstanceId,
    memory::{MemoryKey, MemoryRevision},
};
use projectatlas_service::architecture::{
    ReviewAdmission, ReviewAuthority, ReviewState, inspect_review, prepare_review,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io,
    net::TcpStream,
    sync::Mutex,
    time::{Duration, Instant},
};

/// Browser possession and parent consent are independent. Each context is immutable.
#[derive(Default)]
pub(super) struct Windows(Mutex<Vec<Window>>);

/// A grant never carries a caller-selected reviewer identity.
#[derive(Deserialize, Serialize, Clone, PartialEq, Eq)]
#[serde(tag = "role", rename_all = "snake_case", deny_unknown_fields)]
enum Grant {
    /// Share a summary with one admitted lane, optionally allowing a highlight.
    Guide {
        /// Public lane ID, separate from the recipient credential.
        session: String,
        /// Allow one highlight on the approved subject or its chosen connection.
        navigate: bool,
    },
    /// An admitted recipient may claim or assess the shared question.
    Agent {
        /// Public lane ID. A separate private credential is still required.
        session: String,
    },
    /// The originating window may confirm one architect decision.
    Architect,
    /// The private parent may attest to observed tests.
    Verifier,
}

/// One additional relationship explicitly chosen in the sharing dialog.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Connection {
    /// Stable relationship selected by the reader.
    subject: MemoryKey,
    /// Revision visible at consent.
    revision: MemoryRevision,
}

/// Safe to return to the supervisor only after the window opts in.
#[derive(Serialize)]
struct Context {
    /// None selects review consent. A selection grant can only add the chosen highlight.
    highlight_allowed: Option<bool>,
    /// Replaces the highlight target, never the reader's selection.
    #[serde(skip_serializing_if = "Option::is_none")]
    connection: Option<Connection>,
    /// Random display identifier for this exact review request.
    window: String,
    /// Graph and model revision observed by the window.
    model: String,
    /// Stable local review identity.
    subject: MemoryKey,
    /// Expected subject revision.
    revision: MemoryRevision,
    /// The supervisor must approve each new context.
    grant: Option<Grant>,
}

/// Private material never enters activity, memory or logs.
struct Window {
    /// One bounded snapshot for the lifetime of the immutable guide grant.
    selection: Option<Value>,
    /// Most recent foreground status check by the originating window.
    visible: Instant,
    /// Exactly one idempotent highlight for this immutable selection.
    highlight: Option<Highlight>,
    /// Secret known only to that view.
    key: String,
    /// Upper bound even when a client disappears.
    expires: Instant,
    /// Selection explicitly shared with the host.
    context: Context,
}

/// A pending highlight never survives expiry or revocation of its grant.
struct Highlight {
    /// Retry identity supplied by the approved recipient.
    id: MemoryKey,
    /// End of the short interval for actually painting the target.
    until: Instant,
    /// Set only after acknowledgement by the original window.
    rendered: bool,
}

/// The immutable selector returned by context. No arbitrary selector or source input.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::center) struct Navigation {
    /// Retry identity, distinct from all credentials.
    request_id: MemoryKey,
    /// Model shown to the reader.
    model: String,
    /// Stable element or relationship identifier.
    subject: MemoryKey,
    /// Subject revision shown to the reader.
    revision: MemoryRevision,
}

/// Public names cannot authorize operations. Issue a new name after every change.
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    /// Read or highlight the subject in one explicitly paired window.
    Context {
        /// Include just the shared diagram for an embedded resource.
        #[serde(default)]
        embedded: bool,
        /// Pairing is valid only for the named host admission.
        session: String,
        /// Exact project selected by the command.
        project_instance: ProjectInstanceId,
        /// Public ID from the trusted supervisor.
        window: String,
        /// Navigation requires additional permission.
        navigation: Option<Navigation>,
    },
    /// Confirm only a visible, rendered target.
    Rendered {
        /// Private window credential.
        key: String,
        /// The exact pending request.
        request_id: MemoryKey,
    },
    /// Explicit browser request.
    Share {
        /// Explicit selection sharing, separate from a review grant.
        highlight_allowed: Option<bool>,
        /// Optional adjacent relationship, only for a highlight grant.
        connection: Option<Connection>,
        /// Exact model displayed by the reader.
        model: String,
        /// Selected component or relationship.
        subject: MemoryKey,
        /// Selected review revision.
        revision: MemoryRevision,
    },
    /// List opted-in views on the private parent channel.
    List,
    /// Approve exactly one named view.
    Grant {
        /// Display identifier returned by List.
        window: String,
        /// Narrow purpose of this consent.
        grant: Grant,
    },
    /// Check or revoke the reader's own request.
    Status {
        /// Private window credential.
        key: String,
    },
    /// Either party may disconnect.
    Revoke {
        /// Public display name.
        window: String,
        /// Required on the viewer channel.
        key: Option<String>,
    },
    /// One conditional mutation. The role comes from the grant.
    Submit {
        /// Immutable window binding.
        window: String,
        /// Required for an architect's browser action only.
        key: Option<String>,
        /// The exact proposed mutation.
        request: Box<ReviewRequest>,
    },
}

/// A private host credential is never accepted on the browser route.
type Actor<'a> = Option<(&'a str, bool)>;

/// Check the private lane on the recipient path and its continued presence for a viewer.
pub(super) fn reviewer(
    lanes: &[Lane],
    session: &str,
    bearer: Option<&str>,
) -> Result<Reviewer, CliError> {
    let lane = lanes
        .iter()
        .find(|lane| {
            lane.session == session
                && bearer.is_none_or(|value| lane.bearer == value)
                && lane.event.as_ref().is_some_and(|(received, event)| {
                    received.elapsed() < ACTIVITY_LIFETIME
                        && event.status != super::ActivityStatus::Disconnected
                })
        })
        .ok_or_else(wrong_checkout)?;
    Ok(Reviewer {
        target: lane.target.clone(),
        assignment_revision: lane.revision,
    })
}

impl Window {
    /// Browser and recipient recheck the same grant and current publication.
    fn guide(
        &self,
        checkout: &Checkout,
        bearer: Option<&str>,
        navigate: bool,
    ) -> Result<(), CliError> {
        let Some(Grant::Guide {
            session,
            navigate: allowed,
        }) = &self.context.grant
        else {
            return Err(wrong_checkout());
        };
        if navigate && !allowed {
            return Err(wrong_checkout());
        }
        let store = checkout.store()?;
        verified_model(checkout, &store, &self.context.model)?;
        let lanes = checkout
            .agents
            .lanes
            .lock()
            .map_err(|_error| wrong_checkout())?;
        let agent = reviewer(&lanes, session, bearer)?;
        store.require_active_assignment(&agent.target, agent.assignment_revision)?;
        Ok(())
    }
}

impl Context {
    /// A window ID is a locator only. Check both the source channel and private identity.
    fn authorize(
        &self,
        key: Option<&str>,
        actor: Actor<'_>,
        secret: &str,
        lanes: &[Lane],
    ) -> Result<Option<Reviewer>, CliError> {
        match (&self.grant, actor, key) {
            (Some(Grant::Architect), None, Some(value)) if value == secret => Ok(None),
            (Some(Grant::Verifier), Some((_, true)), None) => Ok(None),
            (Some(Grant::Agent { session }), Some((bearer, false)), None) => {
                Ok(Some(reviewer(lanes, session, Some(bearer))?))
            }
            _ => Err(wrong_checkout()),
        }
    }
}

impl Windows {
    /// Reserve no session or writer lock while establishing the source witness.
    fn apply(
        &self,
        checkout: &Checkout,
        action: Action,
        actor: Actor<'_>,
        deadline: Instant,
    ) -> Result<Value, CliError> {
        let parent = matches!(actor, Some((_, true)));
        let mut windows = self.0.lock().map_err(|_error| wrong_checkout())?;
        // A dropped revoke may leave the immutable selection readable for one
        // visibility lease. Even a late heartbeat cannot revive an expired window.
        windows.retain(|w| {
            w.expires > Instant::now()
                && (w.context.highlight_allowed.is_none()
                    || w.visible.elapsed() < Duration::from_secs(3))
        });
        match action {
            Action::Share {
                highlight_allowed,
                connection,
                model,
                subject,
                revision,
            } if actor.is_none() && windows.len() < 16 => {
                if connection.is_some() && highlight_allowed != Some(true) {
                    return Err(wrong_checkout());
                }
                let store = checkout.store()?;
                verified_model(checkout, &store, &model)?;
                let detail = inspect_review(&store, &subject, None, crate::architecture::now()?)?;
                store.finish_index_read_snapshot()?;
                if detail.revision != revision {
                    return Err(wrong_checkout());
                }
                let window = random()?;
                let key = random()?;
                let result = json!({"window":window,"key":key});
                windows.push(Window {
                    selection: None,
                    visible: Instant::now(),
                    highlight: None,
                    context: Context {
                        highlight_allowed,
                        connection,
                        window,
                        model,
                        subject,
                        revision,
                        grant: None,
                    },
                    key,
                    expires: Instant::now() + Duration::from_secs(300),
                });
                Ok(result)
            }
            Action::List if parent => Ok(json!(
                windows.iter().map(|w| &w.context).collect::<Vec<_>>()
            )),
            Action::Grant { window, grant } if parent => {
                let row = windows
                    .iter_mut()
                    .find(|row| row.context.window == window && row.context.grant.is_none())
                    .ok_or_else(wrong_checkout)?;
                match (&grant, row.context.highlight_allowed) {
                    (Grant::Guide { navigate, .. }, Some(allowed)) if !navigate || allowed => {}
                    (Grant::Guide { .. }, _) | (_, Some(_)) => return Err(wrong_checkout()),
                    _ => {}
                }
                let store = checkout.store()?;
                verified_model(checkout, &store, &row.context.model)?;
                if let Grant::Agent { session } | Grant::Guide { session, .. } = &grant {
                    let agent = {
                        let lanes = checkout
                            .agents
                            .lanes
                            .lock()
                            .map_err(|_error| wrong_checkout())?;
                        reviewer(&lanes, session, None)?
                    };
                    store.require_active_assignment(&agent.target, agent.assignment_revision)?;
                    if let Grant::Guide { navigate, .. } = &grant {
                        let now = crate::architecture::now()?;
                        let detail = inspect_review(&store, &row.context.subject, None, now)?;
                        if detail.revision != row.context.revision {
                            return Err(wrong_checkout());
                        }
                        let generation = detail.generation;
                        let selection = detail.shared_summary(&store, &agent)?;
                        let connection = if let Some(target) = &row.context.connection {
                            let edge = inspect_review(&store, &target.subject, None, now)?
                                .shared_summary(&store, &agent)?;
                            if !navigate
                                || edge.revision != target.revision
                                || !matches!(selection.boundary, Boundary::Component { .. })
                                || !matches!(&edge.boundary, Boundary::Relationship { from, to }
                                    if from == &selection.subject || to == &selection.subject)
                                || [selection.state, edge.state].iter().any(|state| {
                                    matches!(
                                        state,
                                        ReviewState::MissingEvidence
                                            | ReviewState::NeedsReassessment
                                    )
                                })
                            {
                                return Err(wrong_checkout());
                            }
                            Some(edge)
                        } else {
                            None
                        };
                        let diagram = crate::center::architecture::shared_view(
                            &selection,
                            connection.as_ref(),
                        );
                        let mut data = json!({"window":window,"project_instance":checkout.project,
                            "generation":generation,"model":row.context.model,"selection":selection,
                            "navigate":navigate,"diagram":diagram});
                        if let Some(edge) = connection {
                            data["connection"] = json!(edge);
                        }
                        row.selection = Some(data);
                    }
                }
                store.finish_index_read_snapshot()?;
                row.context.grant = Some(grant);
                Ok(json!({"accepted":true}))
            }
            Action::Context {
                embedded,
                project_instance,
                window,
                navigation,
                session,
            } if project_instance == checkout.project => {
                let Some((bearer, false)) = actor else {
                    return Err(wrong_checkout());
                };
                let row = windows
                    .iter_mut()
                    .find(|row| row.context.window == window)
                    .ok_or_else(wrong_checkout)?;
                if !matches!(&row.context.grant,Some(Grant::Guide{session:expected,..}) if expected==&session)
                {
                    return Err(wrong_checkout());
                }
                // Reject a different target before doing source I/O under the window lock.
                if let Some(nav) = &navigation {
                    let (subject, revision) = row
                        .context
                        .connection
                        .as_ref()
                        .map_or((&row.context.subject, row.context.revision), |edge| {
                            (&edge.subject, edge.revision)
                        });
                    if nav.model != row.context.model
                        || &nav.subject != subject
                        || nav.revision != revision
                    {
                        return Err(wrong_checkout());
                    }
                }
                row.guide(checkout, Some(bearer), navigation.is_some())?;
                if let Some(nav) = navigation {
                    let message = row.highlight.get_or_insert_with(|| Highlight {
                        id: nav.request_id.clone(),
                        until: Instant::now() + Duration::from_secs(4),
                        rendered: false,
                    });
                    if message.id != nav.request_id
                        || (!message.rendered && message.until <= Instant::now())
                    {
                        return Err(wrong_checkout());
                    }
                    return Ok(
                        json!({"window":window,"navigation":nav,"rendered":message.rendered}),
                    );
                }
                let mut result = row.selection.clone().ok_or_else(wrong_checkout)?;
                if !embedded && let Some(data) = result.as_object_mut() {
                    data.remove("diagram");
                }
                Ok(result)
            }
            Action::Status { key } if actor.is_none() => {
                let row = windows
                    .iter_mut()
                    .find(|row| row.key == key)
                    .ok_or_else(wrong_checkout)?;
                row.visible = Instant::now();
                let mut status = json!(row.context);
                if let Some(message) = &row.highlight
                    && !message.rendered
                    && message.until > Instant::now()
                {
                    row.guide(checkout, None, true)?;
                    status["highlight"] = json!(message.id);
                }
                Ok(status)
            }
            Action::Rendered { key, request_id } if actor.is_none() => {
                let row = windows
                    .iter_mut()
                    .find(|row| row.key == key)
                    .ok_or_else(wrong_checkout)?;
                row.guide(checkout, None, true)?;
                let message = row
                    .highlight
                    .as_mut()
                    .filter(|item| item.id == request_id && item.until > Instant::now())
                    .ok_or_else(wrong_checkout)?;
                message.rendered = true;
                Ok(json!({"rendered":true}))
            }
            Action::Revoke { window, key } => {
                let index = windows
                    .iter()
                    .position(|row| {
                        row.context.window == window
                            && (parent || actor.is_none() && key.as_ref() == Some(&row.key))
                    })
                    .ok_or_else(wrong_checkout)?;
                windows.swap_remove(index);
                Ok(json!({"revoked":true}))
            }
            Action::Submit {
                window,
                key,
                request,
            } => {
                let authorize = |rows: &[Window], lanes: &[Lane]| {
                    let row = rows
                        .iter()
                        .find(|row| row.context.window == window && row.expires > Instant::now())
                        .ok_or_else(wrong_checkout)?;
                    if row.context.subject != request.subject
                        // A shared review never authorizes structural changes.
                        || matches!(request.change, ReviewAction::Propose { .. } | ReviewAction::Retire { .. })
                        || row.context.revision != request.expected_revision
                        || request.project_instance != checkout.project
                        || Instant::now() >= deadline
                    {
                        return Err(wrong_checkout());
                    }
                    let reviewer = row
                        .context
                        .authorize(key.as_deref(), actor, &row.key, lanes)?;
                    Ok((row.context.model.clone(), reviewer))
                };
                let (model, agent) = {
                    let lanes = checkout
                        .agents
                        .lanes
                        .lock()
                        .map_err(|_error| wrong_checkout())?;
                    authorize(&windows, &lanes)?
                };
                let authority = match &agent {
                    Some(agent) => ReviewAuthority::Agent(agent),
                    None if parent => ReviewAuthority::Verifier,
                    None => ReviewAuthority::Architect,
                };
                // Admission deliberately renews the observer epoch. Pin the graph and
                // interpretation before that renewal and compare both under the writer.
                let (map, change) = {
                    let store = checkout.store()?;
                    let change = match prepare_review(
                        &store,
                        &request,
                        authority,
                        crate::architecture::now()?,
                    )? {
                        ReviewAdmission::Recorded(revision) => {
                            return Ok(serde_json::to_value(crate::architecture::Receipt::new(
                                &request, revision,
                            ))?);
                        }
                        ReviewAdmission::Ready(change) => change,
                    };
                    (verified_model(checkout, &store, &model)?, change)
                };
                drop(windows);
                let control = crate::runtime::standalone_index_work_control()
                    .with_timeout_ceiling(deadline.saturating_duration_since(Instant::now()));
                let prepared = PreparedReview::prepare(
                    &checkout.observations,
                    &checkout.db,
                    &checkout.root,
                    checkout.config.as_deref(),
                    &request,
                    &control,
                )?;
                let windows = self.0.lock().map_err(|_error| wrong_checkout())?;
                let lanes = checkout
                    .agents
                    .lanes
                    .lock()
                    .map_err(|_error| wrong_checkout())?;
                authorize(&windows, &lanes)?;
                checkout.with_registration(|| {
                    let receipt = prepared.submit(
                        &request,
                        change,
                        |store| {
                            checkout.verify_store(store)?;
                            if !map.current(store)? {
                                return Err(wrong_checkout());
                            }
                            Ok(())
                        },
                        |store| {
                            authorize(&windows, &lanes)?;
                            checkout.verify_store(store)
                        },
                    )?;
                    Ok(serde_json::to_value(receipt)?)
                })
            }
            _ => Err(wrong_checkout()),
        }
    }
}

/// No authorization material is returned on a refused action.
pub(in crate::center) fn respond(
    stream: &mut TcpStream,
    checkout: &Checkout,
    input: &Value,
    actor: Actor<'_>,
    deadline: Instant,
) -> io::Result<()> {
    let mut body = input.clone();
    if let Some(record) = body.as_object_mut() {
        record.remove("op");
    }
    let result = serde_json::from_value(body)
        .map_err(CliError::from)
        .and_then(|action| {
            checkout
                .agents
                .reviews
                .apply(checkout, action, actor, deadline)
        });
    match result {
        Ok(value) if Instant::now() < deadline => {
            http::reply(stream, "200 OK", "application/json", &value.to_string())
        }
        Err(error) if crate::architecture::refusal(&error).is_some() => http::reply(
            stream,
            "409 Conflict",
            "application/json",
            &json!({"reason":crate::architecture::refusal(&error)}).to_string(),
        ),
        _ => http::reply(
            stream,
            "403 Forbidden",
            "text/plain",
            "Refresh the review and check access",
        ),
    }
}
