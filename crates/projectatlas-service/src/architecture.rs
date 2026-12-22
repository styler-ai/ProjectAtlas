//! Architecture review policy shared by headless commands and the live Center.
//! The caller verifies saved-source freshness and establishes authority before entry.

use crate::{
    ServiceResult, revalidate_selected_project_binding, selected_project_binding,
    with_index_read_snapshot,
};
use projectatlas_core::architecture::{
    AssessmentOutcome, Boundary, Disposition, EvidenceRole, ReviewAction, ReviewEvent,
    ReviewRequest, ReviewScope, Reviewer,
};
use projectatlas_core::graph::ProjectInstanceId;
use projectatlas_core::memory::{
    MemoryAssignmentProjection, MemoryAssignmentSelector, MemoryContractError, MemoryKey,
    MemoryReference, MemoryRevision, MemorySourcePath,
};
use projectatlas_core::{IndexGeneration, IndexWorkControl, NodeKind, Purpose, PurposeStatus};
use projectatlas_db::architecture::{ChangedPath, ReviewImpact, ReviewPublication};
use projectatlas_db::{AtlasStore, DbError, RepositoryGraphReadBudget};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

/// Findings and observations over the same authored checkout state.
pub mod monitor;
/// Scoped approvals, delivery and verification.
pub mod steering;
/// Historical authored changes in the local operator workspace.
pub mod timeline;

#[cfg(test)]
mod tests;

/// A navigation lead, never an inferred component or assessment.
#[derive(Serialize)]
pub struct StartingPoint {
    /// Exact saved file in the pinned checkout.
    pub path: String,
    /// Approved responsibility only.
    pub purpose: Option<String>,
    /// Count samples keep per-family truncation visible.
    pub links: Vec<projectatlas_core::RankedConnectionCount>,
}

/// Sample code and documents independently so one role cannot crowd out the other.
/// The caller pins a current snapshot and installs the navigation read deadline.
///
/// # Errors
/// Returns a storage or graph error if the selected evidence cannot be verified.
pub fn starting_points(
    store: &AtlasStore,
    role: projectatlas_core::language::ContentClassification,
) -> ServiceResult<Vec<StartingPoint>> {
    use projectatlas_core::language::ContentClassification::{Documentation, Source};
    const LIMIT: u32 = 4;
    let query = match role {
        Source => "entry main startup server",
        Documentation => "readme architecture decision contract",
        _ => return Ok(Vec::new()),
    };
    let page = store.file_content_classification_page(role, None, LIMIT)?;
    if page.rows.is_empty() {
        return Ok(Vec::new());
    }
    let mut paths = Vec::new();
    if page.truncated {
        // Bound both the ranking and the fallback. No paging through every other
        // file when a large checkout has only a handful of documents.
        let candidates = store.load_ranked_nodes(query, NodeKind::File, None, 24, 0)?;
        let roles = crate::file_content_classifications_by_path(
            store,
            candidates.iter().map(|n| n.node.path.clone()),
        )?;
        paths.extend(
            candidates
                .into_iter()
                .map(|n| n.node.path)
                .filter(|path| roles.get(path) == Some(&role))
                .take(LIMIT as usize),
        );
    }
    for row in page.rows {
        if paths.len() == LIMIT as usize {
            break;
        }
        if !paths.contains(&row.path) {
            paths.push(row.path);
        }
    }
    let nodes = store.load_nodes_by_paths(&paths)?;
    let rows = crate::ranked_nodes_with_reasons(store, query, nodes)?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let purpose = row.node.purpose;
            StartingPoint {
                path: row.node.node.path,
                purpose: if purpose.status == PurposeStatus::Approved {
                    purpose.purpose
                } else {
                    None
                },
                links: row.connection_counts,
            }
        })
        .collect())
}

/// An abandoned review is available to another agent after this many seconds.
const CLAIM_SECONDS: i64 = 900;
/// Keep both verified source input and rendered evidence references bounded per question.
const MAX_EVIDENCE: usize = 32;
/// Maximum control subjects per non-diagram page.
const SUBJECT_LIMIT: u8 = 24;
/// At most two additional source bindings per primary relationship.
const DIAGRAM_LIMIT: u8 = 16;

/// A refused transition leaves the caller's draft available for correction.
#[derive(Clone, Copy, Debug, Eq, Error, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewError {
    /// Retry identifiers cannot be reused across authors or operations.
    #[error("request ID is already bound to another operation")]
    RequestReused,
    /// The stored or submitted payload failed a size or integrity check.
    #[error("invalid architecture review record")]
    InvalidRecord,
    /// Caller is not authorized for this operation.
    #[error("review operation is outside the admitted role or checkout")]
    OutsideScope,
    /// Scope lacks a supported position or bounded, grounded references.
    #[error("use distinct indexed evidence and existing, acyclic component references")]
    InvalidScope,
    /// A subject has no proposed scope.
    #[error("architecture subject is unknown; inspect the current model")]
    UnknownSubject,
    /// The requested revision or its supporting history is absent.
    #[error("the requested historical revision is unavailable")]
    HistoryGap,
    /// Retired identities remain reserved in history.
    #[error("subject retired; inspect its history and use a new ID for a different responsibility")]
    Retired,
    /// Removing this subject would leave dangling containment or relationships.
    #[error("move or retire child components and connections first")]
    Referenced,
    /// Reopen the current evidence and compare the retained draft.
    #[error("review or evidence changed; refresh the scope before resubmitting")]
    Stale,
    /// Another worker holds this question.
    #[error("a reviewer already holds the current evidence")]
    Claimed,
    /// No current assessment can be published by this assignment.
    #[error("claim is missing, expired or belongs to another assignment")]
    ClaimRequired,
    /// A required earlier transition is absent.
    #[error("review action does not match the current assessment and decision")]
    InvalidTransition,
    /// Successful verification requires checks covering the declared tests.
    #[error("verification must identify the scoped tests that ran")]
    CheckCoverage,
}

