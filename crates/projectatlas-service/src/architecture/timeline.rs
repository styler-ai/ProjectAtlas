//! Read-only checkout history. These are authored changes, never reconstructed graph facts.

use super::{DIAGRAM_LIMIT, ReviewError, ServiceResult, proposed_scope};
pub use crate::analysis::observe_review_checkout;
use crate::{
    revalidate_selected_project_binding, selected_project_binding, with_index_read_snapshot,
};
use projectatlas_core::architecture::{
    Boundary, Disposition, ReviewAction, ReviewEvent, ReviewOrigin,
};
use projectatlas_core::graph::ProjectInstanceId;
use projectatlas_core::memory::{MemoryKey, MemoryRevision, MemoryText};
use projectatlas_db::AtlasStore;
use serde::Serialize;
use std::collections::BTreeMap;

/// What changed in a single committed revision. Neither claims nor proposals count as findings.
#[derive(Debug, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum RecordedChange {
    /// First proposal for this subject.
    Added,
    /// Replacement title, evidence or boundary.
    Revised,
    /// Explicit operator removal, never a source deletion inferred by the index.
    Retired {
        /// Recorded operator rationale.
        reason: MemoryText,
    },
    /// Historical claim, which grants no access today.
    Claimed,
    /// A new interpretation. Details remain in the subject's own review.
    Assessed,
    /// Explicit operator decision.
    Decided {
        /// How the operator handled the assessment.
        disposition: Disposition,
        /// Recorded rationale.
        reason: MemoryText,
    },
    /// Reported result of an actual check.
    Checked {
        /// Outcome at the time, independent of today's tests.
        passed: bool,
    },
}

/// Only the provenance is optional. The recorded boundary is an independent fact.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoricalEvidence {
    /// This version predates publication stamps.
    Unknown,
    /// The local operator explicitly compacted this stamp.
    Pruned,
    /// Publication recorded without a comparison to source.
    Recorded,
    /// All recorded files and approved responsibilities match the selected index.
    Indexed,
    /// A recorded file or its approved responsibility changed.
    Changed,
    /// At least one reference no longer has indexed content.
    Missing,
}

/// Compare only the reviewed paths, never the live title or a current assessment.
fn availability(
    store: &AtlasStore,
    event: &ReviewEvent,
    scope: &projectatlas_core::architecture::ReviewScope,
    compacted: MemoryRevision,
) -> ServiceResult<HistoricalEvidence> {
    if event.revision <= compacted {
        return Ok(HistoricalEvidence::Pruned);
    }
    let Some(origin) = &event.origin else {
        return Ok(HistoricalEvidence::Unknown);
    };
    let (Some(stamp), Some(generation)) = (&origin.files, store.repository_graph_generation()?)
    else {
        return Ok(HistoricalEvidence::Recorded);
    };
    let paths = super::evidence_paths(scope);
    let files = super::evidence_files(
        store,
        event.request.project_instance,
        generation,
        &paths,
        None,
    )?;
    Ok(if files.len() != paths.len() {
        HistoricalEvidence::Missing
    } else if super::files_stamp(&files)? == *stamp {
        HistoricalEvidence::Indexed
    } else {
        HistoricalEvidence::Changed
    })
}

/// Only two observations can establish a switch. Missing context on one side
/// interrupts a comparison without proving that the checkout changed.
pub(super) fn checkout_changed(a: &ReviewEvent, b: &ReviewEvent) -> Option<bool> {
    match (
        a.origin.as_ref().and_then(|o| o.checkout.as_ref()),
        b.origin.as_ref().and_then(|o| o.checkout.as_ref()),
    ) {
        (Some(a), Some(b)) => {
            Some(a.branch != b.branch || a.branch.is_none() && a.commit != b.commit)
        }
        (None, None) => Some(false),
        _ => None,
    }
}

