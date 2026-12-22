//! One leased checkout observer publishes the latest bounded snapshot to all tabs.

use super::{Checkout, architecture, graph, http, wrong_checkout};
use crate::{
    CliError,
    runtime::{
        IndexRefreshReason, IndexRefreshScope, VerifiedReadStamp, standalone_index_work_control,
    },
};
use projectatlas_core::memory::MemoryRevision;
use projectatlas_service::architecture::{ActiveAssignments, ComponentLocations};
use serde_json::{Value, json};
use std::{
    io,
    net::TcpStream,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

/// Last accepted read and the time of its final checkout check.
struct Frame {
    /// Actual freshness work for the observer regression tests.
    #[cfg(test)]
    work: crate::runtime::VerifiedReadWork,
    /// Epoch accepted by the shared runtime.
    stamp: VerifiedReadStamp,
    /// Monotonic receipt time.
    confirmed: Instant,
    /// Only actual revision transitions open a short fast-observation window.
    burst_until: Option<Instant>,
    /// Shared graph and purpose revision.
    revision: String,
    /// Immutable map reused across activity updates.
    catalog: Arc<architecture::Mapping>,
    /// Graph and current model token, independent of activity.
    model: String,
    /// Includes changes to claims by assignees outside the visible assignment list.
    memory: MemoryRevision,
    /// Publication metadata changes refresh history and Monitor without revoking a live grant.
    compacted: MemoryRevision,
    /// Only shared assignment projections.
    assignments: ActiveAssignments,
    /// Collect bindings from the outline already being read, scoped to this model.
    locations: Arc<Mutex<ComponentLocations>>,
    /// Change token for the graph and shared assignments.
    id: String,
}

/// A browser heartbeat renews all admitted checkout subscriptions.
#[derive(Default)]
pub(super) struct Publication {
    /// Deadline renewed by an active tab.
    lease: Mutex<Option<Instant>>,
    /// Last complete publication.
    latest: Mutex<Option<Arc<Frame>>>,
    /// Extra diagram pages requested by readers, shared by windows on the same publication.
    diagrams: Mutex<Vec<Diagram>>,
    /// Public reason for suspended updates.
    failure: Mutex<Option<Suspension>>,
}

/// Only safe recovery facts cross the browser boundary. Never send paths or raw errors.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Suspension {
    /// The observer has not yet verified a frame.
    Reconciling,
    /// The runtime identified a change and the safe refresh scope.
    Refresh(IndexRefreshReason, IndexRefreshScope),
    /// The root no longer matches the admitted checkout.
    Changed,
    /// No reliable cause is available.
    Unavailable,
}

impl Suspension {
    /// Preserve the existing browser protocol.
    fn label(self) -> &'static str {
        match self {
            Self::Reconciling => "Reconciling",
            Self::Refresh(..) => "Refresh required",
            Self::Changed => "Checkout changed",
            Self::Unavailable => "Verification unavailable",
        }
    }
}

/// Keep only a few recent projections. A missed page can be requested again by key.
struct Diagram {
    /// Assignment, evidence and interpretation identity.
    id: String,
    /// Page payload shared by focus and steering.
    mapping: Arc<architecture::Mapping>,
}

impl Publication {
    /// Queue selection only. This hint never authorizes delivery.
    pub(super) fn model_id(&self) -> Option<String> {
        self.latest
            .lock()
            .ok()?
            .as_ref()
            .map(|frame| frame.model.clone())
    }

    /// No evidence lookup or SQLite work on activity-only updates.
    fn diagram(&self, frame: &Frame, digest: &Value) -> Option<Arc<architecture::Mapping>> {
        let digest = digest.as_str()?;
        let now = crate::architecture::now().ok()?;
        self.diagrams
            .lock()
            .ok()?
            .iter()
            .find(|entry| {
                entry.id == frame.id
                    && entry.mapping.value["digest"] == digest
                    && entry
                        .mapping
                        .lease
                        .is_none_or(|(until, sequence)| now < until && frame.memory == sequence)
            })
            .map(|entry| Arc::clone(&entry.mapping))
    }
}

/// Verify through the ordinary source runtime, never a subprocess or browser writer.
fn refresh(
    checkout: &Checkout,
    expires: Instant,
    previous: Option<&Frame>,
    workers: usize,
) -> Result<Frame, CliError> {
    let control = standalone_index_work_control()
        .with_worker_ceiling(workers)
        .with_timeout_ceiling(
            expires
                .saturating_duration_since(Instant::now())
                .min(Duration::from_secs(30)),
        );
    checkout.verify_route()?;
    let read = checkout.observations.with_bound_read(
        &checkout.db,
        &checkout.root,
        checkout.config.as_deref(),
        &control,
        crate::runtime::BoundRepair {
            verify: &|store| {
                checkout.verify_route()?;
                checkout.verify_store(store)
            },
            commit: &|commit| checkout.with_registration(commit),
        },
        |store, stamp| {
            checkout.verify_store(store)?;
            if stamp.project_instance_id != checkout.project {
                return Err(wrong_checkout());
            }
            let revision = graph::snapshot_id(store, checkout)?;
            let catalog = if let Some(old) = previous
                && (old.revision == revision
                    || (old.stamp.generation.checked_next() == Some(stamp.generation)
                        && store
                            .task_progress_path(stamp.generation)?
                            .is_some_and(|path| !old.catalog.paths.contains(&path))
                        && graph::snapshot_at(store, checkout, old.stamp.generation)?
                            == old.revision))
                && old.catalog.current(store)?
            {
                Arc::clone(&old.catalog)
            } else {
                Arc::new(architecture::resolve_with_declarations(
                    store,
                    &control,
                    &mut projectatlas_db::SymbolBatchRead::default(),
                )?)
            };
            // A reused binding never renews authorization for the old source revision.
            let model = if catalog.reviews == MemoryRevision::INITIAL {
                revision.clone()
            } else {
                blake3::hash(&serde_json::to_vec(&(
                    &revision,
                    catalog.reviews,
                    &catalog.value["digest"],
                ))?)
                .to_hex()
                .to_string()
            };
            let limit =
                std::num::NonZeroU32::new(super::ASSIGNMENT_LIMIT).ok_or_else(wrong_checkout)?;
            let (rows, truncated) = store.memory_assignment_projections(0, limit)?;
            let assignments = ActiveAssignments { rows, truncated };
            let compacted = store.compacted_review_origin()?;
            let id = blake3::hash(&serde_json::to_vec(&(&model, &assignments, compacted))?)
                .to_hex()
                .to_string();
            let memory = if catalog.reviews == MemoryRevision::INITIAL {
                MemoryRevision::INITIAL
            } else {
                store.memory_store_state()?.sequence
            };
            Ok((revision, catalog, model, memory, assignments, compacted, id))
        },
    )?;
    checkout.verify_route()?;
    let (revision, catalog, model, memory, assignments, compacted, id) = read.value;
    let confirmed = Instant::now();
    Ok(Frame {
        #[cfg(test)]
        work: read.work,
        stamp: read.stamp,
        confirmed,
        burst_until: None,
        revision,
        catalog,
        locations: previous
            .filter(|old| old.model == model)
            .map(|old| Arc::clone(&old.locations))
            .unwrap_or_default(),
        model,
        memory,
        compacted,
        assignments,
        id,
    })
}