/// Established by a trusted local or paired transport, never decoded from an action.
#[derive(Clone, Copy, Debug)]
pub enum ReviewAuthority<'a> {
    /// Host-bound agent acting at a material checkpoint.
    Agent(&'a Reviewer),
    /// Operator-confirmed decision for this specific request.
    Architect,
    /// Trusted check outcome for this specific scope.
    Verifier,
}

/// What needs attention now. Prior assessment, decision and verification stay individually readable.
#[derive(Clone, Copy, Debug, serde::Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewState {
    /// At least one reference no longer resolves.
    MissingEvidence,
    /// First interpretation is pending.
    Pending,
    /// A previous interpretation no longer covers the evidence or question.
    NeedsReassessment,
    /// An admitted agent holds a live claim.
    InReview,
    /// An agent explained the design without reporting a problem.
    Observed,
    /// A current assessment awaits explicit judgment.
    AwaitingDecision,
    /// Accepted scope lacks passing verification.
    AwaitingVerification,
    /// The latest check failed.
    Failed,
    /// Both acceptance and scoped verification exist.
    Verified,
    /// Operator recorded an exception.
    Exception,
    /// Operator deferred the concern.
    Deferred,
    /// Operator dismissed the concern.
    Dismissed,
}

impl ReviewState {
    /// Settled decisions are revisited when their evidence changes.
    fn outstanding(self) -> bool {
        !matches!(
            self,
            Self::Verified | Self::Exception | Self::Deferred | Self::Dismissed | Self::Observed
        )
    }

    /// An architect may decide only a current assessment or a failed check.
    #[must_use]
    pub const fn can_decide(self) -> bool {
        matches!(self, Self::AwaitingDecision | Self::Failed)
    }
}

/// Versioned inspection result, including an explicit incomplete-coverage state.
#[derive(Debug, Serialize)]
pub struct ReviewDetail {
    /// Checkout that owns this evidence.
    pub project_instance: ProjectInstanceId,
    /// Stable subject identity.
    pub subject: MemoryKey,
    /// Current publication, independent of assessment freshness.
    pub generation: IndexGeneration,
    /// Last change to this subject only.
    pub revision: MemoryRevision,
    /// Content and purpose revision for the selected scope only.
    pub evidence_revision: MemoryKey,
    /// Most recent scoped change, independently of whether it has since been reviewed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub impact: Option<ReviewImpact>,
    /// Exact number of absent or unverified file references.
    pub missing: usize,
    /// Current action needed at this revision.
    pub state: ReviewState,
    /// Latest proposal, claim, assessment, decision and checks where present.
    pub events: Vec<ReviewEvent>,
}

/// Resolve a proposed component and its parent without relying on titles or filenames.
fn parent(store: &AtlasStore, key: &MemoryKey) -> ServiceResult<Option<MemoryKey>> {
    for event in store.current_review(key)? {
        if let ReviewAction::Propose {
            scope:
                ReviewScope {
                    boundary: Boundary::Component { parent },
                    ..
                },
        } = event.request.change
        {
            return Ok(parent);
        }
    }
    Err(ReviewError::InvalidScope.into())
}

/// Check proposed ownership before publication, including existing ancestors.
fn validate_scope(
    store: &AtlasStore,
    subject: &MemoryKey,
    scope: &ReviewScope,
) -> ServiceResult<()> {
    if scope.evidence.is_empty()
        || scope.evidence.len() > MAX_EVIDENCE
        || scope
            .evidence
            .iter()
            .enumerate()
            .any(|(i, item)| scope.evidence[..i].contains(item))
    {
        return Err(ReviewError::InvalidScope.into());
    }
    match &scope.boundary {
        Boundary::Component { parent: owner } => {
            let mut ancestor = owner.clone();
            for _ in 0..64 {
                let Some(key) = ancestor else { return Ok(()) };
                if &key == subject {
                    return Err(ReviewError::InvalidScope.into());
                }
                ancestor = parent(store, &key)?;
            }
            Err(ReviewError::InvalidScope.into())
        }
        Boundary::Relationship { from, to } => {
            if from == to || subject == from || subject == to {
                return Err(ReviewError::InvalidScope.into());
            }
            parent(store, from)?;
            parent(store, to)?;
            Ok(())
        }
    }
}

impl ReviewDetail {
    /// Limit a paired reader to one approved summary within its active assignment.
    ///
    /// # Errors
    /// Refuses an expired assignment or evidence beyond its authorized scope.
    pub fn shared_summary(
        self,
        store: &AtlasStore,
        agent: &Reviewer,
    ) -> ServiceResult<ReviewSummary> {
        require_scope(
            store,
            agent,
            proposed_scope(&self.events).ok_or(DbError::ReviewInvalid)?,
        )?;
        self.summary()
    }

    /// Keep assessment and decision text out of lists and maps.
    fn summary(self) -> ServiceResult<ReviewSummary> {
        let scope = proposed_scope(&self.events).ok_or(DbError::ReviewInvalid)?;
        let source = scope
            .evidence
            .first()
            .ok_or(DbError::ReviewInvalid)?
            .path
            .clone();
        let claim_until = self.claim_until();
        Ok(ReviewSummary {
            can_apply: self.can_apply(),
            subject: self.subject,
            title: scope.title.clone(),
            boundary: scope.boundary.clone(),
            source,
            claim_until,
            revision: self.revision,
            evidence_revision: self.evidence_revision,
            state: self.state,
        })
    }

    /// Expiry is derived once from the current claim, never from a reader's first visit.
    fn claim_until(&self) -> Option<i64> {
        self.events
            .last()
            .filter(|_| self.state == ReviewState::InReview)
            .map(|event| event.recorded_at.saturating_add(CLAIM_SECONDS))
    }
}

