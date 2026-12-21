//! One credential context per paired Center. The browser requests access for one
//! assignment and issue. Only the private parent can approve or answer a read.

use super::{Checkout, http, live, wrong_checkout};
use crate::CliError;
use projectatlas_core::{architecture::Reviewer, memory::MemoryIssue};
use projectatlas_service::tasks::{
    assignment_tasks,
    tracker::{Reply, Tracker},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io,
    net::TcpStream,
    sync::Mutex,
    time::{Duration, Instant},
};

/// A window cannot grant itself tracker access or select an arbitrary network target.
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    /// Read local progress, optionally renewing a previously requested view.
    Read {
        /// Active checkout, assignment and revision.
        assignment: Reviewer,
        /// Verified model on screen.
        model: String,
        /// Viewer-only credential for one named issue.
        key: Option<String>,
        /// Opaque version, scoped to this assignment.
        known: Option<String>,
        /// Refresh an approved source on request.
        #[serde(default)]
        refresh: bool,
    },
    /// Disclose this selection to the local parent for approval.
    Share {
        /// Public assignment scope.
        assignment: Reviewer,
        /// Only a qualified reference explicitly present on the assignment.
        issue: MemoryIssue,
    },
    /// List opted-in views on the host channel.
    List,
    /// Approve exactly this disclosed issue and window.
    Grant {
        /// Public consent identifier.
        window: String,
    },
    /// Reserve a single fetch only while a reader is present.
    Fetch {
        /// Public consent identifier.
        window: String,
    },
    /// Finish an exact fetch. The raw body never reaches the UI.
    Deliver {
        /// Parent-approved view.
        window: String,
        /// Original read attempt.
        attempt: u32,
        /// Bounded response.
        reply: Reply,
    },
    /// Either party may revoke the grant.
    Revoke {
        /// Public consent identifier.
        window: String,
        /// Required on the viewer channel.
        key: Option<String>,
    },
}

/// No browser credentials, reports or assignments are written to disk.
struct Window {
    /// Public host selector.
    id: String,
    /// Unguessable browser capability.
    key: String,
    /// Assignment revision that named the issue.
    assignment: Reviewer,
    /// Explicit issue in this assignment.
    issue: MemoryIssue,
    /// Only the parent can grant access.
    approved: bool,
    /// Host must reapprove periodically even after a missed disconnect.
    expires: Instant,
    /// Missing visibility renewals stop automatic reads.
    visible_until: Instant,
    /// Coalesce user requests before the next host tick.
    refresh: bool,
}

/// Share conditional reads across windows and checkouts for this same parent.
struct Feed {
    /// Metadata and rate-limit policy.
    tracker: Tracker,
    /// Only this grant may finish the current fetch.
    holder: Option<String>,
}

/// Bounded by the number of actively shared windows.
#[derive(Default)]
pub(super) struct Subscriptions {
    /// Intentional disclosures, scoped to a single browser view each.
    windows: Vec<Window>,
    /// A shared schedule has at least one approved consumer.
    feeds: Vec<Feed>,
}

impl Subscriptions {
    /// Forget cached metadata with its last authorization.
    fn prune(&mut self, now: Instant) {
        self.windows.retain(|w| now < w.expires);
        self.feeds.retain_mut(|feed| {
            if feed.holder.as_ref().is_some_and(|id| {
                !self
                    .windows
                    .iter()
                    .any(|w| w.id == *id && now < w.visible_until)
            }) {
                feed.holder = None;
                feed.tracker.cancel();
            }
            self.windows
                .iter()
                .any(|w| w.approved && w.issue == *feed.tracker.issue())
        });
    }