/// Keep the fast path only for closely spaced publications. An unchanged
/// confirmation must never prolong the window, even after a commit hint.
fn burst_deadline(changed: bool, prior: Option<Instant>, now: Instant) -> Option<Instant> {
    if changed {
        Some(now + Duration::from_millis(300))
    } else {
        prior.filter(|until| *until > now)
    }
}

/// Check hints more frequently after a revision change without accelerating
/// full verification, extending freshness or adding another observer.
fn hint_interval(until: Option<Instant>, quiet: Duration) -> Duration {
    if until.is_some_and(|end| Instant::now() < end) {
        Duration::from_millis(15)
    } else {
        quiet
    }
}

/// A quiet checkout needs a periodic identity and source check. Wake it
/// earlier on external commits, including Memory Atlas assignment changes.
/// Never hold an index snapshot or use the hint as proof of freshness.
struct CommitWatch {
    /// One connection for comparing the pager counter across observations.
    store: crate::AtlasStore,
    /// Last counter sampled *before* a verified read.
    hint: i64,
}

impl CommitWatch {
    /// The normal verifier remains authoritative even if polling fails.
    fn open(checkout: &Checkout) -> Result<Self, CliError> {
        let store = checkout.store()?;
        store.finish_index_read_snapshot()?;
        let hint = store.external_commit_hint()?;
        Ok(Self { store, hint })
    }

    /// Check for replacement before using a retained file handle.
    fn changed(&mut self, checkout: &Checkout) -> Result<bool, CliError> {
        if !checkout.identity.matches_path(&checkout.db) {
            return Err(wrong_checkout());
        }
        let hint = self.store.external_commit_hint()?;
        Ok(std::mem::replace(&mut self.hint, hint) != hint)
    }
}

/// (Checkouts per admission group, source workers per active checkout).
/// Reserve capacity for requests and the host where possible. On small
/// machines stagger competing refreshes and disable parallel scans.
pub(super) fn observer_budget(available: usize, count: usize) -> (usize, usize) {
    let reserved = (available / 3).clamp(1, 4);
    let budget = available.saturating_sub(reserved).max(1);
    (
        count.div_ceil(budget).max(1),
        (budget / count.max(1)).clamp(1, 6),
    )
}

/// Per-checkout state stays on the owning thread, including the SQLite handle.
struct Observer<'a> {
    /// Immutable authorization and shared publication.
    checkout: &'a Checkout,
    /// Reusable evidence from the last successful verification.
    previous: Option<Arc<Frame>>,
    /// Session-wide origin for periodic checks, independent of verification latency.
    cadence: Instant,
    /// Next periodic verification or retry.
    next: Instant,
    /// External change hint without a retained transaction.
    watch: Option<CommitWatch>,
    /// Consecutive failures subject to backoff.
    retries: u32,
}

/// Collapse bursts while retaining invalidation visibility through the registry.
pub(super) fn observe(
    checkout: &Checkout,
    cadence: Instant,
    expires: Instant,
    workers: usize,
    admission: &Mutex<()>,
) {
    let mut observer = Observer::new(checkout, cadence);
    loop {
        let until_due = observer.next.saturating_duration_since(Instant::now());
        let poll = hint_interval(
            observer
                .previous
                .as_ref()
                .and_then(|frame| frame.burst_until),
            Duration::from_millis(70),
        );
        thread::sleep(if until_due.is_zero() {
            poll
        } else {
            poll.min(until_due)
        });
        if Instant::now() >= expires {
            return;
        }
        observer.tick(
            admission,
            |prior, limit| refresh(checkout, expires, prior, limit),
            workers,
        );
    }
}

/// Schedule quiet checkouts on the same clock, so a tab can renew every
/// checkout with one response. Skip missed periods without delaying a peer.
/// A completion just before the boundary gets at least one poll of rest.
fn quiet_deadline(cadence: Instant, now: Instant) -> Instant {
    // Keep at least 500 ms of the two-second lifetime for verification,
    // including the admission wait when several checkouts share a core.
    const PERIOD: Duration = Duration::from_millis(1480);
    let elapsed = now.saturating_duration_since(cadence);
    let phase = elapsed.as_nanos() % PERIOD.as_nanos();
    let remaining = PERIOD.saturating_sub(Duration::from_nanos(
        u64::try_from(phase).unwrap_or_default(),
    ));
    now + remaining.max(Duration::from_millis(70))
}

/// A save can race the publication fence. Recheck once after a successful
/// frame. A second refusal has no previous frame and follows normal backoff.
fn retry_delay(previous: bool, failure: Suspension, retries: &mut u32) -> (Suspension, u64) {
    if previous
        && matches!(
            failure,
            Suspension::Refresh(IndexRefreshReason::SourceChanged, _)
        )
    {
        return (Suspension::Reconciling, 100);
    }
    *retries = (*retries + 1).min(5);
    (failure, 750 << *retries)
}

impl<'a> Observer<'a> {
    /// Create an independent observer for one checkout.
    fn new(checkout: &'a Checkout, cadence: Instant) -> Self {
        Self {
            cadence,
            checkout,
            previous: None,
            next: Instant::now(),
            watch: None,
            retries: 0,
        }
    }

    /// Check subscriptions before any database work. A busy peer can defer
    /// a refresh briefly but cannot hold a sibling behind a slow read.
    fn tick(
        &mut self,
        admission: &Mutex<()>,
        verify: impl FnOnce(Option<&Frame>, usize) -> Result<Frame, CliError>,
        workers: usize,
    ) {
        let checkout = self.checkout;
        let live = &checkout.live;
        let subscribed = live
            .lease
            .lock()
            .is_ok_and(|lease| lease.is_some_and(|end| end > Instant::now()));
        if !subscribed {
            if self.previous.is_none() && self.watch.is_none() && self.retries == 0 {
                return;
            }
            self.watch = None;
            self.next = Instant::now();
            self.retries = 0;
            self.previous = None;
            if let Ok(mut frame) = live.latest.lock() {
                *frame = None;
            }
            checkout.observations.release_idle_observers();
            return;
        }
        let changed = match self.watch.as_mut().map(|w| w.changed(checkout)) {
            Some(Ok(changed)) => changed,
            Some(Err(_)) => {
                self.watch = None;
                true
            }
            None => false,
        };
        if !changed
            && Instant::now() < self.next
            && self
                .previous
                .as_ref()
                .is_none_or(|f| checkout.observations.still_observed(&f.stamp))
        {
            return;
        }
        if self.watch.is_none() {
            self.watch = CommitWatch::open(checkout).ok();
        }
        let permit = admission.try_lock().ok().or_else(|| {
            for _ in 0..5 {
                thread::sleep(Duration::from_millis(20));
                if let Ok(guard) = admission.try_lock() {
                    return Some(guard);
                }
            }
            None
        });
        // Only a group owner may use parallel source workers. A stalled
        // checkout cannot monopolize a core's admission group indefinitely.
        let result = verify(
            self.previous.as_deref(),
            if permit.is_some() { workers } else { 1 },
        );
        drop(permit);
        let (failure, delay) = match result {
            Ok(mut frame) => {
                // A failed verification discards reusable evidence. The last
                // publication still supplies timing history for a retry.
                if let Ok(mut slot) = live.latest.lock() {
                    frame.burst_until = slot.as_ref().and_then(|old| {
                        burst_deadline(
                            old.revision != frame.revision,
                            old.burst_until,
                            frame.confirmed,
                        )
                    });
                    self.previous = Some(Arc::new(frame));
                    slot.clone_from(&self.previous);
                } else {
                    self.previous = None;
                }
                self.retries = 0;
                (None, 300)
            }
            Err(error) => {
                let failure = match error {
                    CliError::RefreshRequired(report) => {
                        Suspension::Refresh(report.reason, report.scope)
                    }
                    CliError::InvalidInput(ref message) if message == "wrong_checkout" => {
                        Suspension::Changed
                    }
                    _ => Suspension::Unavailable,
                };
                let (message, delay) =
                    retry_delay(self.previous.take().is_some(), failure, &mut self.retries);
                (Some(message), delay)
            }
        };
        if let Ok(mut state) = live.failure.lock() {
            *state = failure;
        }
        let now = Instant::now();
        self.next = if failure.is_none() && self.watch.is_some() {
            quiet_deadline(self.cadence, now)
        } else {
            now + Duration::from_millis(delay)
        };
    }
}