/// Snapshot guard for short conditional writes. A later *unrelated* publication only requires
/// another read, never a new assessment when the scoped evidence is the same.
fn publication(store: &AtlasStore) -> ServiceResult<ReviewPublication> {
    Ok(ReviewPublication {
        generation: store
            .repository_graph_generation()?
            .ok_or(DbError::GraphPublicationUnavailable)?,
        purposes: store.authored_purpose_revision()?,
        reviews: store.review_revision()?,
    })
}

/// Several roles may refer to a single file.
fn evidence_paths(scope: &ReviewScope) -> Vec<String> {
    scope
        .evidence
        .iter()
        .map(|item| item.path.path().as_str())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// Path to content hash and reviewed responsibility, independent of checkout identity.
type VerifiedFiles = BTreeMap<String, (String, Option<Purpose>)>;

/// Only published files with a verified hash can support an interpretation.
fn evidence_files(
    store: &AtlasStore,
    project: ProjectInstanceId,
    generation: IndexGeneration,
    paths: &[String],
    control: Option<&IndexWorkControl>,
) -> ServiceResult<VerifiedFiles> {
    let size = u32::try_from(paths.len()).map_err(|_size| ReviewError::InvalidScope)?;
    let budget =
        RepositoryGraphReadBudget::new(size, size, 1_048_576, 1, size).map_err(DbError::from)?;
    let rows = store
        .load_purpose_owner_nodes_by_paths_controlled(project, generation, paths, budget, control)?
        .rows;
    let mut files = BTreeMap::new();
    for row in rows {
        if row.node.kind == NodeKind::File
            && let Some(hash) = row.node.content_hash
        {
            let approved = (row.purpose.status == PurposeStatus::Approved).then_some(row.purpose);
            files.insert(row.node.path, (hash, approved));
        }
    }
    Ok(files)
}

/// Compare the same files after a reindex without equating graph impact with file content.
fn files_stamp(files: &VerifiedFiles) -> ServiceResult<MemoryKey> {
    let digest = blake3::hash(&serde_json::to_vec(files)?);
    Ok(MemoryKey::try_from(digest.to_hex().to_string()).map_err(DbError::from)?)
}

/// Hash the selected paths in stable order. Timestamps and unrelated generations are excluded.
fn evidence_revision(
    store: &AtlasStore,
    project: ProjectInstanceId,
    generation: IndexGeneration,
    scope: &ReviewScope,
    impact: Option<ReviewImpact>,
) -> ServiceResult<(MemoryKey, usize, VerifiedFiles)> {
    let paths = evidence_paths(scope);
    let files = evidence_files(store, project, generation, &paths, None)?;
    let missing = paths.len() - files.len();
    let mut digest = blake3::Hasher::new();
    digest.update(&serde_json::to_vec(&(project, scope, impact))?);
    for (path, (hash, approved)) in &files {
        digest.update(&serde_json::to_vec(&(path, hash, approved))?);
    }
    let key = MemoryKey::try_from(digest.finalize().to_hex().to_string()).map_err(DbError::from)?;
    Ok((key, missing, files))
}

/// Get the last proposal independent of whether it is still supported by the current files.
fn proposed_scope(events: &[ReviewEvent]) -> Option<&ReviewScope> {
    events.iter().find_map(|event| match &event.request.change {
        ReviewAction::Propose { scope } => Some(scope),
        _ => None,
    })
}

/// Derive freshness on demand. A read never creates a claim, writes history or starts a model.
fn state(store: &AtlasStore, detail: &ReviewDetail, now: i64) -> ServiceResult<ReviewState> {
    if detail.missing != 0 {
        return Ok(ReviewState::MissingEvidence);
    }
    let mut latest = ReviewState::Pending;
    let mut assessed = false;
    for event in &detail.events {
        let fresh = event.request.evidence_revision == detail.evidence_revision;
        match &event.request.change {
            ReviewAction::Propose { .. } => latest = ReviewState::Pending,
            ReviewAction::Claim
                if fresh && event.recorded_at <= now && now - event.recorded_at < CLAIM_SECONDS =>
            {
                let agent = event.reviewer.as_ref().ok_or(DbError::ReviewInvalid)?;
                match store.require_active_assignment(&agent.target, agent.assignment_revision) {
                    Ok(()) => latest = ReviewState::InReview,
                    Err(DbError::MemoryContract(MemoryContractError::ScopeNotAdmitted)) => {}
                    Err(error) => return Err(error.into()),
                }
            }
            ReviewAction::Assess { assessment } => {
                assessed = true;
                latest = if !fresh {
                    ReviewState::NeedsReassessment
                } else if assessment.outcome == Some(AssessmentOutcome::Observation) {
                    ReviewState::Observed
                } else {
                    ReviewState::AwaitingDecision
                };
            }
            ReviewAction::Decide { disposition, .. } if fresh && latest.can_decide() => {
                latest = match disposition {
                    Disposition::Accept => ReviewState::AwaitingVerification,
                    Disposition::Exception => ReviewState::Exception,
                    Disposition::Redirect => ReviewState::NeedsReassessment,
                    Disposition::Defer => ReviewState::Deferred,
                    Disposition::Dismiss => ReviewState::Dismissed,
                };
            }
            ReviewAction::Verify { passed, .. } if fresh => {
                if !passed {
                    latest = ReviewState::Failed;
                } else if latest == ReviewState::AwaitingVerification {
                    latest = ReviewState::Verified;
                }
            }
            _ => {}
        }
    }
    if assessed && latest == ReviewState::Pending {
        latest = ReviewState::NeedsReassessment;
    }
    Ok(latest)
}

/// The caller holds a consistent snapshot across model, purpose and evidence reads.
fn inspect(
    store: &AtlasStore,
    subject: &MemoryKey,
    proposed: Option<&ReviewScope>,
    now: i64,
    project: ProjectInstanceId,
    generation: IndexGeneration,
) -> ServiceResult<(ReviewDetail, VerifiedFiles)> {
    let mut events = store.current_review(subject)?;
    events.sort_unstable_by_key(|event| event.revision);
    if events.is_empty() && !store.review_history(subject, None)?.is_empty() {
        return Err(ReviewError::Retired.into());
    }
    let previous = proposed_scope(&events);
    if let Some(scope) = proposed {
        if previous.is_some_and(|prior| {
            std::mem::discriminant(&prior.boundary) != std::mem::discriminant(&scope.boundary)
        }) {
            return Err(ReviewError::InvalidScope.into());
        }
        validate_scope(store, subject, scope)?;
    }
    let scope = previous.or(proposed).ok_or(ReviewError::UnknownSubject)?;
    let preview = proposed.filter(|candidate| Some(*candidate) != previous && previous.is_some());
    let impact = store.review_impact(Some(subject))?;
    let (stamp, missing, mut files) = evidence_revision(store, project, generation, scope, impact)?;
    let mut detail = ReviewDetail {
        project_instance: project,
        subject: subject.clone(),
        generation,
        revision: events
            .last()
            .map_or(MemoryRevision::INITIAL, |event| event.revision),
        evidence_revision: stamp,
        impact,
        missing,
        state: ReviewState::Pending,
        events,
    };
    detail.state = state(store, &detail, now)?;
    if let Some(proposal) = preview {
        (detail.evidence_revision, detail.missing, files) =
            evidence_revision(store, project, generation, proposal, impact)?;
    }
    Ok((detail, files))
}

/// Inspect an existing subject or preview references before proposing a scope.
///
/// # Errors
/// Refuses missing publications, invalid scope, conflicting bindings and corrupt history.
pub fn inspect_review(
    store: &AtlasStore,
    subject: &MemoryKey,
    proposed: Option<&ReviewScope>,
    now: i64,
) -> ServiceResult<ReviewDetail> {
    let project = selected_project_binding(store)?.project_instance_id;
    let (detail, _) = with_index_read_snapshot(store, || {
        inspect(
            store,
            subject,
            proposed,
            now,
            project,
            publication(store)?.generation,
        )
    })?;
    revalidate_selected_project_binding(store)?;
    Ok(detail)
}

/// Check role before any attempt to locate a subject, including duplicate requests.
fn admit<'a>(
    store: &AtlasStore,
    authority: ReviewAuthority<'a>,
    request: &ReviewRequest,
) -> ServiceResult<Option<&'a Reviewer>> {
    if selected_project_binding(store)?.project_instance_id != request.project_instance {
        return Err(ReviewError::OutsideScope.into());
    }
    match (authority, &request.change) {
        (ReviewAuthority::Architect, ReviewAction::Decide { .. } | ReviewAction::Retire { .. })
        | (ReviewAuthority::Verifier, ReviewAction::Verify { .. }) => Ok(None),
        (
            ReviewAuthority::Agent(agent),
            ReviewAction::Propose { .. } | ReviewAction::Claim | ReviewAction::Assess { .. },
        ) => {
            store.require_active_assignment(&agent.target, agent.assignment_revision)?;
            Ok(Some(agent))
        }
        _ => Err(ReviewError::OutsideScope.into()),
    }
}

