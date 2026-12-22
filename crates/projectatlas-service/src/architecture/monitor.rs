//! Read-only Architecture Monitor over admitted, checkout-local review events.

use super::{
    AssessmentOutcome, AtlasStore, Disposition, MemoryKey, MemoryRevision, ReviewAction,
    ReviewError, ReviewEvent, ReviewState, ServiceResult, inspect, proposed_scope, publication,
    revalidate_selected_project_binding, selected_project_binding, with_index_read_snapshot,
};
use projectatlas_core::{
    architecture::{Assessment, FindingConfidence, FindingImpact},
    memory::MemoryText,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Effects are explicit. A claim, proposal, failed check or redirect never resolves a finding.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingChange {
    /// First report for this subject.
    Reported,
    /// Another assessment after a recorded resolution.
    Reopened,
    /// Changed evidence or explanation without a new finding.
    Reassessed,
    /// An unsuccessful check leaves the report open.
    Failed,
    /// Accepted and tested.
    Fixed,
    /// Explicit operator exception.
    Exception,
    /// Explicit operator dismissal.
    Dismissed,
}

/// Shared filters for one checkout. Pagination never affects the totals.
#[derive(Default, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MonitorQuery {
    /// One explicitly assessed topic.
    pub topic: Option<MemoryKey>,
    /// Consequence assigned by the reviewer.
    pub impact: Option<FindingImpact>,
    /// Strength of the evidence.
    pub confidence: Option<FindingConfidence>,
    /// Current state only. Never projected onto past events.
    pub status: Option<ReviewState>,
    /// Exact component or connection.
    pub subject: Option<MemoryKey>,
    /// Exact reviewer instance.
    pub agent: Option<MemoryKey>,
    /// Text in the report or recommendation.
    pub search: Option<MemoryText>,
    /// Retained historical revision.
    pub at: Option<MemoryRevision>,
    /// Exclusive subject cursor.
    pub after: Option<MemoryKey>,
}

impl MonitorQuery {
    /// Apply the same assessment filters to the chart, breakdown and detail page.
    fn includes(&self, event: &ReviewEvent, assessment: &Assessment) -> bool {
        if self
            .subject
            .as_ref()
            .is_some_and(|k| k != &event.request.subject)
            || self.agent.as_ref().is_some_and(|k| {
                event
                    .reviewer
                    .as_ref()
                    .is_none_or(|a| &a.target.agent_instance != k)
            })
        {
            return false;
        }
        if let Some(needle) = &self.search {
            let needle = needle.as_str().to_lowercase();
            if ![&assessment.finding, &assessment.recommendation]
                .iter()
                .any(|text| text.as_str().to_lowercase().contains(&needle))
            {
                return false;
            }
        }
        if let Some(AssessmentOutcome::Finding { impact, confidence }) = assessment.outcome {
            self.impact.is_none_or(|v| impact == v)
                && self.confidence.is_none_or(|v| confidence == v)
        } else {
            self.impact.is_none() && self.confidence.is_none()
        }
    }

    /// Tags overlap. A subject contributes at most once to the total.
    fn tagged(&self, assessment: &Assessment) -> bool {
        self.topic
            .as_ref()
            .is_none_or(|tag| assessment.tags.contains(tag))
    }
}

/// State derived only from recorded actions, never from today's freshness or prose.
#[derive(Default)]
struct Finding {
    /// Most recent explicit finding, even if it has since been closed.
    report: Option<MemoryRevision>,
    /// Unresolved, including deferred work.
    open: bool,
    /// The latest classified assessment matched the requested scope, including a clean observation.
    selected: bool,
}

impl Finding {
    /// Replay one already-authorized transition in commit order.
    fn apply(&mut self, event: &ReviewEvent, query: &MonitorQuery) -> Option<FindingChange> {
        let change = match &event.request.change {
            ReviewAction::Assess { assessment } => {
                self.selected = assessment.outcome.is_some()
                    && query.includes(event, assessment)
                    && query.tagged(assessment);
                if !matches!(assessment.outcome, Some(AssessmentOutcome::Finding { .. })) {
                    return None;
                }
                let prior = self.report.replace(event.revision);
                if self.open {
                    FindingChange::Reassessed
                } else if prior.is_some() {
                    FindingChange::Reopened
                } else {
                    FindingChange::Reported
                }
            }
            ReviewAction::Verify { passed: false, .. } if self.open => {
                return Some(FindingChange::Failed);
            }
            ReviewAction::Verify { passed: true, .. } if self.open => FindingChange::Fixed,
            ReviewAction::Decide {
                disposition: Disposition::Exception,
                ..
            } if self.open => FindingChange::Exception,
            ReviewAction::Decide {
                disposition: Disposition::Dismiss,
                ..
            } if self.open => FindingChange::Dismissed,
            _ => return None,
        };
        self.open = matches!(
            change,
            FindingChange::Reported | FindingChange::Reopened | FindingChange::Reassessed
        );
        Some(change)
    }