/// Resolve against the confirmed map even if this window has never opened it.
fn project_focus(catalog: &Value, item: &mut Value, locations: Option<&ComponentLocations>) {
    let event = &item["event"];
    if item["stale"] == false
        && event["status"] == "active"
        && let Some(file) = event["file"].as_str()
        && let Some(views) = catalog["model"]["views"].as_array()
    {
        let symbol = event["symbol"].as_str();
        let (targets, ambiguous) = if let Some(locations) = locations {
            // Proposal selectors identify files only. A symbol report requires a declaration.
            if symbol.is_some() {
                return;
            }
            let (subject, ambiguous) = locations.locate(file);
            let targets = subject
                .into_iter()
                .map(|key| architecture::Target {
                    view: "review:model",
                    node: key.as_str(),
                    specification: None,
                })
                .collect();
            (targets, ambiguous)
        } else {
            architecture::locate(views, file, symbol)
        };
        item["targets"] = json!(targets);
        item["ambiguous"] = json!(ambiguous);
    }
}

/// Use the same freshness boundary for waiting, rendering and accepting a decision.
/// Callers handling a decision must also match its exact evidence in the store.
fn current_frame(checkout: &Checkout) -> Result<Arc<Frame>, Suspension> {
    let frame = checkout
        .live
        .latest
        .lock()
        .map_err(|_poisoned| Suspension::Unavailable)?
        .clone();
    if let Some(reason) = *checkout
        .live
        .failure
        .lock()
        .map_err(|_poisoned| Suspension::Unavailable)?
    {
        return Err(reason);
    }
    frame
        .filter(|f| {
            f.confirmed.elapsed() < Duration::from_secs(2)
                && checkout.observations.still_observed(&f.stamp)
        })
        .ok_or(Suspension::Reconciling)
}

/// A missed confirmation never leaves a live marker over historical evidence.
fn summary(checkout: &Checkout, known: &Value, selected: bool) -> Value {
    let live = &checkout.live;
    if let Ok(mut lease) = live.lease.lock() {
        *lease = Some(Instant::now() + Duration::from_secs(3));
    }
    let frame = match current_frame(checkout) {
        Ok(frame) => frame,
        Err(reason) => {
            let mut row = json!({"alias":checkout.alias(),"checkout":checkout.name(),"status":reason.label()});
            if let Suspension::Refresh(reason, scope) = reason {
                row["reason"] = json!(reason);
                row["scope"] = json!(scope);
            }
            return row;
        }
    };
    let mut output =
        json!({"alias":checkout.alias(),"checkout":checkout.name(),"status":"Current"});
    output["age"] = json!(frame.confirmed.elapsed().as_millis());
    output["id"] = json!(frame.id);
    output["revision"] = json!(frame.revision);
    output["model"] = json!(frame.model);
    output["compacted"] = json!(frame.compacted);
    output["hasHistory"] = json!(frame.catalog.reviews != MemoryRevision::INITIAL);
    let diagram = live.diagram(&frame, &known["diagram"]);
    if let Some(page) = &diagram {
        output["diagram"] = page.value["digest"].clone();
    }
    let (version, mut activity) = checkout.agents.project(Some(&frame.assignments));
    output["activityId"] = json!(version);
    if known["activityId"] != version || known["id"] != frame.id {
        if let Some(items) = activity.as_array_mut() {
            let mapping = diagram.as_ref().unwrap_or(&frame.catalog);
            let locations = mapping.partial.then(|| frame.locations.lock());
            if let Ok(index) = locations.transpose() {
                for item in items {
                    project_focus(&mapping.value, item, index.as_deref());
                }
            }
        }
        output["activity"] = activity;
    }
    if known["id"] != frame.id {
        output["assignments"] = json!(&frame.assignments);
    }
    if selected && known["catalog"] != frame.model {
        output["catalog"] = frame.catalog.value.clone();
    }
    output
}

/// Keep the selected map in the first response. Only the changing checkout
/// projections need additional reads. No continuation holds a database handle.
const PAGE_ROWS: usize = 8;
/// Hard bound on the UTF-8 envelope, including every checkout.
const MAX_RESPONSE: usize = 256 * 1024;

/// Encode the common compact delta directly. If several valid agent reports
/// exceed the envelope, keep the exact version keys and defer the bulky data.
fn workspace_body(rows: Vec<Value>, held_ms: u128, graph_only: bool) -> String {
    let mut envelope = json!({"heldMs":held_ms,"graphOnly":graph_only});
    envelope["checkouts"] = Value::Array(rows);
    let body = envelope.to_string();
    if body.len() <= MAX_RESPONSE {
        return body;
    }
    if let Some(rows) = envelope["checkouts"].as_array_mut() {
        for row in rows.iter_mut().filter_map(Value::as_object_mut) {
            let assignments = row.remove("assignments");
            let activity = row.remove("activity");
            if activity.is_some() || assignments.is_some() {
                let count = assignments
                    .as_ref()
                    .and_then(|a| a["rows"].as_array())
                    .map_or(0, Vec::len);
                row.insert("pages".into(), json!(count.div_ceil(PAGE_ROWS).max(1)));
                row.insert("includeAssignments".into(), json!(assignments.is_some()));
            }
        }
    }
    envelope.to_string()
}

