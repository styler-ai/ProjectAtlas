//! Checkout-local architecture review history. Only accepted writes append versions.

pub(crate) mod impact;
pub mod steering;
pub use impact::{ChangedPath, ImpactReason, ReviewImpact};

use crate::{AtlasStore, DbError, DbResult};
use projectatlas_core::IndexGeneration;
use projectatlas_core::architecture::{
    ReviewAction, ReviewEvent, ReviewOrigin, ReviewRequest, Reviewer,
};
use projectatlas_core::memory::{MemoryKey, MemoryRevision};
use rusqlite::{Connection, OptionalExtension, Row, params};

/// Install in the caller's migration transaction. A subject has at most five current rows.
pub(crate) fn create_schema(connection: &Connection) -> DbResult<()> {
    connection.execute_batch(
        "CREATE TABLE architecture_reviews (
            revision INTEGER PRIMARY KEY CHECK(revision > 0),
            subject TEXT NOT NULL CHECK(length(subject) BETWEEN 1 AND 96),
            request_id TEXT NOT NULL UNIQUE CHECK(length(request_id) BETWEEN 1 AND 96),
            slot INTEGER NOT NULL CHECK(slot BETWEEN 1 AND 5),
            current INTEGER NOT NULL CHECK(current IN (0, 1)),
            recorded_at INTEGER NOT NULL CHECK(recorded_at >= 0),
            payload BLOB NOT NULL CHECK(length(payload) BETWEEN 1 AND 32768)
         ) STRICT;
         CREATE UNIQUE INDEX idx_architecture_current ON architecture_reviews(subject, slot)
            WHERE current = 1;
         CREATE INDEX idx_architecture_history ON architecture_reviews(subject, revision);
         CREATE TABLE architecture_inputs (
            subject TEXT NOT NULL CHECK(length(subject) BETWEEN 1 AND 96),
            kind TEXT NOT NULL CHECK(kind IN ('file','parent','endpoint')),
            input TEXT NOT NULL CHECK(length(input)>0),
            PRIMARY KEY(subject,kind,input)
         ) STRICT, WITHOUT ROWID;
         CREATE INDEX idx_architecture_input ON architecture_inputs(kind,input,subject);
         CREATE TABLE architecture_impact (
            kind TEXT NOT NULL CHECK(kind IN ('subject','path','limit')),
            key TEXT NOT NULL CHECK(length(key)>0),
            generation INTEGER NOT NULL CHECK(generation>0),
            reason TEXT NOT NULL CHECK(reason IN ('source','connection','scope','limit')),
            model_revision INTEGER NOT NULL DEFAULT 0 CHECK(model_revision>=0),
            PRIMARY KEY(kind,key)
         ) STRICT, WITHOUT ROWID;",
    )?;
    Ok(())
}

/// Keep prior records intact. Unknown provenance is never backfilled from today's graph.
pub(crate) fn add_timeline(connection: &Connection) -> DbResult<()> {
    connection.execute_batch(
        "ALTER TABLE architecture_reviews ADD COLUMN publication BLOB
             CHECK(publication IS NULL OR length(publication) BETWEEN 1 AND 4096);
         CREATE INDEX idx_architecture_versions ON architecture_reviews(subject,slot,revision);",
    )?;
    Ok(())
}

/// Each action advances only its own dimension. Prior decisions survive a new assessment.
fn slot(change: &ReviewAction) -> i64 {
    match change {
        ReviewAction::Propose { .. } | ReviewAction::Retire { .. } => 1,
        ReviewAction::Claim => 2,
        ReviewAction::Assess { .. } => 3,
        ReviewAction::Decide { .. } => 4,
        ReviewAction::Verify { .. } => 5,
    }
}

/// Evidence publication verified by the service before entering the short write transaction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReviewPublication {
    /// Complete source and relation publication.
    pub generation: IndexGeneration,
    /// Authored purposes read with that publication.
    pub purposes: u64,
    /// Model sequence guarding containment and cross-component references.
    pub reviews: MemoryRevision,
}