/// A path-bounded assignment cannot publish findings for other files. Issue and skill
/// references identify context, and never broaden a path grant.
fn require_scope(store: &AtlasStore, agent: &Reviewer, scope: &ReviewScope) -> ServiceResult<()> {
    require_evidence_scope(store, agent, scope.evidence.iter().map(|item| &item.path))
}

/// Check all paths before sharing source references with an assigned reviewer.
/// An unbound diagram can only be shared with a checkout-wide assignment.
///
/// # Errors
/// Refuses inactive or revised assignments and evidence outside the admitted files or folders.
pub fn require_evidence_scope<'a>(
    store: &AtlasStore,
    agent: &Reviewer,
    paths: impl IntoIterator<Item = &'a MemorySourcePath>,
) -> ServiceResult<()> {
    let allowed = store
        .active_assignment_projection(&agent.target, agent.assignment_revision)?
        .scope;
    if allowed.is_empty() {
        return Ok(());
    }
    let mut paths = paths.into_iter().peekable();
    let covered = paths.peek().is_some()
        && paths.all(|item| {
            allowed.iter().any(|reference| match reference {
                MemoryReference::File { path, span: None } => item == path,
                MemoryReference::Folder { path } => {
                    let folder = path.path().as_str();
                    folder == "."
                        || item
                            .path()
                            .as_str()
                            .strip_prefix(folder)
                            .is_some_and(|rest| rest.starts_with('/'))
                }
                _ => false,
            })
        });
    if !covered {
        return Err(ReviewError::OutsideScope.into());
    }
    Ok(())
}

/// Require successful verification to cover the full declared set. A subset may report failure.
fn check_tests(
    detail: &ReviewDetail,
    tests: &[projectatlas_core::memory::MemorySourcePath],
    passed: bool,
) -> ServiceResult<()> {
    let scope = proposed_scope(&detail.events).ok_or(ReviewError::UnknownSubject)?;
    let required = scope
        .evidence
        .iter()
        .filter(|item| item.role == EvidenceRole::Test)
        .map(|item| item.path.path().as_str())
        .collect::<BTreeSet<_>>();
    let ran = tests
        .iter()
        .map(|test| test.path().as_str())
        .collect::<BTreeSet<_>>();
    if ran.is_empty()
        || ran.len() != tests.len()
        || !ran.is_subset(&required)
        || (passed && ran != required)
    {
        return Err(ReviewError::CheckCoverage.into());
    }
    Ok(())
}