    /// The caller verifies the exact assignment before using any reservation.
    fn apply(
        pool: &Mutex<Self>,
        checkout: &Checkout,
        request: Request,
        parent: bool,
        paired: bool,
    ) -> Result<Value, CliError> {
        let subscriptions = || {
            let mut state = pool.lock().map_err(|_poisoned| wrong_checkout())?;
            let now = Instant::now();
            state.prune(now);
            Ok::<_, CliError>((state, now))
        };
        let scoped = |view: &Window| view.assignment.target.project_instance == checkout.project;
        match request {
            Request::Share { assignment, issue }
                if !parent && paired && issue.repository.is_some() =>
            {
                let store = checkout.store()?;
                if !assignment_tasks(&store, &assignment.target, assignment.assignment_revision)?
                    .issues
                    .contains(&issue)
                {
                    return Err(wrong_checkout());
                }
                let (mut state, now) = subscriptions()?;
                if state.windows.len() >= 32 {
                    return Err(wrong_checkout());
                }
                let id = super::host::random()?;
                let key = super::host::random()?;
                let response = json!({"window":id,"key":key});
                state.windows.push(Window {
                    id,
                    key,
                    assignment,
                    issue,
                    approved: false,
                    expires: now + Duration::from_secs(300),
                    visible_until: now,
                    refresh: false,
                });
                Ok(response)
            }
            Request::List if parent => {
                let store = checkout.store()?;
                let (state, _) = subscriptions()?;
                let mut rows = Vec::new();
                for view in state.windows.iter().filter(|w| scoped(w)) {
                    let actor = &view.assignment;
                    if store
                        .require_active_assignment(&actor.target, actor.assignment_revision)
                        .is_ok()
                    {
                        rows.push(json!({"window":view.id,"assignment":actor,
                            "issue":view.issue,"approved":view.approved}));
                    }
                }
                Ok(json!(rows))
            }
            Request::Revoke { window, key } => {
                let (mut state, now) = subscriptions()?;
                let index = state
                    .windows
                    .iter()
                    .position(|w| {
                        w.id == window && scoped(w) && (parent || key.as_ref() == Some(&w.key))
                    })
                    .ok_or_else(wrong_checkout)?;
                state.windows.remove(index);
                state.prune(now);
                Ok(json!({}))
            }
            Request::Read {
                assignment,
                model,
                key,
                known,
                refresh,
            } if !parent => {
                let store = checkout.store()?;
                if !store.has_active_read_snapshot() {
                    store.begin_index_read_snapshot()?;
                }
                // Only this pre-queue conflict is safe to retry. A later error
                // could mean the host has already received the refresh.
                if let Err(error) = live::verified_model(checkout, &store, &model) {
                    if refresh
                        && matches!(&error, CliError::InvalidInput(reason) if reason == "wrong_checkout")
                    {
                        return Err(CliError::InvalidInput("stale_snapshot".into()));
                    }
                    return Err(error);
                }
                store.require_active_assignment(
                    &assignment.target,
                    assignment.assignment_revision,
                )?;
                let (mut state, now) = subscriptions()?;
                let view = key.as_ref().and_then(|key| {
                    state
                        .windows
                        .iter_mut()
                        .find(|w| w.key == *key && w.assignment == assignment)
                });
                let lost = key.is_some() && view.is_none();
                let issue = view.and_then(|w| {
                    w.visible_until = now + Duration::from_secs(3);
                    w.refresh |= refresh && w.approved;
                    w.approved.then(|| w.issue.clone())
                });
                let feed = state
                    .feeds
                    .iter_mut()
                    .find(|f| Some(f.tracker.issue()) == issue.as_ref());
                let revision = feed.map(|f| f.tracker.revision(now));
                drop(state);
                let stamp = blake3::hash(&serde_json::to_vec(&(
                    &assignment,
                    &model,
                    &key,
                    lost,
                    revision,
                ))?)
                .to_hex()
                .to_string();
                let value = if known.as_ref() == Some(&stamp) {
                    json!({"stamp":stamp})
                } else {
                    let board = assignment_tasks(
                        &store,
                        &assignment.target,
                        assignment.assignment_revision,
                    )?;
                    let (mut state, now) = subscriptions()?;
                    if key.is_some()
                        && !lost
                        && !state.windows.iter().any(|w| Some(&w.key) == key.as_ref())
                    {
                        return Err(wrong_checkout());
                    }
                    let feed = state
                        .feeds
                        .iter_mut()
                        .find(|f| Some(f.tracker.issue()) == issue.as_ref());
                    let status = feed.and_then(|f| {
                        (Some(f.tracker.revision(now)) == revision)
                            .then(|| f.tracker.status(now, &board))
                            .flatten()
                    });
                    drop(state);
                    json!({"stamp":stamp,"board":board,"status":status,"paired":paired,"revoked":lost})
                };
                store.finish_index_read_snapshot()?;
                checkout.verify_route()?;
                Ok(value)
            }
            Request::Grant { ref window }
            | Request::Fetch { ref window }
            | Request::Deliver { ref window, .. }
                if parent =>
            {
                let store = checkout.store()?;
                let (mut state, now) = subscriptions()?;
                let Self { windows, feeds } = &mut *state;
                let Some(view) = windows.iter_mut().find(|w| w.id == *window && scoped(w)) else {
                    return retired(&request);
                };
                let actor = &view.assignment;
                match store.require_active_assignment(&actor.target, actor.assignment_revision) {
                    Ok(()) => {}
                    Err(projectatlas_db::DbError::MemoryContract(_)) => {
                        windows.retain(|w| w.id != *window);
                        state.prune(now);
                        return retired(&request);
                    }
                    Err(error) => return Err(error.into()),
                }
                if matches!(request, Request::Grant { .. }) {
                    if !feeds.iter().any(|f| f.tracker.issue() == &view.issue) {
                        feeds.push(Feed {
                            tracker: Tracker::new(view.issue.clone()).ok_or_else(wrong_checkout)?,
                            holder: None,
                        });
                    }
                    view.approved = true;
                    return Ok(json!({"issue":view.issue}));
                }
                let feed = feeds
                    .iter_mut()
                    .find(|f| view.approved && f.tracker.issue() == &view.issue)
                    .ok_or_else(wrong_checkout)?;
                if let Request::Deliver { attempt, reply, .. } = request {
                    if feed.holder.as_ref() != Some(window)
                        || now >= view.visible_until
                        || !feed
                            .tracker
                            .finish(attempt, now, crate::memory::now()?, reply)
                    {
                        return Err(wrong_checkout());
                    }
                    feed.holder = None;
                    return Ok(json!({}));
                }
                if now >= view.visible_until {
                    return Ok(json!({"hidden":true}));
                }
                if let Some(fetch) = feed.tracker.begin(now, std::mem::take(&mut view.refresh)) {
                    feed.holder = Some(view.id.clone());
                    return Ok(json!({"fetch":fetch}));
                }
                Ok(json!({}))
            }
            _ => Err(wrong_checkout()),
        }
    }
}