/// Read without including private payload bytes in diagnostics.
fn decode(store: &AtlasStore, row: &Row<'_>) -> DbResult<ReviewEvent> {
    let payload = row
        .get_ref(5)?
        .as_blob()
        .map_err(|_kind| DbError::ReviewInvalid)?;
    let (request, reviewer): (ReviewRequest, Option<Reviewer>) =
        serde_json::from_slice(payload).map_err(|_invalid| DbError::ReviewInvalid)?;
    if store.validated_project_instance_id != Some(request.project_instance)
        || request.subject.as_str()
            != row
                .get_ref(1)?
                .as_str()
                .map_err(|_kind| DbError::ReviewInvalid)?
        || request.request_id.as_str()
            != row
                .get_ref(2)?
                .as_str()
                .map_err(|_kind| DbError::ReviewInvalid)?
        || slot(&request.change) != row.get::<_, i64>(3)?
    {
        return Err(DbError::ReviewInvalid);
    }
    let origin = row
        .get_ref(6)?
        .as_blob_or_null()
        .map_err(|_kind| DbError::ReviewInvalid)?
        .map(|bytes| {
            serde_json::from_slice::<ReviewOrigin>(bytes).map_err(|_invalid| DbError::ReviewInvalid)
        })
        .transpose()?;
    if origin
        .as_ref()
        .is_some_and(|stamp| stamp.generation == IndexGeneration::ZERO)
    {
        return Err(DbError::ReviewInvalid);
    }
    Ok(ReviewEvent {
        origin,
        revision: MemoryRevision::try_from(row.get::<_, i64>(0)?)?,
        request,
        reviewer,
        recorded_at: row.get(4)?,
    })
}

/// Single subject lookup. Five rows at most, independent of history length.
const CURRENT: &str =
    "SELECT revision, subject, request_id, slot, recorded_at, payload, publication
    FROM architecture_reviews WHERE current = 1 AND subject = ?1 ORDER BY slot";

/// Stable continuation by subject for recovery and model projection.
const SUBJECTS: &str = "SELECT subject FROM architecture_reviews
    WHERE current = 1 AND slot = 1 AND subject > ?1 ORDER BY subject LIMIT ?2";

/// Same keyset as SUBJECTS, but read only the current proposal for each subject.
const PROPOSALS: &str =
    "SELECT revision, subject, request_id, slot, recorded_at, payload, publication
    FROM architecture_reviews WHERE current = 1 AND slot = 1 AND subject > ?1
    ORDER BY subject LIMIT ?2";

/// Never orphan a nested component or leave a relationship pointing at a retired endpoint.
const DEPENDENTS: &str = "SELECT EXISTS(SELECT 1 FROM architecture_inputs
    WHERE kind IN ('parent','endpoint') AND input = ?1)";

/// Five independent seeks reconstruct a subject at a requested model revision.
/// Each slot is complete, so intervening changes never require a linear replay.
const AT_REVISION: &str = "WITH slots(n) AS (VALUES(1),(2),(3),(4),(5))
    SELECT revision, subject, request_id, slot, recorded_at, payload, publication
    FROM architecture_reviews WHERE revision IN (
        SELECT (SELECT revision FROM architecture_reviews
                WHERE subject = ?1 AND slot = slots.n AND revision <= ?2
                ORDER BY revision DESC LIMIT 1)
        FROM slots
    ) ORDER BY revision";

/// A proposal is live from its revision until the next proposal or retirement.
/// Retirements have no successor and are never current. Seek backwards from the
/// requested point, excluding later additions and superseded IDs before LIMIT.
const MODEL_AT: &str =
    "SELECT revision, subject, request_id, slot, recorded_at, payload, publication
     FROM architecture_reviews AS a
     WHERE a.revision <= ?1 AND a.slot = 1 AND (a.current = 1 OR (
         SELECT b.revision FROM architecture_reviews AS b
         WHERE b.subject=a.subject AND b.slot=1 AND b.revision>a.revision
         ORDER BY b.revision LIMIT 1
     ) > ?2)
     ORDER BY a.revision DESC LIMIT ?3";