/// A change to a named subject in the local operator's checkout.
#[derive(Debug, Serialize)]
pub struct TimelineEntry {
    /// Exact sequence, even for actions within the same second.
    pub revision: MemoryRevision,
    /// Recorded Unix time.
    pub recorded_at: i64,
    /// Publishing agent for a proposal, claim or assessment. Never includes the assignment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<MemoryKey>,
    /// Stable model ID.
    pub subject: MemoryKey,
    /// Name then in use, including the last name before retirement.
    pub title: MemoryText,
    /// Unknown for events written without a publication stamp.
    pub origin: Option<ReviewOrigin>,
    /// Evidence availability for this event, independent of other subjects.
    pub evidence: HistoricalEvidence,
    /// Intent or event, without credentials, assignment or source payloads.
    pub change: RecordedChange,
}

/// Only the five subject slots at the expected predecessor can explain this change.
/// They may be much older than the preceding checkout-wide revision.
fn predecessors(store: &AtlasStore, event: &ReviewEvent) -> ServiceResult<Vec<ReviewEvent>> {
    let request = &event.request;
    if request.expected_revision == MemoryRevision::INITIAL {
        return Ok(Vec::new());
    }
    let prior = store.review_at(&request.subject, request.expected_revision)?;
    if prior.last().map(|row| row.revision) != Some(request.expected_revision) {
        return Err(ReviewError::HistoryGap.into());
    }
    Ok(prior)
}

/// Project earlier judgments for local readers only. A window grant never authorizes history.
fn entry(
    store: &AtlasStore,
    event: ReviewEvent,
    compacted: MemoryRevision,
    prior: &[ReviewEvent],
) -> ServiceResult<TimelineEntry> {
    let request = &event.request;
    let scope = if let ReviewAction::Propose { scope } = &request.change {
        scope
    } else {
        proposed_scope(prior).ok_or(ReviewError::HistoryGap)?
    };
    let title = scope.title.clone();
    let evidence = availability(store, &event, scope, compacted)?;
    let request = event.request;
    let change = match request.change {
        ReviewAction::Propose { .. } if request.expected_revision == MemoryRevision::INITIAL => {
            RecordedChange::Added
        }
        ReviewAction::Propose { .. } => RecordedChange::Revised,
        ReviewAction::Retire { reason } => RecordedChange::Retired { reason },
        ReviewAction::Claim => RecordedChange::Claimed,
        ReviewAction::Assess { .. } => RecordedChange::Assessed,
        ReviewAction::Decide {
            disposition,
            reason,
        } => RecordedChange::Decided {
            disposition,
            reason,
        },
        ReviewAction::Verify { passed, .. } => RecordedChange::Checked { passed },
    };
    Ok(TimelineEntry {
        revision: event.revision,
        recorded_at: event.recorded_at,
        agent: event
            .reviewer
            .map(|reviewer| reviewer.target.agent_instance),
        origin: event.origin,
        evidence,
        subject: request.subject,
        title,
        change,
    })
}

/// Newest-first, bounded history. A gap does not imply an empty period.
#[derive(Debug, Serialize)]
pub struct TimelinePage {
    /// Checkout binding.
    pub project_instance: ProjectInstanceId,
    /// Changes in exact commit order, newest first.
    pub entries: Vec<TimelineEntry>,
    /// Exclusive upper bound for the next page, independent of new writes.
    pub next_before: Option<MemoryRevision>,
    /// A missing revision interrupts this page or its continuation.
    pub gap: bool,
    /// Specific actions whose previous proposals could not be established.
    pub incomplete: Vec<MemoryRevision>,
    /// Revisions where the observed checkout context differs from its predecessor.
    pub segments: Vec<MemoryRevision>,
    /// Original publication metadata through this revision was explicitly discarded.
    pub compacted_through: MemoryRevision,
}