/// Reject invalid transitions before entering the write transaction.
fn validate_transition(
    store: &AtlasStore,
    detail: &ReviewDetail,
    request: &ReviewRequest,
    reviewer: Option<&Reviewer>,
) -> ServiceResult<()> {
    if detail.revision != request.expected_revision
        || detail.evidence_revision != request.evidence_revision
        || (detail.missing != 0 && !matches!(request.change, ReviewAction::Retire { .. }))
    {
        return Err(ReviewError::Stale.into());
    }
    match &request.change {
        ReviewAction::Propose { scope } => {
            if detail.state == ReviewState::InReview {
                return Err(ReviewError::Claimed.into());
            }
            if proposed_scope(&detail.events) == Some(scope) {
                return Err(ReviewError::InvalidTransition.into());
            }
        }
        ReviewAction::Retire { .. } => {
            if detail.state == ReviewState::InReview {
                return Err(ReviewError::Claimed.into());
            }
            if store.review_has_dependents(&request.subject)? {
                return Err(ReviewError::Referenced.into());
            }
        }
        ReviewAction::Claim => match detail.state {
            ReviewState::InReview => return Err(ReviewError::Claimed.into()),
            ReviewState::Pending
            | ReviewState::NeedsReassessment
            | ReviewState::Failed
            | ReviewState::Observed => {}
            _ => return Err(ReviewError::InvalidTransition.into()),
        },
        ReviewAction::Assess { assessment } => {
            if detail.state != ReviewState::InReview
                || !detail.events.last().is_some_and(|event| {
                    event.reviewer.as_ref() == reviewer
                        && matches!(event.request.change, ReviewAction::Claim)
                })
            {
                return Err(ReviewError::ClaimRequired.into());
            }
            // Reassessment cannot quietly close an unresolved concern.
            if !matches!(assessment.outcome, Some(AssessmentOutcome::Finding { .. }))
                && monitor::open_finding(&detail.events)
            {
                return Err(ReviewError::InvalidTransition.into());
            }
            if assessment.tags.len() > 12
                || assessment
                    .tags
                    .iter()
                    .enumerate()
                    .any(|(i, tag)| assessment.tags[..i].contains(tag))
            {
                return Err(ReviewError::InvalidScope.into());
            }
        }
        ReviewAction::Decide { .. } => {
            if !detail.state.can_decide() {
                return Err(ReviewError::InvalidTransition.into());
            }
        }
        ReviewAction::Verify { tests, passed, .. } => {
            match detail.state {
                ReviewState::AwaitingVerification => {}
                ReviewState::AwaitingDecision if !passed => {}
                _ => return Err(ReviewError::InvalidTransition.into()),
            }
            check_tests(detail, tests, *passed)?;
        }
    }
    Ok(())
}

/// Result of inspecting the current evidence before preparing a write.
pub enum ReviewAdmission<'a> {
    /// An exact retry is read-only and needs no source refresh.
    Recorded(MemoryRevision),
    /// Recheck the version guard at commit, without resolving evidence a second time.
    Ready(ReviewChange<'a>),
}

/// A single validated change bound to the original request and publication.
pub struct ReviewChange<'a> {
    /// Exact operation checked by the service.
    request: &'a ReviewRequest,
    /// Host-bound agent, if any.
    reviewer: Option<&'a Reviewer>,
    /// Revalidated atomically by the store on insert.
    input: ReviewPublication,
    /// Independent of mutable graph impact and reindex counters.
    files: MemoryKey,
    /// Observed by the caller before entering the writer.
    checkout: Option<projectatlas_core::architecture::ReviewCheckout>,
    /// An assessment may not outlive the exclusive claim, even with no other commits.
    claim_until: Option<i64>,
}

impl ReviewChange<'_> {
    /// Attach optional source-control context. Never use it to authorize the update.
    #[must_use]
    pub fn with_checkout(
        mut self,
        checkout: Option<projectatlas_core::architecture::ReviewCheckout>,
    ) -> Self {
        self.checkout = checkout;
        self
    }

    /// Commit only on the same checkout, evidence publication and active assignment.
    ///
    /// # Errors
    /// Refuses expired claims, unauthorized, stale or conflicting writes and storage failures.
    pub fn commit(self, store: &AtlasStore, now: i64) -> ServiceResult<MemoryRevision> {
        if self
            .claim_until
            .is_some_and(|until| now >= until || now < until.saturating_sub(CLAIM_SECONDS))
        {
            return Err(ReviewError::ClaimRequired.into());
        }
        Ok(store.commit_observed_review(
            self.input,
            self.request,
            self.reviewer,
            now,
            Some(self.files),
            self.checkout,
        )?)
    }
}

/// Validate the complete transition on one read snapshot. Invalid requests never
/// start a source refresh. No transaction spans the handoff to the writer.
///
/// # Errors
/// Returns an error on an inactive assignment, unauthorized role, missing evidence,
/// invalid transition, stale scope or conflicting request ID.
pub fn prepare_review<'a>(
    store: &AtlasStore,
    request: &'a ReviewRequest,
    authority: ReviewAuthority<'a>,
    now: i64,
) -> ServiceResult<ReviewAdmission<'a>> {
    with_index_read_snapshot(store, || {
        let reviewer = admit(store, authority, request)?;
        if let Some(revision) = store.review_receipt(request, reviewer)? {
            return Ok(ReviewAdmission::Recorded(revision));
        }
        let input = publication(store)?;
        let proposed = match &request.change {
            ReviewAction::Propose { scope } => Some(scope),
            _ => None,
        };
        let (current, files) = inspect(
            store,
            &request.subject,
            proposed,
            now,
            request.project_instance,
            input.generation,
        )?;
        if let Some(agent) = reviewer {
            if let Some(prior) = proposed_scope(&current.events) {
                require_scope(store, agent, prior)?;
            }
            if let Some(proposal) = proposed {
                require_scope(store, agent, proposal)?;
            }
        }
        validate_transition(store, &current, request, reviewer)?;
        let claim_until = current.claim_until();
        Ok(ReviewAdmission::Ready(ReviewChange {
            request,
            reviewer,
            input,
            files: files_stamp(&files)?,
            checkout: None,
            claim_until,
        }))
    })
}