/// Bounded newest-first history without replaying unrelated subjects.
const HISTORY: &str =
    "SELECT revision, subject, request_id, slot, recorded_at, payload, publication
    FROM architecture_reviews WHERE subject = ?1 AND revision <= ?2 ORDER BY revision DESC LIMIT ?3";

impl AtlasStore {
    /// Decode only the rows selected by the bounded query, under this checkout's binding.
    fn read_review_events(
        &self,
        query: &str,
        values: impl rusqlite::Params,
    ) -> DbResult<Vec<ReviewEvent>> {
        let mut statement = self.connection.prepare_cached(query)?;
        let mut rows = statement.query(values)?;
        let mut events = Vec::new();
        while let Some(row) = rows.next()? {
            events.push(decode(self, row)?);
        }
        Ok(events)
    }

    /// Last committed review sequence, independent of graph, usage and memory activity.
    ///
    /// # Errors
    /// Returns storage errors or a corrupt revision.
    pub fn review_revision(&self) -> DbResult<MemoryRevision> {
        let last: i64 = self.connection.query_row(
            "SELECT coalesce(max(revision), 0) FROM architecture_reviews",
            [],
            |row| row.get(0),
        )?;
        Ok(MemoryRevision::try_from(last)?)
    }

    /// Read all dimensions of the current review for one stable subject.
    ///
    /// # Errors
    /// Returns an error if any row cannot be read or decoded.
    pub fn current_review(&self, subject: &MemoryKey) -> DbResult<Vec<ReviewEvent>> {
        self.read_review_events(CURRENT, [subject.as_str()])
    }

    /// Return a bounded page of subject keys after the previous page's last key.
    ///
    /// # Errors
    /// Returns read errors or an invalid subject.
    pub fn review_subjects(
        &self,
        after: Option<&MemoryKey>,
        limit: u8,
    ) -> DbResult<Vec<MemoryKey>> {
        let mut statement = self.connection.prepare_cached(SUBJECTS)?;
        let mut rows = statement.query(params![after.map_or("", MemoryKey::as_str), limit])?;
        let mut keys = Vec::new();
        while let Some(row) = rows.next()? {
            keys.push(MemoryKey::try_from(row.get::<_, String>(0)?)?);
        }
        Ok(keys)
    }

