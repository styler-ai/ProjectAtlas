//! Keep one conditional read schedule per authorized issue. No tracker credentials,
//! response bodies or browser state survive a fetch.

use super::{ChecklistState, Task, TaskBoard, tasks};
use projectatlas_core::memory::MemoryIssue;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// Host transport response. Authentication never crosses this boundary.
#[derive(Deserialize)]
#[serde(tag = "result", rename_all = "snake_case", deny_unknown_fields)]
pub enum Reply {
    /// Fresh metadata and the bounded raw Markdown body, consumed once.
    Issue {
        /// The tracker owns issue status.
        state: IssueState,
        /// Conditional validator for this credential and issue only.
        etag: Option<String>,
        /// Used only to compare visible mirrors of local tasks.
        body: String,
        /// A successful response may spend the last API request.
        retry_after: Option<u32>,
    },
    /// A valid conditional read confirmed the previous metadata.
    Unchanged {
        /// A conditional response can also exhaust the quota.
        retry_after: Option<u32>,
    },
    /// Transient network failure or rate limit.
    Unavailable {
        /// Minimum wait requested by the server, in seconds.
        retry_after: Option<u32>,
    },
    /// Access was refused or the issue vanished. Drop cached metadata.
    Denied,
}

/// Only actual issues are admitted. A pull request cannot satisfy this contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueState {
    /// Active issue.
    Open,
    /// Historical issue. Its checklist is no longer live.
    Closed,
}

/// A browser may display history after transport failure but never after revocation.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    /// Explicit approval has not produced a response yet.
    #[default]
    Waiting,
    /// The latest conditional read succeeded.
    Current,
    /// A failed read retained the last known state.
    Offline,
    /// No access to this resource.
    Denied,
}

/// Comparison of two explicit sources. The remote body never overrides local work.
#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mirror {
    /// The same local task identities, labels and checkmarks.
    Matches,
    /// A visible issue checklist differs or is missing.
    Conflict,
    /// Incomplete local sources, absent mapping or a historical issue.
    Unknown,
}

/// Safe visible metadata only. Link identity comes from the current assignment.
#[derive(Serialize)]
pub struct Status {
    /// Latest transport result.
    pub availability: Availability,
    /// Last confirmed issue state if known.
    pub state: Option<IssueState>,
    /// Last successful check, in epoch seconds.
    pub checked_at: Option<u64>,
    /// Independent of issue state, agent claims and test results.
    pub mirror: Mirror,
    /// Remaining delay before the next automatic fetch.
    pub retry_in: u64,
}

/// A host-only conditional request. Both launch and delivery require active authorization.
#[derive(Serialize)]
pub struct Fetch {
    /// A delayed response cannot substitute for a newer attempt.
    pub attempt: u32,
    /// Send only to the same issue and host identity.
    pub etag: Option<String>,
}

/// Durable task identities without retaining remote prose between requests.
fn digest<'a>(rows: impl Iterator<Item = &'a Task>) -> Option<blake3::Hash> {
    let mut buffer = blake3::Hasher::new();
    let mut found = false;
    for row in rows {
        found = true;
        buffer.update(&[u8::from(row.done)]);
        buffer.update(row.id.as_bytes());
        buffer.update(b" ");
        buffer.update(row.label.as_bytes());
        buffer.update(b"\n");
    }
    found.then(|| buffer.finalize())
}

/// One bounded in-memory source per authorized identity and issue.
pub struct Tracker {
    /// Immutable, repository-qualified identity for this host credential.
    issue: MemoryIssue,
    /// Monotonic counter for this grant.
    attempt: u32,
    /// Abandon a stalled transport after its deadline.
    pending: Option<Instant>,
    /// Next permitted automatic poll.
    next: Option<Instant>,
    /// A manual request cannot bypass the server's minimum delay.
    throttled: bool,
    /// Exponential backoff independent of server minimums.
    failures: u8,
    /// Current availability of the read channel.
    availability: Availability,
    /// Opaque conditional validator.
    etag: Option<String>,
    /// Last successfully confirmed state and local observation time.
    last: Option<(IssueState, u64)>,
    /// Check only the corresponding local owner slice.
    mirror: Option<blake3::Hash>,
}

impl Tracker {
    /// A bare issue number cannot authorize tracker access.
    #[must_use]
    pub fn new(issue: MemoryIssue) -> Option<Self> {
        issue.repository.as_ref()?;
        Some(Self {
            issue,
            attempt: 0,
            pending: None,
            next: None,
            throttled: false,
            failures: 0,
            availability: Availability::Waiting,
            etag: None,
            last: None,
            mirror: None,
        })
    }