    /// Replay the current version of each dimension at a known revision.
    fn reconstruct(events: &[ReviewEvent], query: &MonitorQuery) -> Self {
        let mut state = Self::default();
        for event in events {
            state.apply(event, query);
        }
        state
    }

    /// Filter a subject once even if topics overlap.
    fn matches(&self) -> bool {
        self.open && self.selected
    }
}

/// A reassessment cannot silently replace an open finding with a positive observation.
pub(super) fn open_finding(events: &[ReviewEvent]) -> bool {
    Finding::reconstruct(events, &MonitorQuery::default()).open
}

/// One classified assessment linked to its selected component or connection.
#[derive(Debug, Serialize)]
pub struct AssessmentRow {
    /// Stable checkout-local identity.
    pub subject: MemoryKey,
    /// Current subject title, even when the report concerns a previous revision.
    pub title: MemoryText,
    /// Relationship identities are distinct from component keys on the canvas.
    pub relationship: bool,
    /// Revision of the agent's report.
    pub revision: MemoryRevision,
    /// Report time in Unix seconds.
    pub recorded_at: i64,
    /// Exact agent that published the report.
    pub agent: MemoryKey,
    /// Reviewer-authored rationale, evidence strength and alternatives.
    pub assessment: Assessment,
    /// Current review progress. Historical reports have no live status.
    pub state: Option<ReviewState>,
    /// A current concern can be opened for review. No execution permission is implied.
    pub can_apply: bool,
}

/// One signed change in the series, tied to the event that caused it.
#[derive(Debug, Serialize)]
pub struct Observation {
    /// Revision after the change.
    pub revision: MemoryRevision,
    /// Seconds since the Unix epoch.
    pub recorded_at: i64,
    /// Event category. The first retained baseline has no inferred change.
    pub change: Option<FindingChange>,
    /// Deduplicated open total after this event.
    pub open: usize,
}

/// Coverage of an explicitly reviewed topic.
#[derive(Default, Debug, Serialize)]
pub struct Topic {
    /// Distinct open subjects with this tag.
    pub open: usize,
    /// Subjects explicitly assessed for this topic.
    pub checked: usize,
    /// Reviews no longer confirmed by current evidence.
    pub stale: usize,
    /// In review or waiting for the operator or verifier.
    pub pending: usize,
    /// Latest verification failed.
    pub failed: usize,
    /// Older reports without a classification.
    pub unclassified: usize,
    /// Impact of open findings, independent of paging.
    pub impact: BTreeMap<FindingImpact, usize>,
    /// Evidence strength of open findings.
    pub confidence: BTreeMap<FindingConfidence, usize>,
    /// Most recent assessment, in Unix seconds.
    pub latest: i64,
}

/// Bounded findings and observations from a single local checkout.
#[derive(Debug, Serialize)]
pub struct Monitor {
    /// Last review revision in this checkout.
    pub head: MemoryRevision,
    /// Optional historical revision selected by the operator.
    pub at: Option<MemoryRevision>,
    /// Classified assessments in the selected scope.
    pub checked: usize,
    /// Unique open findings in the selected scope.
    pub open: usize,
    /// Topic counts can overlap. Do not sum them to obtain the total.
    pub topics: BTreeMap<MemoryKey, Topic>,
    /// Latest comparable changes, oldest first.
    pub trend: Vec<Observation>,
    /// One page of the findings behind the headline.
    pub opportunities: Vec<AssessmentRow>,
    /// Current positive assessments, only when requested with the observed status.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub observations: Vec<AssessmentRow>,
    /// Resume the list after this subject without changing counts.
    pub next_after: Option<MemoryKey>,
    /// Earlier or inaccessible records cannot establish a full trend.
    pub gap: bool,
    /// Some subjects or evidence could not be included.
    pub partial: bool,
    /// Older reports without an explicit classification.
    pub unclassified: usize,
}