/// Compact architecture entry for an agent checkpoint or browser map.
#[derive(Debug, Serialize)]
pub struct ReviewSummary {
    /// Current explicit concern. Permission and evidence are checked again on submission.
    pub can_apply: bool,
    /// Stable subject for `inspect`.
    pub subject: MemoryKey,
    /// Scope label from the last proposal.
    pub title: projectatlas_core::memory::MemoryText,
    /// Component or connection in the proposed hierarchy.
    pub boundary: Boundary,
    /// First source selected for navigation. Full coverage stays in the detailed scope.
    pub source: projectatlas_core::memory::MemorySourcePath,
    /// Re-evaluate the claim at this instant even when no files or records change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claim_until: Option<i64>,
    /// Last change, independent of graph publication.
    pub revision: MemoryRevision,
    /// Current evidence digest.
    pub evidence_revision: MemoryKey,
    /// Whether this interpretation still covers the observed files.
    pub state: ReviewState,
}

/// Bounded keyset page. A filtered page may be empty while continuation is available.
#[derive(Debug, Serialize)]
pub struct ReviewPage {
    /// Owner of all subjects in this page.
    pub project_instance: ProjectInstanceId,
    /// Current graph publication.
    pub generation: IndexGeneration,
    /// Last change across the checkout's architecture.
    pub revision: MemoryRevision,
    /// Compact current summary per selected subject.
    pub subjects: Vec<ReviewSummary>,
    /// Continue after this subject when present.
    pub next_after: Option<MemoryKey>,
    /// Changed files with no interpretation, independent of subject pagination.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unassigned: Vec<ChangedPath>,
    /// Continue with pending --after-path when more unmapped files exist.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_after_path: Option<String>,
    /// Last publication for which impact could not be enumerated completely.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_incomplete: Option<ReviewImpact>,
}

/// Select the requested projection over the same subject index.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ReviewSelection<'a> {
    /// One row per subject in key order.
    Overview,
    /// Skip settled reviews, preserving the unfiltered cursor.
    Pending {
        /// Resume only the unmapped file list after this repository-relative key.
        after_path: Option<&'a str>,
    },
    /// Also include the components at both ends of each displayed relationship.
    Diagram,
    /// Resolve specific entries from a published outline, with the same diagram bounds.
    DiagramSubjects(&'a [MemoryKey]),
}

/// Navigation only. Evidence and active review state require a bound diagram or inspection.
#[derive(Debug, Serialize)]
pub struct OutlineEntry {
    /// Stable identity independent of the display name or parent.
    pub subject: MemoryKey,
    /// Proposed name, including any repeated names.
    pub title: projectatlas_core::memory::MemoryText,
    /// Only explicit containment and connections are navigable.
    pub boundary: Boundary,
    /// First proposed path for search, never a source-read capability.
    pub source: projectatlas_core::memory::MemorySourcePath,
    /// File-level activity can match this component in the current publication.
    #[serde(skip)]
    indexed_file: bool,
}

/// Keyset continuation within a caller-verified publication.
#[derive(Debug, Serialize)]
pub struct ReviewOutline {
    /// Bound both the visible directory and the in-memory activity index.
    pub outline_limit: usize,
    /// Maximum primary subjects that can be bound together on the canvas.
    pub diagram_limit: u8,
    /// Current proposals only, without private assessment text.
    pub entries: Vec<OutlineEntry>,
    /// Resume after this subject when present.
    pub next_after: Option<MemoryKey>,
}

/// Only the operator's shared assignment projections may join a live session.
#[derive(Serialize)]
pub struct ActiveAssignments {
    /// Only the active, explicitly shared projections.
    pub rows: Vec<MemoryAssignmentProjection>,
    /// Some assignments do not fit this response.
    pub truncated: bool,
}

/// Activity explicitly reported by an admitted host or recipient.
#[derive(Clone, Copy, serde::Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ActivityStatus {
    /// Working on a named task.
    Active,
    /// Connected without a current task.
    Idle,
    /// No longer available for handoffs.
    Disconnected,
    /// Only the receiving controller can expire an observation.
    #[serde(skip_deserializing, rename = "Stale")]
    Stale,
}

impl ActiveAssignments {
    /// Match both identity and assignment revision before exposing any host data.
    #[must_use]
    pub fn position(
        &self,
        target: &MemoryAssignmentSelector,
        revision: MemoryRevision,
    ) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| row.target == *target && row.revision == revision)
    }
}

impl ActivityStatus {
    /// A host cannot keep its focus alive beyond the receiver's lease.
    #[must_use]
    pub const fn observed(self, expired: bool) -> Self {
        if expired { Self::Stale } else { self }
    }
}

/// Maximum number of subjects indexed for interactive navigation.
const OUTLINE_LIMIT: usize = 512;

/// Verified primary file bindings for one proposal publication. Never use a
/// visible subset to establish uniqueness across collapsed components.
#[derive(Default)]
pub struct ComponentLocations {
    /// A duplicate path has no unique subject.
    files: BTreeMap<String, Option<MemoryKey>>,
    /// The cursor of the next contiguous page.
    next: Option<MemoryKey>,
    /// A later page could still invalidate any partial result.
    complete: bool,
    /// Count all subjects, including relationships and missing files.
    entries: usize,
}

impl ComponentLocations {
    /// Append each contiguous page once, even when several windows read it.
    pub fn extend(&mut self, after: Option<&MemoryKey>, page: &ReviewOutline) {
        if self.complete
            || self.next.as_ref() != after
            || self.entries + page.entries.len() > OUTLINE_LIMIT
        {
            return;
        }
        self.entries += page.entries.len();
        for row in page.entries.iter().filter(|row| row.indexed_file) {
            self.files
                .entry(row.source.path().as_str().to_owned())
                .and_modify(|subject| *subject = None)
                .or_insert_with(|| Some(row.subject.clone()));
        }
        self.next.clone_from(&page.next_after);
        self.complete = self.next.is_none();
    }

    /// Return the only confirmed component, or whether the file was ambiguous.
    #[must_use]
    pub fn locate(&self, file: &str) -> (Option<&MemoryKey>, bool) {
        if self.complete
            && let Some(subject) = self.files.get(file)
        {
            (subject.as_ref(), subject.is_none())
        } else {
            (None, false)
        }
    }
}