    /// The exact resource used for request coalescing.
    #[must_use]
    pub fn issue(&self) -> &MemoryIssue {
        &self.issue
    }

    /// Expire a lost delivery even when the host can no longer reach the Center.
    pub fn revision(&mut self, now: Instant) -> u32 {
        if self.pending.is_some_and(|until| now >= until) {
            self.failed(now, 0);
        }
        self.attempt - u32::from(self.pending.is_some())
    }

    /// Release a hidden or revoked reader's reservation without recording a failure.
    pub fn cancel(&mut self) {
        self.pending = None;
    }

    /// Reserve at most one read. Refresh may bypass a healthy interval, never throttling.
    pub fn begin(&mut self, now: Instant, refresh: bool) -> Option<Fetch> {
        self.revision(now);
        if self.pending.is_some()
            || self.availability == Availability::Denied
            || self
                .next
                .is_some_and(|at| at > now && (!refresh || self.throttled || self.failures != 0))
        {
            return None;
        }
        self.attempt = self.attempt.checked_add(1)?;
        self.pending = Some(now + Duration::from_secs(15));
        Some(Fetch {
            attempt: self.attempt,
            etag: self.etag.clone(),
        })
    }

    /// Apply both server and local waiting periods before permitting another fetch.
    fn failed(&mut self, now: Instant, minimum: u32) {
        self.pending = None;
        self.availability = Availability::Offline;
        self.failures = self.failures.saturating_add(1).min(4);
        let seconds = (60_u32 << (self.failures - 1)).min(300).max(minimum);
        self.next = Some(now + Duration::from_secs(u64::from(seconds)));
    }

    /// Accept only a live attempt. Stale and duplicate completions do nothing.
    #[must_use]
    pub fn finish(&mut self, attempt: u32, now: Instant, epoch: u64, reply: Reply) -> bool {
        if self.attempt != attempt || self.pending.is_none_or(|until| now >= until) {
            return false;
        }
        self.pending = None;
        let (state, wait) = match reply {
            Reply::Issue {
                state,
                etag,
                body,
                retry_after,
            } if body.len() <= 192 * 1024 => {
                self.etag = etag.filter(|v| {
                    !v.is_empty() && v.len() <= 512 && v.bytes().all(|b| b.is_ascii_graphic())
                });
                self.mirror = if state == IssueState::Open {
                    tasks(&body, true).and_then(|rows| digest(rows.iter()))
                } else {
                    None
                };
                (Some(state), retry_after.unwrap_or_default())
            }
            Reply::Unchanged { retry_after } if self.etag.is_some() => (
                self.last.map(|(state, _)| state),
                retry_after.unwrap_or_default(),
            ),
            Reply::Denied => {
                self.etag = None;
                self.last = None;
                self.mirror = None;
                self.next = None;
                self.availability = Availability::Denied;
                return true;
            }
            Reply::Unavailable { retry_after } => {
                self.failed(now, retry_after.unwrap_or_default());
                return true;
            }
            _ => (None, 0),
        };
        if let Some(state) = state {
            self.throttled = wait > 0;
            self.next = Some(now + Duration::from_secs(u64::from(wait.max(60))));
            self.failures = 0;
            self.availability = Availability::Current;
            self.last = Some((state, epoch));
        } else {
            self.failed(now, 0);
        }
        true
    }

    /// Reconcile again on local changes even if the tracker is offline.
    #[must_use]
    pub fn status(&self, now: Instant, board: &TaskBoard) -> Option<Status> {
        if !board.issues.contains(&self.issue) {
            return None;
        }
        let state = self.last.map(|(state, _)| state);
        let mut mirror = Mirror::Unknown;
        if state == Some(IssueState::Open)
            && !board.truncated
            && let Some(local) = digest(
                board
                    .changes
                    .iter()
                    .filter(|list| list.state == ChecklistState::Current)
                    .flat_map(|list| list.rows.iter())
                    .filter(|row| row.issue.as_ref() == Some(&self.issue)),
            )
        {
            mirror = if self.mirror == Some(local) {
                Mirror::Matches
            } else {
                Mirror::Conflict
            };
        }
        Some(Status {
            availability: self.availability,
            state,
            checked_at: self.last.map(|(_, epoch)| epoch),
            mirror,
            retry_in: self
                .next
                .map_or(0, |at| at.saturating_duration_since(now).as_secs()),
        })
    }
}