/// Return one part of a single current publication. Recheck both the graph
/// and assignment digest and the independent activity token on every read.
pub(super) fn page(
    stream: &mut TcpStream,
    checkout: &Checkout,
    input: &Value,
    deadline: Instant,
) -> io::Result<()> {
    let part = input["page"].as_u64().and_then(|n| usize::try_from(n).ok());
    let Some(part) = part.filter(|n| *n < (super::ASSIGNMENT_LIMIT as usize).div_ceil(PAGE_ROWS))
    else {
        return http::reply(stream, "400 Bad Request", "text/plain", "Invalid page");
    };
    let mut row = summary(checkout, &json!({"diagram":input["diagram"]}), false);
    if row["status"] != "Current"
        || row["id"] != input["id"]
        || row["activityId"] != input["activityId"]
    {
        return http::reply(stream, "409 Conflict", "text/plain", "Workspace changed");
    }
    let mut payload = json!({"page":part, "id":row["id"], "activityId":row["activityId"]});
    if part == 0 {
        payload["activity"] = row["activity"].take();
    }
    if input["includeAssignments"] == true {
        let start = part * PAGE_ROWS;
        let mut assignments = row["assignments"].take();
        if let Some(rows) = assignments["rows"].as_array_mut() {
            if start != 0 && start >= rows.len() {
                return http::reply(stream, "400 Bad Request", "text/plain", "Invalid page");
            }
            rows.truncate(start + PAGE_ROWS);
            rows.drain(..start);
        }
        payload["assignments"] = assignments;
    } else if part != 0 {
        return http::reply(stream, "400 Bad Request", "text/plain", "Invalid page");
    }
    let body = payload.to_string();
    if body.len() > MAX_RESPONSE || Instant::now() >= deadline {
        return http::reply(
            stream,
            "503 Service Unavailable",
            "text/plain",
            "Snapshot limit",
        );
    }
    http::reply(stream, "200 OK", "application/json", &body)
}

/// One admitted browser request, with no live database snapshot or actor credentials.
pub(super) struct Heartbeat {
    /// Browser connection, closed after this response.
    stream: TcpStream,
    /// Last observed IDs, selected scope and bounded wait preference.
    input: Value,
    /// Includes receiving the request and writing the response.
    deadline: Instant,
}

impl Heartbeat {
    /// Bind one complete request to its response.
    pub(super) fn new(stream: TcpStream, input: Value, deadline: Instant) -> Self {
        Self {
            stream,
            input,
            deadline,
        }
    }

    /// Initial and legacy reads without a requested wait remain immediate.
    pub(super) fn can_wait(&self) -> bool {
        self.input["waitMs"].as_u64().is_some_and(|ms| ms > 0)
    }

    /// Wake on queued edits even before a new publication is available.
    fn wait_interval(&self, checkouts: &[Checkout]) -> Option<Duration> {
        let mut interval = Duration::from_millis(85);
        let unchanged = checkouts.iter().enumerate().all(|(index, c)| {
            let known = &self.input["known"][index];
            let frame = match current_frame(c) {
                Ok(frame) => frame,
                Err(Suspension::Reconciling) if known["status"] == "Current" => {
                    return c.observations.checking_parent();
                }
                Err(reason) => return known["status"] == reason.label(),
            };
            interval = hint_interval(frame.burst_until, interval);
            known["status"]
                .as_str()
                .is_none_or(|status| status == "Current")
                && known["id"] == frame.id
                && (self.input["slot"].as_u64().unwrap_or_default() != index as u64
                    || known["catalog"] == frame.model)
                && known["activityId"] == c.agents.project(None).0
        });
        unchanged.then_some(interval)
    }

    /// Bound a quiet wait within the caller's remaining freshness window.
    pub(super) fn respond(self, checkouts: &[Checkout], expires: Instant) -> io::Result<()> {
        let start = Instant::now();
        let wait = self.input["waitMs"].as_u64().unwrap_or_default().min(1600);
        let end = (start + Duration::from_millis(wait)).min(self.deadline);
        while Instant::now() < end
            && let Some(interval) = self.wait_interval(checkouts)
        {
            let remaining = end.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            self.stream
                .set_read_timeout(Some(remaining.min(interval)))?;
            match self.stream.peek(&mut [0u8; 1]) {
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) => {}
                _ => return Ok(()),
            }
        }
        self.reply(checkouts, false, expires, start.elapsed().as_millis())
    }

    /// Recheck the latest publication after waiting. Hold no locks over I/O.
    pub(super) fn reply(
        self,
        checkouts: &[Checkout],
        graph_only: bool,
        expires: Instant,
        held_ms: u128,
    ) -> io::Result<()> {
        let Self {
            mut stream,
            input,
            deadline,
        } = self;
        let stream = &mut stream;
        let slot = input["slot"].as_u64().unwrap_or_default();
        let rows: Vec<_> = if graph_only {
            vec![]
        } else {
            checkouts
                .iter()
                .enumerate()
                .map(|(index, c)| {
                    summary(
                        c,
                        &input["known"][index],
                        Some(index) == usize::try_from(slot).ok(),
                    )
                })
                .collect()
        };
        let body = workspace_body(rows, held_ms, graph_only);
        if Instant::now() >= expires {
            return Ok(());
        }
        if body.len() > MAX_RESPONSE || Instant::now() >= deadline {
            return http::reply(
                stream,
                "503 Service Unavailable",
                "text/plain",
                "Snapshot limit",
            );
        }
        http::reply(stream, "200 OK", "application/json", &body)
    }
}

/// Keep local reads on the selected snapshot. Only the admitted control
/// checkout may synchronize repository aggregates.
fn token_detail(
    checkout: &Checkout,
    input: &Value,
    budget: &crate::IndexWorkControl,
) -> Result<Value, CliError> {
    use crate::runtime::{
        LiveTokenRead, load_synchronized_repository_token_report, read_synchronized_usage,
    };
    use projectatlas_db::SavingsRange;
    use projectatlas_service::{TokenReport, TokenReportRequest, load_token_report};
    let repository = input["repository"] == true;
    let window = input
        .get("range")
        .map(|range| {
            range
                .as_str()
                .and_then(crate::CoreTokenTrendWindow::parse)
                .ok_or_else(wrong_checkout)
        })
        .transpose()?;
    let mut live = LiveTokenRead {
        identity: &checkout.identity,
        budget,
        missing: Vec::new(),
    };
    if repository && checkout.registration.is_some() {
        return Err(wrong_checkout());
    }
    let mut data = if let Some(days) = input.get("days") {
        let range = match (days.as_u64(), window) {
            (Some(7), None) => SavingsRange::SevenDays,
            (Some(30), None) => SavingsRange::ThirtyDays,
            _ => return Err(wrong_checkout()),
        };
        let report = if repository {
            read_synchronized_usage(
                &checkout.db,
                &checkout.root,
                Some(checkout.project),
                Some(&mut live),
                |store| store.savings_report(range, true),
            )?
        } else {
            let store = checkout.store()?;
            let report = store
                .with_navigation_read_control(budget, || store.savings_report(range, false))?;
            checkout.verify_route()?;
            checkout.verify_store(&store)?;
            report
        };
        let mut data = serde_json::to_value(&report)?;
        data["baseline"] = json!(crate::token_tui::reconciled_without_projectatlas(
            &report.overview
        ));
        data["sources"] = json!(crate::token_tui::savings_source_rows_for_width(
            &report.overview,
            false
        ));
        data
    } else {
        let report = if repository {
            let request = match window {
                Some(window) => TokenReportRequest::RepositoryTrends { window },
                None => TokenReportRequest::RepositoryOverview {
                    benchmark_results: None,
                },
            };
            load_synchronized_repository_token_report(
                &checkout.db,
                &checkout.root,
                Some(checkout.project),
                request,
                Some(&mut live),
            )?
        } else {
            let request = match window {
                Some(window) => TokenReportRequest::Trends {
                    caller_label: None,
                    window,
                },
                None => TokenReportRequest::Overview {
                    caller_label: None,
                    benchmark_results: None,
                },
            };
            let store = checkout.store()?;
            let report = store
                .with_navigation_read_control(budget, || load_token_report(&store, request))?;
            checkout.verify_route()?;
            checkout.verify_store(&store)?;
            report
        };
        match report {
            TokenReport::Overview(report) => serde_json::to_value(report)?,
            TokenReport::Trends(mut report) => {
                // Keep the latest retained periods under the same wire budget as the map.
                let omitted = report.periods.len().saturating_sub(12);
                report.periods.drain(..omitted);
                json!({"trend":report, "omitted":omitted})
            }
        }
    };
    if repository {
        if live.missing.is_empty() {
            data["synchronized_at"] = json!(crate::memory::now()?);
        }
        data["missing"] = json!(live.missing);
    }
    Ok(data)
}