/// Read a compact page without loading decisions, claims, or inspecting every file.
/// The caller binds each continuation to the same verified model.
///
/// # Errors
/// Rejects a missing publication, changed binding or invalid proposal.
pub fn review_outline(
    store: &AtlasStore,
    after: Option<&MemoryKey>,
) -> ServiceResult<ReviewOutline> {
    // Even maximum-length escaped titles and paths fit the detail budget.
    const LIMIT: u8 = 32;
    selected_project_binding(store)?;
    let page = with_index_read_snapshot(store, || {
        publication(store)?;
        let mut proposals = store.review_proposals(after, LIMIT + 1)?;
        let more = proposals.len() > usize::from(LIMIT);
        proposals.truncate(usize::from(LIMIT));
        let mut entries = Vec::with_capacity(proposals.len());
        for event in proposals {
            let ReviewAction::Propose { scope } = event.request.change else {
                return Err(DbError::ReviewInvalid.into());
            };
            entries.push(OutlineEntry {
                indexed_file: false,
                subject: event.request.subject,
                title: scope.title,
                boundary: scope.boundary,
                source: scope
                    .evidence
                    .into_iter()
                    .next()
                    .ok_or(DbError::ReviewInvalid)?
                    .path,
            });
        }
        let next_after = entries
            .last()
            .filter(|_| more)
            .map(|row| row.subject.clone());
        // The visible canvas may contain only an ancestor. Resolve the file identity
        // once per outline page, never from a label or on an activity heartbeat.
        let paths = entries
            .iter()
            .filter(|row| matches!(row.boundary, Boundary::Component { .. }))
            .map(|row| row.source.path().as_str().to_owned())
            .collect::<Vec<_>>();
        let current = store
            .load_nodes_by_paths(&paths)?
            .into_iter()
            .filter(|node| node.node.kind == NodeKind::File && node.node.content_hash.is_some())
            .map(|node| node.node.path)
            .collect::<BTreeSet<_>>();
        for row in &mut entries {
            row.indexed_file = matches!(row.boundary, Boundary::Component { .. })
                && current.contains(row.source.path().as_str());
        }
        Ok(ReviewOutline {
            outline_limit: OUTLINE_LIMIT,
            diagram_limit: DIAGRAM_LIMIT,
            entries,
            next_after,
        })
    })?;
    revalidate_selected_project_binding(store)?;
    Ok(page)
}

/// A direct reference requiring review in a different checkout.
#[derive(Debug, Serialize)]
pub struct WorktreeReview {
    /// Stable control subject. No sibling decision or claim is inferred.
    pub subject: MemoryKey,
    /// Latest event on the subject in the control checkout.
    pub revision: MemoryRevision,
    /// State of the original review. This conveys no authority in the sibling.
    pub control_state: ReviewState,
    /// References whose callers or dependencies changed.
    pub connections: Vec<String>,
    /// References with incomplete connection coverage.
    pub incomplete: Vec<String>,
    /// Different saved contents or approved purposes.
    pub changed: Vec<String>,
    /// Unverifiable files in the requested worktree.
    pub missing: Vec<String>,
    /// Files no longer verifiable in the original proposal's checkout.
    pub missing_control: Vec<String>,
}

/// Outstanding control work and evidence differences for one registered sibling.
#[derive(Debug, Serialize)]
pub struct WorktreeReviewPage {
    /// Checkout owning the referenced subjects.
    pub control: crate::FederatedParticipant,
    /// Checkout whose published evidence was compared.
    pub sibling: crate::FederatedParticipant,
    /// Review sequence at comparison time.
    pub revision: MemoryRevision,
    /// Outstanding subjects and settled findings whose evidence differs.
    pub subjects: Vec<WorktreeReview>,
    /// Omitted or unresolved relations could hide callers even of fully parsed targets.
    pub inbound_incomplete: bool,
    /// Advance over the original keys even if every reference on this page matched.
    pub next_after: Option<MemoryKey>,
}

/// Return the same continuation for all projections, regardless of later filtering.
fn subject_page(
    store: &AtlasStore,
    after: Option<&MemoryKey>,
    limit: u8,
) -> ServiceResult<(Vec<MemoryKey>, Option<MemoryKey>)> {
    let mut keys = store.review_subjects(after, limit + 1)?;
    let next = if keys.len() > usize::from(limit) {
        keys.pop();
        keys.last().cloned()
    } else {
        None
    };
    Ok((keys, next))
}

/// Equal edge lists only establish a match for files with complete parser coverage.
fn covered_paths(
    store: &AtlasStore,
    project: ProjectInstanceId,
    paths: &[projectatlas_core::graph::RepositoryNodePath],
    work: &IndexWorkControl,
) -> ServiceResult<BTreeSet<String>> {
    use projectatlas_core::graph::{CoverageScope, CoverageState};
    let coverage = store.repository_graph_path_coverage(project, paths, Some(work))?;
    let mut verified = BTreeSet::new();
    if !coverage.truncated {
        for row in &coverage.rows {
            if let CoverageScope::Path { path } = row.scope()
                && row.relation().is_none()
                && row.state() == CoverageState::Complete
            {
                verified.insert(path.as_str().to_owned());
            }
        }
        for row in &coverage.rows {
            if let CoverageScope::Path { path } = row.scope()
                && row.state() != CoverageState::Complete
            {
                verified.remove(path.as_str());
            }
        }
    }
    Ok(verified)
}

