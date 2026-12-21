//! Read-only checkout history. These are authored changes, never reconstructed graph facts.

use super::{DIAGRAM_LIMIT, ReviewError, ServiceResult, proposed_scope};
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

/// A change to a named subject in the local operator's checkout.
#[derive(Debug, Serialize)]
pub struct TimelineEntry {
    /// Exact sequence, even for actions within the same second.
    pub revision: MemoryRevision,
    /// Recorded Unix time.
    pub recorded_at: i64,
    /// Stable model ID.
    pub subject: MemoryKey,
    /// Name then in use, including the last name before retirement.
    pub title: MemoryText,
    /// Unknown for events written without a publication stamp.
    pub origin: Option<ReviewOrigin>,
    /// Intent or event, without credentials, assignment or source payloads.
    pub change: RecordedChange,
}

/// Project earlier judgments for local readers only. A window grant never authorizes history.
fn entry(store: &AtlasStore, event: ReviewEvent) -> ServiceResult<TimelineEntry> {
    let request = event.request;
    let title = if let ReviewAction::Propose { scope } = &request.change {
        scope.title.clone()
    } else {
        let prior = store.review_at(&request.subject, request.expected_revision)?;
        if prior.last().map(|row| row.revision) != Some(request.expected_revision) {
            return Err(ReviewError::HistoryGap.into());
        }
        proposed_scope(&prior)
            .ok_or(ReviewError::HistoryGap)?
            .title
            .clone()
    };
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
        origin: event.origin,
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
}

/// Read local operator history across all subjects without resolving live source.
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
        events.truncate(usize::from(LIMIT));
        let next_before = events.last().filter(|_| more).map(|event| event.revision);
        let mut entries = Vec::with_capacity(events.len());
        for event in events {
            match entry(store, event) {
                Ok(row) => entries.push(row),
                Err(crate::ServiceError::Review(ReviewError::HistoryGap)) => gap = true,
                Err(error) => return Err(error),
            }
        }
        Ok(TimelinePage {
            project_instance,
            entries,
            next_before,
            gap,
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
    /// Containment or directed connection at that revision.
    pub boundary: Boundary,
}

/// Bounded historical model, independent of the current proposal index.
#[derive(Debug, Serialize)]
pub struct RecordedModel {
    /// Checkout binding.
    pub project_instance: ProjectInstanceId,
    /// The exact change that selected this point in the timeline.
    pub event: TimelineEntry,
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
        let event = entry(store, event)?;
        let mut rows = store.historical_proposals(at, after, DIAGRAM_LIMIT + 1)?;
        let more = rows.len() > usize::from(DIAGRAM_LIMIT);
        rows.truncate(usize::from(DIAGRAM_LIMIT));
        let next_after = rows.last().filter(|_| more).map(|row| row.revision);
        let mut entries = Vec::with_capacity(rows.len());
        for row in rows {
            let ReviewAction::Propose { scope } = row.request.change else {
                return Err(ReviewError::InvalidRecord.into());
            };
            entries.push(RecordedSubject {
                subject: row.request.subject,
                title: scope.title,
                boundary: scope.boundary,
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
        for item in &entries {
            match &item.boundary {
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
            entries,
            names,
            next_after,
        })
    })?;
    revalidate_selected_project_binding(store)?;
    Ok(page)
}