    /// Select reviewed subjects only. Unassessed proposals cannot crowd out findings.
    ///
    /// # Errors
    /// Fails on an invalid identity or unreadable checkout index.
    pub fn assessed_subjects(&self, limit: u8) -> DbResult<Vec<MemoryKey>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT subject FROM architecture_reviews WHERE current=1 AND slot=3
             ORDER BY subject LIMIT ?1",
        )?;
        let mut rows = statement.query([limit])?;
        let mut keys = Vec::new();
        while let Some(row) = rows.next()? {
            keys.push(MemoryKey::try_from(row.get::<_, String>(0)?)?);
        }
        Ok(keys)
    }

    /// Fetch current proposals in one seek, independent of assessment and decision history.
    ///
    /// # Errors
    /// Returns storage errors or a corrupt proposal, including a different project binding.
    pub fn review_proposals(
        &self,
        after: Option<&MemoryKey>,
        limit: u8,
    ) -> DbResult<Vec<ReviewEvent>> {
        self.read_review_events(
            PROPOSALS,
            params![after.map_or("", MemoryKey::as_str), limit],
        )
    }

    /// Whether this live component has a child or endpoint reference.
    ///
    /// # Errors
    /// Returns storage errors from the reverse-input lookup.
    pub fn review_has_dependents(&self, subject: &MemoryKey) -> DbResult<bool> {
        Ok(self
            .connection
            .prepare_cached(DEPENDENTS)?
            .query_row([subject.as_str()], |row| row.get(0))?)
    }

    /// Read the last authored version in each slot up to this checkout-wide revision.
    /// No current source, grant, assignment or live state is substituted for historical data.
    ///
    /// # Errors
    /// Returns storage errors or a corrupt event.
    pub fn review_at(
        &self,
        subject: &MemoryKey,
        revision: MemoryRevision,
    ) -> DbResult<Vec<ReviewEvent>> {
        self.read_review_events(AT_REVISION, params![subject.as_str(), revision.as_i64()])
    }

    /// Read up to sixteen earlier events for the requested subject.
    ///
    /// # Errors
    /// Returns an error on storage or decoding failure.
    pub fn review_history(
        &self,
        subject: &MemoryKey,
        before: Option<MemoryRevision>,
    ) -> DbResult<Vec<ReviewEvent>> {
        self.read_review_events(
            HISTORY,
            params![
                subject.as_str(),
                before.map_or(i64::MAX, |key| key.as_i64() - 1),
                16
            ],
        )
    }

    /// Read accepted changes across subjects in descending order, starting at an inclusive revision.
    ///
    /// # Errors
    /// Returns storage errors or a corrupt event.
    pub fn review_changes(&self, through: MemoryRevision, limit: u8) -> DbResult<Vec<ReviewEvent>> {
        self.read_review_events(
            "SELECT revision, subject, request_id, slot, recorded_at, payload, publication
             FROM architecture_reviews WHERE revision <= ?1 ORDER BY revision DESC LIMIT ?2",
            params![through.as_i64(), limit],
        )
    }

    /// Return only proposals active at the selected historical revision, newest first.
    ///
    /// # Errors
    /// Returns storage errors or a corrupt event.
    pub fn historical_proposals(
        &self,
        at: MemoryRevision,
        after: Option<MemoryRevision>,
        limit: u8,
    ) -> DbResult<Vec<ReviewEvent>> {
        let start = after.map_or(at.as_i64(), |key| (key.as_i64() - 1).min(at.as_i64()));
        self.read_review_events(MODEL_AT, params![start, at.as_i64(), limit])
    }

    /// Recover the original receipt on retry, even after later decisions.
    ///
    /// # Errors
    /// Rejects different inputs or actors using the same request ID, and wrong-root reads.
    pub fn review_receipt(
        &self,
        request: &ReviewRequest,
        reviewer: Option<&Reviewer>,
    ) -> DbResult<Option<MemoryRevision>> {
        if self.validated_project_instance_id != Some(request.project_instance) {
            return Err(DbError::ReviewConflict);
        }
        let mut statement = self.connection.prepare_cached(
            "SELECT revision, subject, request_id, slot, recorded_at, payload, publication
             FROM architecture_reviews WHERE request_id = ?1",
        )?;
        let mut rows = statement.query([request.request_id.as_str()])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let event = decode(self, row)?;
        if event.request != *request || event.reviewer.as_ref() != reviewer {
            return Err(DbError::ReviewRequestReused);
        }
        Ok(Some(event.revision))
    }

    /// Append one service-validated change while the author, subject and publication still match.
    ///
    /// # Errors
    /// Rejects a stale publication, changed assignment, request collision or oversized payload.
    /// A failed insert leaves the previous version current.
    pub fn commit_review(
        &self,
        publication: ReviewPublication,
        request: &ReviewRequest,
        reviewer: Option<&Reviewer>,
        now: i64,
    ) -> DbResult<MemoryRevision> {
        self.commit_observed_review(publication, request, reviewer, now, None, None)
    }

    /// Commit the review with the service's scoped file fingerprint and optional Git observation.
    ///
    /// # Errors
    /// Same conditional write and receipt checks as [`Self::commit_review`].
    pub fn commit_observed_review(
        &self,
        publication: ReviewPublication,
        request: &ReviewRequest,
        reviewer: Option<&Reviewer>,
        now: i64,
        files: Option<MemoryKey>,
        checkout: Option<projectatlas_core::architecture::ReviewCheckout>,
    ) -> DbResult<MemoryRevision> {
        let payload =
            serde_json::to_vec(&(request, reviewer)).map_err(|_invalid| DbError::ReviewInvalid)?;
        let origin = serde_json::to_vec(&ReviewOrigin {
            generation: publication.generation,
            purposes: publication.purposes,
            files,
            checkout,
        })
        .map_err(|_invalid| DbError::ReviewInvalid)?;
        if payload.len() > 32768 {
            return Err(DbError::ReviewInvalid);
        }
        self.with_validated_write(|connection| {
            if let Some(reviewer) = reviewer {
                self.require_active_assignment(&reviewer.target, reviewer.assignment_revision)?;
            }
            if let Some(revision) = self.review_receipt(request, reviewer)? {
                return Ok(revision);
            }
            let subject = request.subject.as_str();
            let last: Option<(i64, bool)> = connection.query_row(
                "SELECT revision, current FROM architecture_reviews WHERE subject = ?1 ORDER BY revision DESC LIMIT 1",
                [subject], |row| Ok((row.get(0)?, row.get(1)?)),
            ).optional()?;
            // A retired identity cannot silently become an unrelated component.
            if last.unwrap_or((0, true)) != (request.expected_revision.as_i64(), true)
                || self.repository_graph_generation()? != Some(publication.generation)
                || self.authored_purpose_revision()? != publication.purposes
                || self.review_revision()? != publication.reviews
            {
                return Err(DbError::ReviewConflict);
            }
            let next = publication.reviews.next()?;
            let dimension = slot(&request.change);
            let retire = matches!(request.change, ReviewAction::Retire { .. });
            if retire {
                if reviewer.is_some() || self.review_has_dependents(&request.subject)? {
                    return Err(DbError::ReviewConflict);
                }
                impact::propagate_model(connection,subject,publication.generation,next,true)?;
                if connection.execute(
                    "UPDATE architecture_reviews SET current=0 WHERE current=1 AND subject=?1",
                    [subject],
                )? == 0 {
                    return Err(DbError::ReviewConflict);
                }
                connection.execute("DELETE FROM architecture_inputs WHERE subject=?1", [subject])?;
                connection.execute("DELETE FROM architecture_impact WHERE kind='subject' AND key=?1", [subject])?;
            } else {
                connection.execute(
                    "UPDATE architecture_reviews SET current = 0 WHERE current = 1 AND subject = ?1 AND slot = ?2",
                    params![subject, dimension],
                )?;
            }
            connection.execute(
                "INSERT INTO architecture_reviews(revision, subject, request_id, slot, current, recorded_at, payload, publication)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![next.as_i64(), subject, request.request_id.as_str(), dimension, !retire, now, payload, origin],
            )?;
            if let ReviewAction::Propose { scope } = &request.change {
                if last.is_some() {
                    impact::propagate_model(connection,subject,publication.generation,next,true)?;
                }
                impact::replace_inputs(connection,subject,scope)?;
                impact::propagate_model(connection,subject,publication.generation,next,true)?;
            } else if matches!(request.change,ReviewAction::Decide{..}) {
                impact::propagate_model(connection,subject,publication.generation,next,false)?;
            }
            Ok(next)
        })
    }
}