/// Only the authenticated host supervisor needs to distinguish permanent withdrawal.
fn retired(request: &Request) -> Result<Value, CliError> {
    if matches!(request, Request::Fetch { .. }) {
        Ok(json!({"retired":true}))
    } else {
        Err(wrong_checkout())
    }
}

/// Session credentials have already been checked by the HTTP router.
pub(super) fn respond(
    stream: &mut TcpStream,
    checkout: &Checkout,
    body: Value,
    pool: &Mutex<Subscriptions>,
    parent: bool,
    paired: bool,
    deadline: Instant,
) -> io::Result<()> {
    let response = serde_json::from_value(body)
        .map_err(CliError::from)
        .and_then(|action| Subscriptions::apply(pool, checkout, action, parent, paired));
    if matches!(&response, Err(CliError::InvalidInput(reason)) if reason == "stale_snapshot") {
        return http::reply(
            stream,
            "409 Conflict",
            "text/plain",
            "Checkout verification pending",
        );
    }
    if let Ok(value) = response
        && Instant::now() < deadline
    {
        let text = value.to_string();
        if text.len() <= 256 * 1024 {
            return http::reply(stream, "200 OK", "application/json", &text);
        }
    }
    http::reply(
        stream,
        "403 Forbidden",
        "text/plain",
        "Assignment or grant unavailable",
    )
}