/// Count classified assessments and add at most one result for this subject.
fn collect(
    report: &mut Monitor,
    events: &[ReviewEvent],
    state: Option<ReviewState>,
    query: &MonitorQuery,
) -> ServiceResult<()> {
    let Some((event, assessment)) =
        events
            .iter()
            .rev()
            .find_map(|event| match &event.request.change {
                ReviewAction::Assess { assessment } => Some((event, assessment)),
                _ => None,
            })
    else {
        return Ok(());
    };
    if !query.includes(event, assessment)
        || query.status.is_some_and(|status| Some(status) != state)
    {
        return Ok(());
    }
    let finding = Finding::reconstruct(events, query);
    for tag in &assessment.tags {
        let bar = report.topics.entry(tag.clone()).or_default();
        bar.latest = bar.latest.max(event.recorded_at);
        if assessment.outcome.is_none() {
            bar.unclassified += 1;
            continue;
        }
        bar.checked += 1;
        match state {
            Some(ReviewState::NeedsReassessment) => bar.stale += 1,
            Some(
                ReviewState::InReview
                | ReviewState::Pending
                | ReviewState::AwaitingDecision
                | ReviewState::AwaitingVerification,
            ) => bar.pending += 1,
            Some(ReviewState::Failed) => bar.failed += 1,
            _ => {}
        }
        if finding.open
            && let Some(AssessmentOutcome::Finding { impact, confidence }) = assessment.outcome
        {
            bar.open += 1;
            *bar.impact.entry(impact).or_default() += 1;
            *bar.confidence.entry(confidence).or_default() += 1;
        }
    }
    if !query.tagged(assessment) {
        return Ok(());
    }
    if assessment.outcome.is_none() {
        report.unclassified += 1;
        return Ok(());
    }
    report.checked += 1;
    let rows = if finding.open {
        report.open += 1;
        &mut report.opportunities
    } else if query.status == Some(ReviewState::Observed)
        && assessment.outcome == Some(AssessmentOutcome::Observation)
    {
        &mut report.observations
    } else {
        return Ok(());
    };
    let subject = &event.request.subject;
    if query.after.as_ref().is_some_and(|key| subject <= key) {
        return Ok(());
    }
    if rows.len() == 8 {
        report.next_after = rows.last().map(|row| row.subject.clone());
        return Ok(());
    }
    let scope = proposed_scope(events).ok_or(ReviewError::HistoryGap)?;
    let agent = event.reviewer.as_ref().ok_or(ReviewError::InvalidRecord)?;
    rows.push(AssessmentRow {
        subject: subject.clone(),
        title: scope.title.clone(),
        relationship: matches!(scope.boundary, super::Boundary::Relationship { .. }),
        revision: event.revision,
        recorded_at: event.recorded_at,
        agent: agent.target.agent_instance.clone(),
        assessment: assessment.clone(),
        can_apply: finding.open && state.is_some_and(ReviewState::permits_proposal),
        state,
    });
    Ok(())
}