/// The local operator may discard optional publication stamps, never the audit or receipts.
#[derive(Debug, serde::Serialize)]
pub struct ReviewCompaction {
    /// Checkout observed for this preview.
    pub project_instance: projectatlas_core::graph::ProjectInstanceId,
    /// Latest authored revision, always retained.
    pub head: MemoryRevision,
    /// Last revision already compacted before the operation.
    pub previous: MemoryRevision,
    /// Inclusive end of the bounded cleanup batch.
    pub through: MemoryRevision,
    /// Approximate provenance bytes eligible in this batch, excluding SQLite overhead.
    pub bytes: u64,
    /// A later batch can release more metadata.
    pub more: bool,
    /// Echo this value with the same limits to confirm the preview.
    pub preview_token: Option<String>,
}

impl AtlasStore {
    /// Last compacted publication. Authored records remain readable on both sides.
    ///
    /// # Errors
    /// Returns storage errors or invalid retention metadata.
    pub fn compacted_review_origin(&self) -> DbResult<MemoryRevision> {
        let value: Option<String> = self
            .connection
            .prepare_cached("SELECT value FROM metadata WHERE key='architecture_origin_through'")?
            .query_row([], |row| row.get(0))
            .optional()?;
        value.map_or(Ok(MemoryRevision::INITIAL), |v| {
            Ok(MemoryRevision::try_from(v)?)
        })
    }