/// Page binding owns its SQLite progress guards. Never nest them under a detail read.
fn diagram_detail(
    checkout: &Checkout,
    store: &crate::AtlasStore,
    input: &Value,
    control: &crate::IndexWorkControl,
) -> Result<Value, CliError> {
    let model = input["model"].as_str().ok_or_else(wrong_checkout)?;
    let frame = verified_frame(checkout, store, model)?;
    if input["id"] != frame.id {
        return Err(wrong_checkout());
    }
    let after: Option<_> = serde_json::from_value(input["after"].clone())?;
    if input["op"] == "reviewOutline" {
        let outline = store.with_navigation_read_control(control, || {
            projectatlas_service::architecture::review_outline(store, after.as_ref())
        })?;
        frame
            .locations
            .lock()
            .map_err(|_error| wrong_checkout())?
            .extend(after.as_ref(), &outline);
        return Ok(serde_json::to_value(outline)?);
    }
    let subjects: Option<Vec<_>> = serde_json::from_value(input["subjects"].clone())?;
    let page = Arc::new(architecture::resolve_page(
        store,
        control,
        after.as_ref(),
        subjects.as_deref(),
    )?);
    if !page.value["digest"].is_string() {
        return Err(wrong_checkout());
    }
    let mut pages = checkout
        .live
        .diagrams
        .lock()
        .map_err(|_error| wrong_checkout())?;
    pages.retain(|entry| {
        entry.id == frame.id && entry.mapping.value["digest"] != page.value["digest"]
    });
    if pages.len() >= 8 {
        pages.remove(0);
    }
    pages.push(Diagram {
        id: frame.id.clone(),
        mapping: Arc::clone(&page),
    });
    drop(pages);
    Ok(page.value.clone())
}

/// Resolve a requested publication against its exact current assignment, or
/// read scoped telemetry independently of the source observer.
pub(super) fn detail(
    stream: &mut TcpStream,
    checkout: &Checkout,
    input: &Value,
    deadline: Instant,
    expires: Instant,
    handoff_key: &[u8; 32],
    pairing: bool,
) -> io::Result<()> {
    let Some(result) = http::while_connected(
        stream,
        deadline,
        expires,
        |control| -> Result<String, CliError> {
            if input["op"] == "tokens" {
                return Ok(token_detail(checkout, input, control)?.to_string());
            }
            let store = checkout.store()?;
            if !store.has_active_read_snapshot() {
                store.begin_index_read_snapshot()?;
            }
            let data = if matches!(input["op"].as_str(), Some("reviewPage" | "reviewOutline")) {
                diagram_detail(checkout, &store, input, control)?
            } else {
                store.with_navigation_read_control(control, || -> Result<Value, CliError> {
                    if input["op"]=="monitor" {
                        let model=input["model"].as_str().ok_or_else(wrong_checkout)?;
                        verified_model(checkout,&store,model)?;
                        let query=serde_json::from_value(input["query"].clone())?;
                        return Ok(serde_json::to_value(projectatlas_service::architecture::monitor::read_monitor(
                            &store,crate::architecture::now()?,&query
                        )?)?);
                    }
                    if input["op"]=="reviewHistory" {
                        use projectatlas_service::architecture::timeline::{review_model_at, review_timeline};
                        let model=input["model"].as_str().ok_or_else(wrong_checkout)?;
                        verified_model(checkout,&store,model)?;
                        if !input["at"].is_null() {
                            if !input["before"].is_null() { return Err(wrong_checkout()); }
                            let at=serde_json::from_value(input["at"].clone())?;
                            let after: Option<_>=serde_json::from_value(input["after"].clone())?;
                            return Ok(serde_json::to_value(review_model_at(&store,at,after)?)?);
                        }
                        if !input["after"].is_null() { return Err(wrong_checkout()); }
                        let before=serde_json::from_value(input["before"].clone())?;
                        return Ok(serde_json::to_value(review_timeline(&store,before)?)?);
                    }
                    if input["op"]=="review" {
                        let model=input["model"].as_str().ok_or_else(wrong_checkout)?;
                        verified_model(checkout,&store,model)?;
                        let subject=serde_json::from_value(input["subject"].clone())?;
                        let review=projectatlas_service::architecture::inspect_review(
                            &store,&subject,None,crate::architecture::now()?
                        )?;
                        if input["revision"]!=json!(review.revision) {
                            return Err(wrong_checkout());
                        }
                        let has_delivery=pairing && store.latest_steering(&review.subject)?.is_some();
                        return Ok(json!({"record":review,"pairing":pairing, "can_decide":review.state.can_decide(),
                            "can_apply":review.can_apply(),"has_delivery":has_delivery}));
                    }
                    let target = serde_json::from_value(input["target"].clone())?;
                    let assignment = serde_json::from_value(input["revision"].clone())?;
                    let revision = store.memory_handoff_revision(&target, assignment)?;
                    // Keep the database-wide sequence out of the browser. Confirm
                    // unchanged content without decoding the publication again.
                    let binding = serde_json::to_vec(&(&target, assignment, revision))?;
                    let stamp = blake3::keyed_hash(handoff_key, &binding).to_hex().to_string();
                    if input["known"] == stamp {
                        return Ok(json!({"stamp":stamp}));
                    }
                    let handoff = store.memory_handoff_projection(&target)?;
                    if handoff.as_ref().map(|h| (h.assignment_revision, h.revision))
                        != revision.map(|id| (assignment,id)) {
                        return Err(wrong_checkout());
                    }
                    let public = handoff.map(|h| json!({
                        "published_at":h.published_at, "attribution":h.attribution, "handoff":h.handoff
                    }));
                    Ok(json!({"stamp":stamp,"handoff":public}))
                })?
            };
            store.finish_index_read_snapshot()?;
            checkout.verify_route()?;
            Ok(data.to_string())
        },
    )?
    else {
        return Ok(());
    };
    if Instant::now() >= expires {
        return Ok(());
    }
    match result {
        Ok(body) if body.len() <= 256 * 1024 && Instant::now() < deadline => {
            http::reply(stream, "200 OK", "application/json", &body)
        }
        _ => http::reply(
            stream,
            "409 Conflict",
            "text/plain",
            "Detail unavailable. Refresh this checkout.",
        ),
    }
}

/// Validate both the saved source and the interpretation the caller saw.
pub(super) fn verified_model(
    checkout: &Checkout,
    store: &crate::AtlasStore,
    model: &str,
) -> Result<std::sync::Arc<architecture::Mapping>, CliError> {
    Ok(Arc::clone(&verified_frame(checkout, store, model)?.catalog))
}