/// Project original references into a second snapshot. Never read assessments from the sibling.
pub(super) fn compare_findings(
    source: &AtlasStore,
    target: &AtlasStore,
    control: crate::FederatedParticipant,
    sibling: crate::FederatedParticipant,
    after: Option<&MemoryKey>,
    work: &IndexWorkControl,
    now: i64,
) -> ServiceResult<WorktreeReviewPage> {
    // Report uncertainty once without attributing an unrelated failure to every subject.
    let inbound_incomplete =
        source.review_inbound_incomplete(control.project, control.generation, work)?
            || target.review_inbound_incomplete(sibling.project, sibling.generation, work)?;
    let (keys, next_after) = subject_page(source, after, SUBJECT_LIMIT)?;
    let mut subjects = Vec::new();
    let mut adjacency = BTreeMap::new();
    for subject in keys {
        let (detail, original) = inspect(
            source,
            &subject,
            None,
            now,
            control.project,
            control.generation,
        )?;
        let scope = proposed_scope(&detail.events).ok_or(DbError::ReviewInvalid)?;
        let paths = evidence_paths(scope);
        let other = evidence_files(
            target,
            sibling.project,
            sibling.generation,
            &paths,
            Some(work),
        )?;
        let requested = paths
            .iter()
            .map(|p| projectatlas_core::graph::RepositoryNodePath::new(std::path::Path::new(p)))
            .collect::<Result<Vec<_>, _>>()
            .map_err(DbError::from)?;
        let covered = covered_paths(source, control.project, &requested, work)?;
        let compared = covered_paths(target, sibling.project, &requested, work)?;
        let mut row = WorktreeReview {
            subject,
            revision: detail.revision,
            control_state: detail.state,
            connections: Vec::new(),
            incomplete: Vec::new(),
            changed: Vec::new(),
            missing: Vec::new(),
            missing_control: Vec::new(),
        };
        for path in paths {
            match (original.get(&path), other.get(&path)) {
                (Some(a), Some(b)) if a != b => row.changed.push(path),
                (Some(_), Some(_)) => {
                    let same = match adjacency.entry(path.clone()) {
                        std::collections::btree_map::Entry::Occupied(entry) => *entry.get(),
                        std::collections::btree_map::Entry::Vacant(entry) => {
                            let a = source.review_connections(&path, work)?;
                            let b = target.review_connections(&path, work)?;
                            *entry.insert(a.zip(b).map(|(left, right)| left == right))
                        }
                    };
                    if same.is_none() || !covered.contains(&path) || !compared.contains(&path) {
                        row.incomplete.push(path.clone());
                    }
                    if same == Some(false) {
                        row.connections.push(path);
                    }
                }
                (None, None) => {
                    row.missing_control.push(path.clone());
                    row.missing.push(path);
                }
                (None, _) => row.missing_control.push(path),
                (_, None) => row.missing.push(path),
            }
        }
        if row.control_state.outstanding()
            || !row.changed.is_empty()
            || !row.connections.is_empty()
            || !row.missing.is_empty()
            || !row.missing_control.is_empty()
            || !row.incomplete.is_empty()
        {
            subjects.push(row);
        }
    }
    Ok(WorktreeReviewPage {
        control,
        sibling,
        revision: source.review_revision()?,
        subjects,
        inbound_incomplete,
        next_after,
    })
}

/// Read a bounded architecture page without writing or starting a reviewer.
///
/// # Errors
/// Returns an error when the checkout, publication or evidence cannot be validated.
pub fn review_page(
    store: &AtlasStore,
    after: Option<&MemoryKey>,
    selection: ReviewSelection<'_>,
    now: i64,
) -> ServiceResult<ReviewPage> {
    let project = selected_project_binding(store)?.project_instance_id;
    let page = with_index_read_snapshot(store, || {
        let input = publication(store)?;
        // Each relationship can add two distinct components. Bound diagrams to 48 rows.
        let diagram = matches!(
            selection,
            ReviewSelection::Diagram | ReviewSelection::DiagramSubjects(_)
        );
        let limit = if diagram {
            DIAGRAM_LIMIT
        } else {
            SUBJECT_LIMIT
        };
        let mut unassigned = Vec::new();
        let mut next_after_path = None;
        let (keys, next_after) = if let ReviewSelection::DiagramSubjects(subjects) = selection {
            if after.is_some() || subjects.is_empty() || subjects.len() > usize::from(limit) {
                return Err(ReviewError::InvalidScope.into());
            }
            let mut keys = subjects.to_vec();
            keys.sort_unstable();
            keys.dedup();
            if keys.len() != subjects.len() {
                return Err(ReviewError::InvalidScope.into());
            }
            (keys, None)
        } else if let ReviewSelection::Pending { after_path } = selection
            && after.is_none()
        {
            unassigned = store.unassigned_review_paths(after_path, limit + 1)?;
            if unassigned.len() > usize::from(limit) {
                unassigned.pop();
                next_after_path = unassigned.last().map(|change| change.path.clone());
            }
            if after_path.is_some() {
                (Vec::new(), None)
            } else {
                subject_page(store, None, limit)?
            }
        } else {
            subject_page(store, after, limit)?
        };
        let mut subjects = Vec::with_capacity(keys.len());
        let mut endpoints = BTreeSet::new();
        for key in &keys {
            let (detail, _) = inspect(store, key, None, now, project, input.generation)?;
            if matches!(selection, ReviewSelection::Pending { .. }) && !detail.state.outstanding() {
                continue;
            }
            let row = detail.summary()?;
            if diagram && let Boundary::Relationship { from, to } = &row.boundary {
                for endpoint in [from, to] {
                    if keys.binary_search(endpoint).is_err() {
                        endpoints.insert(endpoint.clone());
                    }
                }
            }
            subjects.push(row);
        }
        for key in endpoints {
            let (detail, _) = inspect(store, &key, None, now, project, input.generation)?;
            let row = detail.summary()?;
            if !matches!(row.boundary, Boundary::Component { .. }) {
                return Err(DbError::ReviewInvalid.into());
            }
            subjects.push(row);
        }
        Ok(ReviewPage {
            project_instance: project,
            generation: input.generation,
            revision: input.reviews,
            subjects,
            next_after,
            unassigned,
            next_after_path,
            last_incomplete: store.review_impact(None)?,
        })
    })?;
    revalidate_selected_project_binding(store)?;
    Ok(page)
}