    /// Preview or apply one batch of optional provenance cleanup, outside the review writer.
    /// The indexed latest slot at any revision remains a complete authored checkpoint.
    ///
    /// # Errors
    /// Returns an error on a stale preview, missing project binding, inconsistent sequence or failed write.
    pub fn compact_review_origins(
        &self,
        now: i64,
        keep_days: Option<u32>,
        max_bytes: Option<u64>,
        token: Option<&str>,
    ) -> DbResult<ReviewCompaction> {
        const BATCH: i64 = 512;
        if keep_days.is_none() && max_bytes.is_none() || now < 0 {
            return Err(DbError::ReviewInvalid);
        }
        let project_instance = self.captured_project_binding()?.project_instance_id;
        let head = self.review_revision()?;
        let previous = self.compacted_review_origin()?;
        let cutoff = keep_days.map(|days| now.saturating_sub(i64::from(days) * 86_400));
        let end = previous.as_i64().saturating_add(BATCH);
        let mut through = previous;
        let mut bytes = 0;
        let mut remaining = max_bytes.unwrap_or(u64::MAX);
        let mut more = false;
        {
            // Stream only lengths and timestamps before taking any writer lock.
            let mut query = self.connection.prepare(
                "SELECT revision, recorded_at, coalesce(length(publication),0)
                 FROM architecture_reviews WHERE revision > ?1 ORDER BY revision DESC",
            )?;
            let mut rows = query.query([previous.as_i64()])?;
            let mut expected = head.as_i64();
            let mut expired = false;
            while let Some(row) = rows.next()? {
                let revision: i64 = row.get(0)?;
                if revision != expected {
                    return Err(DbError::ReviewConflict);
                }
                expected -= 1;
                let recorded: i64 = row.get(1)?;
                let size = u64::from(row.get::<_, u32>(2)?);
                if revision != head.as_i64() {
                    expired |= cutoff.is_some_and(|time| recorded < time) || size > remaining;
                }
                if expired {
                    if revision > end {
                        more = true;
                        continue;
                    }
                    if through == previous {
                        through = MemoryRevision::try_from(revision)?;
                    }
                    bytes += size;
                } else {
                    remaining = remaining.saturating_sub(size);
                }
            }
            if expected != previous.as_i64()
                || previous != MemoryRevision::INITIAL && previous >= head
            {
                return Err(DbError::ReviewInvalid);
            }
        }
        let mut plan = ReviewCompaction {
            project_instance,
            head,
            previous,
            through,
            bytes,
            more,
            preview_token: None,
        };
        let stamp = serde_json::to_vec(&(&plan, keep_days, max_bytes))
            .map_err(|_encoding| DbError::ReviewInvalid)?;
        let tag = blake3::hash(&stamp).to_hex();
        let Some(token) = token else {
            plan.preview_token = Some(tag.to_string());
            return Ok(plan);
        };
        if tag.as_str() != token {
            return Err(DbError::ReviewConflict);
        }
        self.with_validated_write(|connection|{
            if self.review_revision()?!=head || self.compacted_review_origin()?!=previous {
                return Err(DbError::ReviewConflict);
            }
            if through!=previous {
                let count=connection.execute(
                    "UPDATE architecture_reviews SET publication=NULL WHERE revision>?1 AND revision<=?2",
                    params![previous.as_i64(),through.as_i64()],
                )?;
                if i64::try_from(count).ok()!=Some(through.as_i64()-previous.as_i64()) {
                    return Err(DbError::ReviewConflict);
                }
                crate::set_metadata(connection,"architecture_origin_through",&through.as_i64().to_string())?;
            }
            Ok(plan)
        })
    }
}

#[cfg(test)]
pub(crate) mod tests;