/// Obtain one checked publication, including the assignment revision used for focus.
fn verified_frame(
    checkout: &Checkout,
    store: &crate::AtlasStore,
    model: &str,
) -> Result<Arc<Frame>, CliError> {
    let frame = current_frame(checkout).map_err(|_unverified| wrong_checkout())?;
    if frame.model != model
        || graph::snapshot_id(store, checkout)? != frame.revision
        || !frame.catalog.current(store)?
    {
        return Err(wrong_checkout());
    }
    Ok(frame)
}

/// Confirm the exact diagram target under assignment and publication exclusion.
pub(super) fn verified_target(
    checkout: &Checkout,
    store: &crate::AtlasStore,
    revision: &str,
    view: &str,
    accepts: impl Fn(&Value) -> bool,
) -> bool {
    let Ok(frame) = verified_frame(checkout, store, revision) else {
        return false;
    };
    let matches = |catalog: &architecture::Mapping| {
        catalog.value["model"]["views"]
            .as_array()
            .is_some_and(|views| views.iter().any(|v| v["id"] == view && accepts(v)))
    };
    if matches(&frame.catalog) {
        return true;
    }
    let page = checkout.live.diagrams.lock().ok().and_then(|pages| {
        pages
            .iter()
            .find(|entry| entry.id == frame.id && matches(&entry.mapping))
            .map(|entry| Arc::clone(&entry.mapping))
    });
    page.is_some_and(|mapping| matches!(mapping.current(store), Ok(true)))
}

/// Infrastructure source access is limited to the exact mapped declaration in
/// this checkout. Never admit a general configuration or state-file selector.
pub(super) fn declaration_end(
    checkout: &Checkout,
    revision: &str,
    path: &str,
    resource: &str,
    line: usize,
) -> Option<usize> {
    let frame = checkout.live.latest.lock().ok()?.clone()?;
    if frame.revision != revision || !checkout.observations.still_observed(&frame.stamp) {
        return None;
    }
    let element = frame.catalog.value["model"]["views"]
        .as_array()?
        .iter()
        .filter(|v| v["kind"] == "platform")
        .flat_map(|v| v["elements"].as_array().into_iter().flatten())
        .find(|e| {
            e["source"]["path"] == path
                && e["binding"]["resource"] == resource
                && e["binding"]["line"] == line
        })?;
    usize::try_from(element["binding"]["end"].as_u64()?)
        .ok()
        .filter(|end| *end >= line)
}

#[cfg(test)]
mod tests {
    use super::{
        Checkout, CliError, Duration, IndexRefreshReason, Instant, Mutex, Observer, Suspension,
        Value, observer_budget, refresh, retry_delay, summary,
    };
    use crate::runtime;
    use std::{error::Error, fs, io};

    #[test]
    fn focus_requires_one_current_source_per_view() {
        use serde_json::json;
        let node = json!({"id":"payment","source":{"path":"pay.ts","symbol":"charge"},
            "binding":{"status":"Verified declaration","line":2,"unique":true}});
        let catalog = json!({"model":{"views":[
            {"id":"ambiguous","elements":[node, { "id":"other","source":node["source"],"binding":node["binding"] }]},
            {"id":"flow","elements":[node]},
            {"id":"system","elements":[node]}
        ]}});
        let mut item =
            json!({"stale":false,"event":{"status":"active","file":"pay.ts","symbol":"charge"}});
        super::project_focus(&catalog, &mut item, None);
        assert_eq!(item["ambiguous"], true);
        assert_eq!(
            item["targets"],
            json!([{"view":"flow","node":"payment"},{"view":"system","node":"payment"}])
        );
        for mut absent in [
            json!({"stale":true,"event":item["event"]}),
            json!({"stale":false,"event":{"status":"active","file":"pay.ts"}}),
            json!({"stale":false,"event":{"status":"idle","file":"pay.ts","symbol":"charge"}}),
        ] {
            super::project_focus(&catalog, &mut absent, None);
            assert!(absent["targets"].as_array().is_none_or(Vec::is_empty));
        }
    }

    #[test]
    fn only_a_new_revision_extends_fast_observation() {
        let now = Instant::now();
        let first = super::burst_deadline(true, None, now);
        assert_eq!(super::burst_deadline(false, None, now), None);
        assert_eq!(
            super::burst_deadline(false, first, now + Duration::from_millis(200)),
            first
        );
        let end = now + Duration::from_millis(300);
        assert_eq!(first, Some(end));
        assert_eq!(super::burst_deadline(false, first, end), None);
        assert_eq!(
            super::burst_deadline(true, first, end),
            Some(end + Duration::from_millis(300))
        );
    }