/// Read local operator history and compare stamps with the checkout index. Never open source files.
///
/// # Errors
/// Returns an error if the project binding changes or a retained action cannot be decoded.
pub fn review_timeline(
    store: &AtlasStore,
    before: Option<MemoryRevision>,
) -> ServiceResult<TimelinePage> {
    const LIMIT: u8 = 16;
    let project_instance = selected_project_binding(store)?.project_instance_id;
    let page = with_index_read_snapshot(store, || {
        let head = store.review_revision()?;
        let through = before.map_or(head.as_i64(), |key| {
            (key.as_i64() - 1).clamp(0, head.as_i64())
        });
        let mut events = store.review_changes(
            MemoryRevision::try_from(through).map_err(projectatlas_db::DbError::from)?,
            LIMIT + 1,
        )?;
        let more = events.len() > usize::from(LIMIT);
        let mut gap = events
            .iter()
            .zip((1..=through).rev())
            .any(|(event, expected)| event.revision.as_i64() != expected)
            || (!more && i64::try_from(events.len()).ok() != Some(through));
        let segments = events
            .windows(2)
            .filter_map(|pair| {
                (checkout_changed(&pair[0], &pair[1]) == Some(true)).then_some(pair[0].revision)
            })
            .collect();
        events.truncate(usize::from(LIMIT));
        let next_before = events.last().filter(|_| more).map(|event| event.revision);
        let mut entries = Vec::with_capacity(events.len());
        let compacted_through = store.compacted_review_origin()?;
        let mut incomplete = Vec::new();
        for event in events {
            let revision = event.revision;
            let row = predecessors(store, &event)
                .and_then(|prior| entry(store, event, compacted_through, &prior));
            match row {
                Ok(row) => entries.push(row),
                Err(crate::ServiceError::Review(ReviewError::HistoryGap)) => {
                    gap = true;
                    incomplete.push(revision);
                }
                Err(error) => return Err(error),
            }
        }
        Ok(TimelinePage {
            project_instance,
            entries,
            next_before,
            gap,
            incomplete,
            segments,
            compacted_through,
        })
    })?;
    revalidate_selected_project_binding(store)?;
    Ok(page)
}

/// A historical responsibility with its explicit location. No current evidence or grants.
#[derive(Debug, Serialize)]
pub struct RecordedSubject {
    /// Stable ID.
    pub subject: MemoryKey,
    /// Name at the selected revision.
    pub title: MemoryText,
    /// Evidence at this particular proposal, which may predate the selected event.
    pub evidence: HistoricalEvidence,
    /// Containment or directed connection at that revision.
    pub boundary: Boundary,
}

/// Last recorded placement of a revised or retired subject.
#[derive(Debug, Serialize)]
pub struct PreviousBoundary {
    /// Name of the superseded proposal.
    pub title: MemoryText,
    /// Its former parent or directed endpoints.
    pub boundary: Boundary,
    /// Last explicit decision during that proposal, never authority over the next one.
    pub decision: Option<PreviousDecision>,
}

/// Historical operator intent for the superseded proposal.
#[derive(Debug, Serialize)]
pub struct PreviousDecision {
    /// Checkout revision that recorded the decision.
    pub revision: MemoryRevision,
    /// Explicit choice, independent of later verification.
    pub disposition: Disposition,
    /// Operator explanation at that time.
    pub reason: MemoryText,
}

/// Slots are in revision order. A decision predating the previous proposal
/// concerns an older scope and cannot be attached to its successor.
fn previous_boundary(events: Vec<ReviewEvent>) -> ServiceResult<PreviousBoundary> {
    let mut decision = None;
    for row in events.into_iter().rev() {
        match row.request.change {
            ReviewAction::Decide {
                disposition,
                reason,
            } => {
                decision = Some(PreviousDecision {
                    revision: row.revision,
                    disposition,
                    reason,
                });
            }
            ReviewAction::Propose { scope } => {
                return Ok(PreviousBoundary {
                    title: scope.title,
                    boundary: scope.boundary,
                    decision,
                });
            }
            _ => {}
        }
    }
    Err(ReviewError::HistoryGap.into())
}