/// Read the same review evidence for the CLI and the local operator's Center.
/// History is limited to the currently accessible cohort. Missing evidence breaks the line.
///
/// # Errors
/// Rejects a stale checkout, unavailable historical revision or corrupt review.
pub fn read_monitor(store: &AtlasStore, now: i64, query: &MonitorQuery) -> ServiceResult<Monitor> {
    const LIMIT: u8 = 64;
    let at = query.at;
    if query.status.is_some() && at.is_some() {
        return Err(ReviewError::InvalidScope.into());
    }
    let project = selected_project_binding(store)?.project_instance_id;
    let result = with_index_read_snapshot(store, || {
        let published = publication(store)?;
        let head = published.reviews;
        let mut subjects = store.assessed_subjects(LIMIT + 1)?;
        let partial = subjects.len() > usize::from(LIMIT);
        subjects.truncate(usize::from(LIMIT));
        let mut report = Monitor {
            head,
            at,
            checked: 0,
            open: 0,
            topics: BTreeMap::new(),
            trend: Vec::new(),
            opportunities: Vec::new(),
            observations: Vec::new(),
            next_after: None,
            gap: false,
            partial,
            unclassified: 0,
        };
        let compacted = store.compacted_review_origin()?;
        let mut history = store.review_changes(head, 129)?;
        history.retain(|event| event.revision > compacted);
        history.reverse();
        let start = history.first().map_or(0, |event| event.revision.as_i64());
        let gap = (head != MemoryRevision::INITIAL && history.is_empty())
            || history
                .iter()
                .zip(start..)
                .any(|(event, rev)| event.revision.as_i64() != rev)
            || history.last().is_some_and(|event| event.revision != head);
        let segment = history
            .windows(2)
            .rev()
            .find(|pair| super::timeline::checkout_changed(&pair[0], &pair[1]) != Some(false))
            .map(|pair| &pair[1]);
        let mut floor = segment.map_or(start, |event| event.revision.as_i64());
        for event in &history {
            if matches!(event.request.change, ReviewAction::Retire { .. }) {
                floor = floor.max(event.revision.as_i64());
            }
        }
        report.gap = gap || floor > 1;
        if at.is_some_and(|rev| {
            gap || rev.as_i64() < floor || rev > head || rev == MemoryRevision::INITIAL
        }) {
            return Err(ReviewError::HistoryGap.into());
        }
        let mut states = BTreeMap::new();
        let mut baseline = floor;
        let mut comparable = true;
        for key in subjects {
            let (detail, _) = inspect(store, &key, None, now, project, published.generation)?;
            if detail.missing > 0 {
                report.partial = true;
                continue;
            }
            if let Some(rev) = at {
                let past = store.review_at(&key, rev)?;
                if let Some(scope) = proposed_scope(&past)
                    && Some(scope) != proposed_scope(&detail.events)
                    && super::evidence_revision(store, project, published.generation, scope, None)?
                        .1
                        > 0
                {
                    return Err(ReviewError::HistoryGap.into());
                }
                collect(&mut report, &past, None, query)?;
            } else {
                collect(&mut report, &detail.events, Some(detail.state), query)?;
            }
            let initial = if floor > 1 {
                let base =
                    MemoryRevision::try_from(floor).map_err(projectatlas_db::DbError::from)?;
                let prior = store.review_at(&key, base)?;
                // A finding from an earlier branch cannot seed this period. Resume
                // only once each affected subject has been assessed here.
                if let Some(old) = prior
                    .iter()
                    .find(|e| matches!(e.request.change, ReviewAction::Assess { .. }))
                    && (old.revision <= compacted
                        || segment.is_some_and(|first| old.revision < first.revision)
                        || history.first().is_some_and(|first| {
                            old.revision < first.revision
                                && super::timeline::checkout_changed(old, first) != Some(false)
                        }))
                {
                    if let Some(fresh) = history.iter().find(|e| {
                        e.revision > base
                            && e.request.subject == key
                            && matches!(e.request.change, ReviewAction::Assess { .. })
                    }) {
                        baseline = baseline.max(fresh.revision.as_i64());
                    } else {
                        comparable = false;
                    }
                }
                Finding::reconstruct(&prior, query)
            } else {
                Finding::default()
            };
            states.insert(key, initial);
        }
        if at.is_some_and(|rev| report.partial || !comparable || rev.as_i64() < baseline) {
            return Err(ReviewError::HistoryGap.into());
        }
        if report.partial || gap || !comparable {
            report.gap = true;
            return Ok(report);
        }
        if query.status.is_some() {
            return Ok(report);
        }
        // Use the current retention and retirement floor, but never project beyond a selected point.
        for event in &history {
            if at.is_some_and(|end| event.revision > end) {
                break;
            }
            if event.revision.as_i64() < floor {
                continue;
            }
            let revision = event.revision.as_i64();
            let mut change = None;
            if (floor <= 1 || revision > floor)
                && let Some(state) = states.get_mut(&event.request.subject)
            {
                let before = state.matches();
                let effect = state.apply(event, query);
                let current = state.matches();
                if before != current || current && effect != Some(FindingChange::Reassessed) {
                    change = effect;
                }
            }
            if baseline > 1 && revision == baseline {
                // A new segment alone cannot establish a zero for an unrelated topic.
                if !states.values().any(|state| state.selected) {
                    continue;
                }
                change = None;
            } else if revision < baseline || change.is_none() {
                continue;
            }
            let open = states.values().filter(|state| state.matches()).count();
            report.trend.push(Observation {
                revision: event.revision,
                recorded_at: event.recorded_at,
                change,
                open,
            });
        }
        Ok(report)
    })?;
    revalidate_selected_project_binding(store)?;
    Ok(result)
}