    #[test]
    fn quiet_checks_do_not_drift_or_catch_up_after_a_slow_read() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        for period in 0..100 {
            let base = period * 1480;
            for offset in [10, 32, 500, 1410] {
                assert_eq!(
                    super::quiet_deadline(start, at(base + offset)),
                    at(base + 1480)
                );
            }
            assert_eq!(
                super::quiet_deadline(start, at(base + 1470)),
                at(base + 1540)
            );
        }
        for offset in 0..1480 {
            let confirmed = at(offset);
            let next = super::quiet_deadline(start, confirmed);
            assert!(next >= confirmed + Duration::from_millis(70));
            // Include the maximum peer delay plus a slow, unchanged read.
            let renewed = next + Duration::from_millis(100 + 400);
            assert!(renewed < confirmed + Duration::from_secs(2));
        }
    }

    #[test]
    fn parallel_scan_capacity_is_shared_even_on_one_core() {
        for available in 1usize..=32 {
            for count in 1usize..=4 {
                let (size, workers) = observer_budget(available, count);
                assert!((1..=6).contains(&workers));
                assert!(count.div_ceil(size) * workers <= available.saturating_sub(1).max(1));
            }
        }
        assert_eq!(observer_budget(1, 4), (4, 1));
        assert_eq!(observer_budget(16, 2), (1, 6));
    }

    #[test]
    fn only_a_racing_save_gets_one_prompt_recheck() {
        use IndexRefreshReason::{
            DependencyClosureLimit, PathsChanged, PolicyDrift, SourceChanged,
        };
        let refusal = |reason| Suspension::Refresh(reason, runtime::IndexRefreshScope::Full);
        let mut retries = 0;
        assert_eq!(
            retry_delay(true, refusal(SourceChanged), &mut retries),
            (Suspension::Reconciling, 100)
        );
        assert_eq!(retries, 0);
        for delay in [1500, 3000, 6000, 12000, 24000, 24000] {
            assert_eq!(
                retry_delay(false, refusal(SourceChanged), &mut retries),
                (refusal(SourceChanged), delay)
            );
        }
        for reason in [DependencyClosureLimit, PathsChanged, PolicyDrift] {
            assert_eq!(
                retry_delay(true, refusal(reason), &mut 0),
                (refusal(reason), 1500)
            );
        }
    }

    /// Propagate fixture failures alongside the violated invariant.
    fn require(ok: bool, message: &str) -> io::Result<()> {
        if ok {
            Ok(())
        } else {
            Err(io::Error::other(message))
        }
    }

    // The observer watches the parent as well. Keep it private to the fixture.
    fn source_root(temp: &tempfile::TempDir) -> io::Result<std::path::PathBuf> {
        let root = temp.path().canonicalize()?.join("checkout");
        fs::create_dir_all(root.join(".projectatlas"))?;
        fs::write(root.join("source.rs"), "fn original() {}\n")?;
        Ok(root)
    }

    /// One real publication with independently controlled files and an admitted observer.
    fn observed_checkout(root: std::path::PathBuf) -> Result<Checkout, Box<dyn Error>> {
        let db = root.join(crate::DEFAULT_DB_PATH);
        let mut store = runtime::open_atlas_store_for_project(&db, &root)?;
        let plan = runtime::ScanRuntimePlan::for_path(None, &root, None)?;
        runtime::run_scan_pipeline(
            &mut store,
            &plan,
            &runtime::SymbolBuildOptions::new(runtime::MAX_SYMBOL_FILE_BYTES, Some(1), None),
        )?;
        let checkout = Checkout {
            project: store
                .project_instance_id()?
                .ok_or_else(super::wrong_checkout)?,
            identity: store
                .session_database_file_identity()
                .ok_or_else(super::wrong_checkout)?,
            root,
            db,
            config: None,
            registration: None,
            observations: crate::SourceObservationRegistry::default(),
            agents: crate::center::host::Agents::default(),
            inbox: crate::center::host::Inbox::default(),
            live: super::Publication::default(),
        };
        drop(store);
        Ok(checkout)
    }

    #[test]
    fn progress_only_reuses_mapping_and_rekeys_permissions() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = source_root(&temp)?;
        let path = "openspec/changes/reader/tasks.md";
        fs::create_dir_all(root.join("openspec/changes/reader"))?;
        fs::write(root.join(path), "- [ ] 1.1 Test reader\n")?;
        fs::write(
            root.join("atlas.architecture.json"),
            r#"{"version":1,"root_view":"system","views":[{"id":"system","title":"Reader","kind":"system","elements":[{"id":"reader","label":"Read","source":{"path":"source.rs"}}],"edges":[]}]}"#,
        )?;
        let checkout = observed_checkout(root)?;
        let read = |previous: Option<&super::Frame>| {
            checkout.observations.release_idle_observers();
            refresh(
                &checkout,
                Instant::now() + Duration::from_secs(15),
                previous,
                1,
            )
        };
        let initial = read(None)?;
        require(
            initial.catalog.value["status"] == "Mapped",
            "initial mapping unavailable",
        )?;
        fs::write(checkout.root.join(path), "- [x] 1.1 Test reader\n")?;
        let done = read(Some(&initial))?;
        require(
            initial.stamp.generation.checked_next() == Some(done.stamp.generation)
                && initial.model != done.model,
            "checklist authorization was not renewed",
        )?;
        require(
            checkout
                .store()?
                .unassigned_review_paths(None, 1)?
                .is_empty(),
            "checkbox requested a review",
        )?;
        require(
            std::sync::Arc::ptr_eq(&initial.catalog, &done.catalog),
            "rebound isolated edit",
        )?;
        let publish = || -> Result<(), CliError> {
            drop(runtime::open_fresh_atlas_store_for_project(
                &checkout.db,
                &checkout.root,
                None,
            )?);
            Ok(())
        };
        fs::write(checkout.root.join(path), "- [ ] 1.1 Test reader\n")?;
        publish()?;
        let external = read(Some(&done))?;
        require(
            external.model != done.model
                && std::sync::Arc::ptr_eq(&external.catalog, &done.catalog),
            "missed independent task publication",
        )?;

        // A task publication cannot conceal a source publication the Center missed.
        fs::write(checkout.root.join("source.rs"), "fn revised() {}\n")?;
        publish()?;
        fs::write(checkout.root.join(path), "- [x] 1.1 Test reader\n")?;
        publish()?;
        let skipped = read(Some(&external))?;
        require(
            !std::sync::Arc::ptr_eq(&external.catalog, &skipped.catalog)
                && external.catalog.value["digest"] != skipped.catalog.value["digest"],
            "reused after skipped edit",
        )?;
        fs::write(
            checkout.root.join(path),
            "- [x] 1.1 Test [reader](../../../source.rs)\n",
        )?;
        let linked = read(Some(&skipped))?;
        require(
            !std::sync::Arc::ptr_eq(&linked.catalog, &skipped.catalog)
                && checkout
                    .store()?
                    .unassigned_review_paths(None, 10)?
                    .iter()
                    .any(|change| change.path == path),
            "lost new documentation link",
        )?;
        Ok(())
    }

    fn notify_source_change(checkout: &Checkout) -> Result<(), CliError> {
        checkout.observations.inject_test_event(
            &checkout.db,
            &checkout.root,
            checkout.config.as_deref(),
            notify::Event::new(notify::EventKind::Modify(notify::event::ModifyKind::Any))
                .add_path(checkout.root.join("source.rs")),
        )
    }

    // A native notification can race any reader. Recheck only a successful
    // publication and reject a different one, even if it is current.
    fn current_summary(
        observer: &mut Observer<'_>,
        admission: &Mutex<()>,
        expires: Instant,
        known: &Value,
        selected: bool,
    ) -> io::Result<Value> {
        let checkout = observer.checkout;
        let read = || summary(checkout, known, selected);
        let frame = observer
            .previous
            .clone()
            .ok_or_else(|| io::Error::other("missing verified frame"))?;
        let mut view = read();
        for _ in 0..3 {
            if view["status"] == "Current" {
                break;
            }
            require(
                view["status"] == "Reconciling"
                    && view["id"].is_null()
                    && view["catalog"].is_null()
                    && view["activity"].is_null(),
                "unverified frame exposed",
            )?;
            observer.next = Instant::now();
            observer.tick(
                admission,
                |prior, limit| refresh(checkout, expires, prior, limit),
                1,
            );
            require(
                observer
                    .previous
                    .as_ref()
                    .is_some_and(|next| next.id == frame.id),
                "publication changed during recheck",
            )?;
            view = read();
        }
        require(
            view["status"] == "Current" && view["id"] == frame.id,
            "publication unavailable",
        )?;
        Ok(view)
    }

    #[test]
    fn readers_and_telemetry_reuse_the_observed_model() -> Result<(), Box<dyn Error>> {
        use projectatlas_core::telemetry::usage_from_text;
        use std::sync::Arc;
        let temp = tempfile::tempdir()?;
        let root = source_root(&temp)?;
        let checkout = observed_checkout(root)?;
        let mut observer = Observer::new(&checkout, Instant::now());
        let admission = Mutex::new(());
        let expires = Instant::now() + Duration::from_secs(30);
        let verify =
            |prior: Option<&super::Frame>, workers| refresh(&checkout, expires, prior, workers);
        let revisions = || -> Result<_, CliError> {
            let store = checkout.store()?;
            Ok((
                store.review_revision()?,
                store.memory_store_state()?.sequence,
                store.worktree_usage_version()?,
            ))
        };
        let before = revisions()?;
        summary(&checkout, &Value::Null, false);
        observer.tick(&admission, verify, 1);
        let first = observer
            .previous
            .clone()
            .ok_or_else(super::wrong_checkout)?;
        require(
            first.work.exact_verifications > 0,
            "missing initial verification",
        )?;
        notify_source_change(&checkout)?;
        let selected = current_summary(&mut observer, &admission, expires, &Value::Null, true)?;
        require(
            !selected["catalog"].is_null(),
            "selection did not load the catalog",
        )?;
        let mut known = selected.clone();
        known["catalog"] = selected["model"].clone();
        let second = current_summary(&mut observer, &admission, expires, &known, true)?;
        require(
            second["id"] == selected["id"]
                && second["catalog"].is_null()
                && second["activity"].is_null(),
            "unchanged tab fetched another projection",
        )?;
        // Ask for the activity delta alone, then verify both a quiet tick and a telemetry wake.
        known["activityId"] = Value::Null;
        let delta = current_summary(&mut observer, &admission, expires, &known, false)?;
        require(
            delta["activity"].is_array() && delta["catalog"].is_null(),
            "activity reloaded the diagram",
        )?;
        // The late notification changes the verified epoch, not the catalog.
        let mut confirmed = observer
            .previous
            .clone()
            .ok_or_else(super::wrong_checkout)?;
        require(
            confirmed.stamp.epoch > first.stamp.epoch
                && confirmed.stamp.generation == first.stamp.generation
                && Arc::ptr_eq(&confirmed.catalog, &first.catalog),
            "notification did not reverify the same catalog",
        )?;
        for usage in [false, true] {
            if usage {
                let store = runtime::open_atlas_store_for_project(&checkout.db, &checkout.root)?;
                store.record_usage(&usage_from_text(
                    "reader",
                    "atlas_overview",
                    None,
                    None,
                    "fn original() {}",
                    "overview",
                ))?;
            }
            observer.next = Instant::now();
            observer.tick(&admission, verify, 1);
            let current = observer
                .previous
                .as_ref()
                .ok_or_else(super::wrong_checkout)?;
            require(
                !Arc::ptr_eq(current, &confirmed)
                    && Arc::ptr_eq(&current.catalog, &first.catalog)
                    && current.stamp == confirmed.stamp
                    && current.id == first.id,
                "observer rebuilt the model",
            )?;
            confirmed = Arc::clone(current);
            let work = current.work;
            require(
                work.exact_verifications == 0
                    && work.filesystem_entries == 0
                    && work.filesystem_bytes == 0
                    && work.decoded_nodes == 0,
                "repeated source work",
            )?;
            let (reviews, memory, tokens) = revisions()?;
            require(
                (reviews, memory) == (before.0, before.1) && (tokens != before.2) == usage,
                "unexpected review, memory or usage write",
            )?;
        }
        fs::write(checkout.root.join("source.rs"), "fn changed() {}\n")?;
        checkout.observations.release_idle_observers();
        observer.next = Instant::now();
        observer.tick(&admission, verify, 1);
        let changed = observer
            .previous
            .as_ref()
            .ok_or_else(super::wrong_checkout)?;
        require(
            changed.work.exact_verifications > 0
                && changed.stamp.generation != first.stamp.generation
                && !Arc::ptr_eq(&changed.catalog, &first.catalog),
            "missed saved source",
        )?;
        Ok(())
    }

    #[test]
    fn observer_withholds_failed_frame_and_recovers_while_peer_is_busy()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = source_root(&temp)?;
        let checkout = observed_checkout(root)?;
        let expires = Instant::now() + Duration::from_secs(20);
        let mut observer = Observer::new(&checkout, Instant::now());
        let admission = Mutex::new(());
        let read = || summary(&checkout, &Value::Null, true);
        let verify =
            |prior: Option<&super::Frame>, workers| refresh(&checkout, expires, prior, workers);
        let current = |observer: &mut Observer<'_>| {
            current_summary(observer, &admission, expires, &Value::Null, true)
        };
        read();
        observer.tick(&admission, verify, 1);
        let original = current(&mut observer)?;
        let refuse = |reason| {
            Err(CliError::RefreshRequired(Box::new(
                runtime::IndexRefreshRequired {
                    project_root: None,
                    worktree: None,
                    status: runtime::IndexReadStatus::RefreshRequired,
                    reason,
                    scope: runtime::IndexRefreshScope::Full,
                    changed: 1,
                    added: 0,
                    removed: 0,
                    modified: 1,
                    sample_paths: vec!["source.rs".into()],
                },
            )))
        };
        observer.next = Instant::now();
        observer.tick(
            &admission,
            |_, _| refuse(IndexRefreshReason::SourceChanged),
            1,
        );
        let pending = read();
        require(pending["status"] == "Reconciling", "missed retry")?;
        require(
            pending["id"].is_null() && pending["catalog"].is_null(),
            "stale mapping presented as current",
        )?;
        require(
            checkout
                .live
                .latest
                .lock()
                .is_ok_and(|f| f.as_ref().is_some_and(|last| last.id == original["id"])),
            "previous publication lost",
        )?;
        require(
            observer.next <= Instant::now() + Duration::from_millis(100),
            "late retry",
        )?;
        fs::write(checkout.root.join("source.rs"), "fn updated() {}\n")?;
        let peer = admission
            .lock()
            .map_err(|_poisoned| io::Error::other("peer lock"))?;
        observer.next = Instant::now();
        observer.tick(
            &admission,
            |prior, limit| {
                if prior.is_some() || limit != 1 {
                    return Err(super::wrong_checkout());
                }
                verify(prior, limit)
            },
            6,
        );
        let recovered = observer
            .previous
            .as_ref()
            .ok_or_else(|| io::Error::other("missing retry frame"))?;
        let revision = recovered.revision.clone();
        require(original["revision"] != revision, "retry missed edit")?;
        let deadline = recovered.confirmed + Duration::from_millis(300);
        require(
            recovered.burst_until == Some(deadline),
            "retry missed fast window",
        )?;
        // A second notification for the same save may arrive after publication.
        notify_source_change(&checkout)?;
        let pending = read();
        require(
            pending["status"] == "Reconciling" && pending["id"].is_null(),
            "unverified retry presented as current",
        )?;
        let updated = current(&mut observer)?;
        drop(peer);
        require(
            updated["revision"] == revision,
            "late notification changed the revision",
        )?;
        require(
            observer.previous.as_ref().is_some_and(|frame| {
                frame.burst_until == (frame.confirmed < deadline).then_some(deadline)
            }),
            "unchanged confirmation extended fast window",
        )?;
        for status in ["Reconciling", "Refresh required"] {
            observer.next = Instant::now();
            observer.tick(
                &admission,
                |_, _| refuse(IndexRefreshReason::SourceChanged),
                1,
            );
            require(read()["status"] == status, "incorrect repeated refusal")?;
        }
        observer.next = Instant::now();
        observer.tick(&admission, verify, 1);
        current(&mut observer)?;
        observer.next = Instant::now();
        observer.tick(
            &admission,
            |_, _| refuse(IndexRefreshReason::PolicyDrift),
            1,
        );
        let stopped = read();
        require(
            stopped["status"] == "Refresh required"
                && stopped["reason"] == "policy_drift"
                && stopped["scope"] == "full"
                && !stopped.to_string().contains("source.rs"),
            "policy drift requires a safe, scoped recovery hint",
        )?;
        Ok(())
    }
}