/// Bounded historical model, independent of the current proposal index.
#[derive(Debug, Serialize)]
pub struct RecordedModel {
    /// Checkout binding.
    pub project_instance: ProjectInstanceId,
    /// The exact change that selected this point in the timeline.
    pub event: TimelineEntry,
    /// What was replaced or removed, even on a different page of the model.
    pub previous: Option<PreviousBoundary>,
    /// Active responsibilities and connections then in effect.
    pub entries: Vec<RecordedSubject>,
    /// Names of referenced parents and endpoints, including those on another page.
    pub names: BTreeMap<MemoryKey, MemoryText>,
    /// Exclusive proposal cursor within the same historical revision.
    pub next_after: Option<MemoryRevision>,
}

/// Reconstruct the local operator's authored boundaries at an exact revision.
///
/// # Errors
/// Rejects absent revisions, missing history or a changed checkout. Never substitutes Live.
pub fn review_model_at(
    store: &AtlasStore,
    at: MemoryRevision,
    after: Option<MemoryRevision>,
) -> ServiceResult<RecordedModel> {
    let project_instance = selected_project_binding(store)?.project_instance_id;
    let page = with_index_read_snapshot(store, || {
        let event = store
            .review_changes(at, 1)?
            .pop()
            .filter(|row| row.revision == at)
            .ok_or(ReviewError::HistoryGap)?;
        let compacted = store.compacted_review_origin()?;
        let prior = predecessors(store, &event)?;
        let event = entry(store, event, compacted, &prior)?;
        let previous = if matches!(
            event.change,
            RecordedChange::Revised | RecordedChange::Retired { .. }
        ) {
            Some(previous_boundary(prior)?)
        } else {
            None
        };
        let mut rows = store.historical_proposals(at, after, DIAGRAM_LIMIT + 1)?;
        let more = rows.len() > usize::from(DIAGRAM_LIMIT);
        rows.truncate(usize::from(DIAGRAM_LIMIT));
        let next_after = rows.last().filter(|_| more).map(|row| row.revision);
        let mut entries = Vec::with_capacity(rows.len());
        for row in rows {
            let ReviewAction::Propose { scope } = &row.request.change else {
                return Err(ReviewError::InvalidRecord.into());
            };
            entries.push(RecordedSubject {
                subject: row.request.subject.clone(),
                title: scope.title.clone(),
                boundary: scope.boundary.clone(),
                evidence: availability(store, &row, scope, compacted)?,
            });
        }
        // An edge and its endpoints may be on different pages. A present-day name
        // or a matching title is never a substitute for the recorded component.
        let mut names = BTreeMap::new();
        let mut include = |key: &MemoryKey| -> ServiceResult<()> {
            if !names.contains_key(key) {
                let events = store.review_at(key, at)?;
                let scope = proposed_scope(&events).ok_or(ReviewError::HistoryGap)?;
                if !matches!(scope.boundary, Boundary::Component { .. }) {
                    return Err(ReviewError::HistoryGap.into());
                }
                names.insert(key.clone(), scope.title.clone());
            }
            Ok(())
        };
        // Each revision changes just one subject. The previous parent and
        // endpoints are independent subjects, unchanged by this revision.
        for boundary in entries
            .iter()
            .map(|item| &item.boundary)
            .chain(previous.iter().map(|item| &item.boundary))
        {
            match boundary {
                Boundary::Component { parent: Some(key) } => include(key)?,
                Boundary::Component { parent: None } => {}
                Boundary::Relationship { from, to } => {
                    include(from)?;
                    include(to)?;
                }
            }
        }
        Ok(RecordedModel {
            project_instance,
            event,
            previous,
            entries,
            names,
            next_after,
        })
    })?;
    revalidate_selected_project_binding(store)?;
    Ok(page)
}
