//! Capture both sides of changed connections before a graph replacement loses them.
//! These are review hints, never findings or accepted architectural decisions.

use crate::{AtlasStore, DbError, DbResult, IndexPublicationGuard};
use projectatlas_core::{
    IndexGeneration, IndexWorkControl, IndexWorkStage,
    architecture::{Boundary, ReviewScope},
    memory::{MemoryKey, MemoryRevision},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::BTreeMap;

/// Keep only the most recent independent checklist edit, never its body.
const TASK_PROGRESS: &str = "isolated_task_progress";

/// Bound recursive scope expansion independently of the size of the source delta.
const WORK_LIMIT: u16 = 512;

/// A reason to inspect the new publication. No inferred intent.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImpactReason {
    /// A file was added, removed or changed.
    Source,
    /// The file is a directly related caller or dependency.
    Connection,
    /// A related component, connection or descendant changed.
    Scope,
    /// The publication crossed the bounded discovery limit.
    Limit,
}

impl ImpactReason {
    /// Stable names for the persisted reason.
    const fn as_str(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Connection => "connection",
            Self::Scope => "scope",
            Self::Limit => "limit",
        }
    }
}

/// Last affected generation. A subsequent assessment can cover this exact version.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct ReviewImpact {
    /// Graph generation that superseded the previous evidence.
    pub generation: IndexGeneration,
    /// Why the subject needs attention.
    pub reason: ImpactReason,
    /// The proposal or decision that changed this scope without a source edit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_revision: Option<MemoryRevision>,
}

/// A changed source without a proposed responsibility.
#[derive(Debug, Serialize)]
pub struct ChangedPath {
    /// Repository-relative file or deleted file.
    pub path: String,
    /// Last change, coalesced by path.
    pub impact: ReviewImpact,
}

/// Rebuild the inverse inputs only when the agent replaces a proposal.
pub(super) fn replace_inputs(
    connection: &Connection,
    subject: &str,
    scope: &ReviewScope,
) -> DbResult<()> {
    connection.execute(
        "DELETE FROM architecture_inputs WHERE subject=?1",
        [subject],
    )?;
    let mut file = connection.prepare_cached(
        "INSERT INTO architecture_inputs(subject,kind,input) VALUES(?1,'file',?2)
         ON CONFLICT DO NOTHING",
    )?;
    let mut covered = connection
        .prepare_cached("DELETE FROM architecture_impact WHERE kind='path' AND key=?1")?;
    for evidence in &scope.evidence {
        let path = evidence.path.path().as_str();
        file.execute([subject, path])?;
        covered.execute([path])?;
    }
    let mut dependent = connection
        .prepare_cached("INSERT INTO architecture_inputs(subject,kind,input) VALUES(?1,?2,?3)")?;
    let mut link = |kind: &str, key: &MemoryKey| -> DbResult<()> {
        dependent.execute([subject, kind, key.as_str()])?;
        Ok(())
    };
    match &scope.boundary {
        Boundary::Component {
            parent: Some(owner),
        } => link("parent", owner)?,
        Boundary::Component { parent: None } => {}
        Boundary::Relationship { from, to } => {
            link("endpoint", from)?;
            link("endpoint", to)?;
        }
    }
    Ok(())
}

/// Seek both adjacency indexes. Containment belongs to the proposed hierarchy.
pub(super) const ENDPOINTS: &str = "
    SELECT b.repository_path,r.relation_key FROM graph_entities a
    JOIN graph_relations r ON r.source_entity_key=a.entity_key
    JOIN graph_entities b ON b.entity_key=r.target_entity_key
    WHERE a.repository_path=?1 AND r.relation_kind!='contains'
      AND b.repository_path IS NOT NULL AND b.repository_path!=?1
    UNION ALL
    SELECT b.repository_path,r.relation_key FROM graph_entities a
    JOIN graph_relations r ON r.target_entity_key=a.entity_key
    JOIN graph_entities b ON b.entity_key=r.source_entity_key
    WHERE a.repository_path=?1 AND r.relation_kind!='contains'
      AND b.repository_path IS NOT NULL AND b.repository_path!=?1
    ";

/// Step from an evidence path to its direct subjects, then endpoints and ancestors.
pub(super) const SUBJECTS: &str = "
    WITH RECURSIVE touched(subject,direct) AS (
        SELECT seed,1 FROM (
            SELECT subject AS seed FROM architecture_inputs WHERE kind='file' AND input=?1
            UNION ALL SELECT ?3 WHERE ?3 IS NOT NULL
        )
        UNION
        SELECT i.subject,0 FROM touched t JOIN architecture_inputs i
          ON i.input=t.subject AND i.kind='endpoint' WHERE t.direct=1
        UNION
        SELECT i.input,0 FROM touched t JOIN architecture_inputs i
          ON i.subject=t.subject AND i.kind IN ('parent','endpoint')
          WHERE i.kind='parent' OR ?3 IS NULL OR (t.direct=1 AND ?4)
        LIMIT ?2
    ) SELECT subject,direct FROM touched";

/// Coalesce the latest cause in the same transaction that changed its evidence.
const RECORD: &str = "INSERT INTO architecture_impact(kind,key,generation,reason,model_revision)
    VALUES(?1,?2,?3,?4,?5) ON CONFLICT(kind,key) DO UPDATE SET
    generation=excluded.generation,reason=excluded.reason,model_revision=excluded.model_revision";

/// Record the previous and replacement responsibilities. A decision travels to
/// consuming scopes only, so reviewing an edge cannot expire its own prerequisites.
pub(super) fn propagate_model(
    connection: &Connection,
    subject: &str,
    generation: IndexGeneration,
    revision: MemoryRevision,
    proposal: bool,
) -> DbResult<()> {
    let generation =
        i64::try_from(generation.get()).map_err(|_value| DbError::PublicationGenerationOverflow)?;
    let mut touched = connection.prepare_cached(SUBJECTS)?;
    let mut update = connection.prepare_cached(RECORD)?;
    let mut rows = touched.query(params![
        rusqlite::types::Null,
        WORK_LIMIT + 1,
        subject,
        proposal
    ])?;
    let mut remaining = WORK_LIMIT;
    while let Some(row) = rows.next()? {
        if remaining == 0 {
            update.execute(params![
                "limit",
                ".",
                generation,
                ImpactReason::Limit.as_str(),
                revision.as_i64()
            ])?;
            break;
        }
        remaining -= 1;
        let key: String = row.get(0)?;
        if key != subject {
            update.execute(params![
                "subject",
                key,
                generation,
                ImpactReason::Scope.as_str(),
                revision.as_i64()
            ])?;
        }
    }
    Ok(())
}

/// Work tables live only on this writer. The outer publication transaction
/// rolls back both the scratch rows and pending work on any failure.
fn prepare_delta(connection: &Connection) -> DbResult<()> {
    connection.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS review_delta(
            path TEXT PRIMARY KEY, source INTEGER NOT NULL
         ) WITHOUT ROWID;",
    )?;
    Ok(())
}

/// Gather the old and new neighbors of changed sources. An endpoint may itself
/// have changed, in which case the direct cause wins.
const QUEUE: &str =
    "INSERT INTO temp.review_delta(path,source) VALUES(?1,0) ON CONFLICT DO NOTHING";

/// Stream path-local relation keys without buffering a high-degree adjacency list.
fn visit_edges(
    connection: &Connection,
    files: &str,
    mut visit: impl FnMut(&str, &str, &[u8]) -> DbResult<()>,
) -> DbResult<()> {
    let mut seeds = connection.prepare_cached(files)?;
    let mut paths = seeds.query([])?;
    let mut edges = connection.prepare_cached(ENDPOINTS)?;
    while let Some(row) = paths.next()? {
        let path: String = row.get(0)?;
        let mut rows = edges.query([&path])?;
        while let Some(edge) = rows.next()? {
            let neighbor: String = edge.get(0)?;
            let key = edge
                .get_ref(1)?
                .as_blob()
                .map_err(|_kind| DbError::ReviewInvalid)?;
            visit(&path, &neighbor, key)?;
        }
    }
    Ok(())
}

/// A full parser rebuild can replace connections with the same file bytes.
/// Remember only edges touching a proposed scope for the duration of this write.
const REFERENCED: &str =
    "SELECT DISTINCT input FROM architecture_inputs WHERE kind='file' ORDER BY input";

/// Capture the old side before replacing the graph. Use stable keys, not labels.
pub(crate) fn capture_connections(
    connection: &Connection,
    control: Option<&IndexWorkControl>,
) -> DbResult<bool> {
    if !connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM architecture_inputs WHERE kind='file')",
        [],
        |row| row.get::<_, bool>(0),
    )? {
        return Ok(false);
    }
    prepare_delta(connection)?;
    connection.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS review_prior(
            relation BLOB PRIMARY KEY, path TEXT NOT NULL, neighbor TEXT NOT NULL
        ) WITHOUT ROWID;",
    )?;
    let mut prior = connection
        .prepare_cached("INSERT INTO temp.review_prior VALUES(?1,?2,?3) ON CONFLICT DO NOTHING")?;
    crate::with_sqlite_read_progress(connection, control, IndexWorkStage::Publication, || {
        visit_edges(connection, REFERENCED, |path, neighbor, key| {
            prior.execute(params![key, path, neighbor])?;
            Ok(())
        })
    })?;
    Ok(true)
}

/// Record both endpoints of additions and removals, leaving unchanged edges alone.
pub(crate) fn reconcile_connections(
    connection: &Connection,
    control: Option<&IndexWorkControl>,
) -> DbResult<()> {
    crate::with_sqlite_read_progress(connection, control, IndexWorkStage::Publication, || {
        let mut prior = connection
            .prepare_cached("SELECT EXISTS(SELECT 1 FROM temp.review_prior WHERE relation=?1)")?;
        let mut queue = connection.prepare_cached(QUEUE)?;
        visit_edges(connection, REFERENCED, |path, neighbor, key| {
            if !prior.query_row([key], |row| row.get::<_, bool>(0))? {
                queue.execute([path])?;
                queue.execute([neighbor])?;
            }
            Ok(())
        })?;
        connection.execute_batch(
            "DELETE FROM temp.review_prior WHERE EXISTS (
                SELECT 1 FROM graph_relations r WHERE r.relation_key=review_prior.relation);
             INSERT INTO temp.review_delta SELECT path,0 FROM temp.review_prior WHERE true ON CONFLICT DO NOTHING;
             INSERT INTO temp.review_delta SELECT neighbor,0 FROM temp.review_prior WHERE true ON CONFLICT DO NOTHING;
             DELETE FROM temp.review_prior;")?;
        Ok(())
    })
}

impl IndexPublicationGuard<'_> {
    /// Record a verified isolated task edit in the same transaction as its generation.
    ///
    /// # Errors
    /// Fails if the generation cannot advance or the marker cannot be saved.
    pub fn record_task_progress(&self, path: &str) -> DbResult<()> {
        let next = self
            .previous_generation
            .checked_next()
            .ok_or(DbError::PublicationGenerationOverflow)?;
        crate::set_metadata(
            &self.store.connection,
            TASK_PROGRESS,
            &format!("{next}:{path}"),
        )
    }

    /// Compare a complete ordered replacement before the first source row changes.
    ///
    /// # Errors
    /// Fails on cancellation, storage failure or duplicate staging.
    pub fn stage_full_review_impact(
        &mut self,
        nodes: &[projectatlas_core::Node],
        control: &projectatlas_core::IndexWorkControl,
    ) -> DbResult<()> {
        self.collect_impact(Some(control), |store, record| {
            store.visit_source_comparison(nodes, control, |live, old| {
                if matches!((live,old),(Some(a),Some(b)) if a.same_indexed_source(b)) {
                    return Ok(());
                }
                if let Some(node) = live
                    .filter(|n| n.kind == projectatlas_core::NodeKind::File)
                    .or_else(|| old.filter(|n| n.kind == projectatlas_core::NodeKind::File))
                {
                    record(&node.path)?;
                }
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Capture the exact incremental delta before changing its source or graph rows.
    ///
    /// # Errors
    /// Rejects duplicate staging or a failure to read the old graph.
    pub fn stage_review_impact<'a>(
        &mut self,
        paths: impl IntoIterator<Item = &'a str>,
        control: Option<&IndexWorkControl>,
    ) -> DbResult<()> {
        self.collect_impact(control, |_, record| paths.into_iter().try_for_each(record))
    }

    /// Initial indexing establishes the baseline without inventing historical changes.
    fn collect_impact(
        &mut self,
        control: Option<&IndexWorkControl>,
        collect: impl FnOnce(&AtlasStore, &mut dyn FnMut(&str) -> DbResult<()>) -> DbResult<()>,
    ) -> DbResult<()> {
        if self.previous_generation == IndexGeneration::ZERO {
            return Ok(());
        }
        if self.review_delta {
            return Err(DbError::ReviewInvalid);
        }
        let connection = &self.store.connection;
        prepare_delta(connection)?;
        let mut stage = connection.prepare_cached(
            "INSERT INTO temp.review_delta(path,source) VALUES(?1,1) ON CONFLICT DO NOTHING",
        )?;
        collect(self.store, &mut |path| {
            if let Some(control) = control {
                control.check(IndexWorkStage::Publication)?;
            }
            stage.execute([path])?;
            Ok(())
        })?;
        crate::with_sqlite_read_progress(connection, control, IndexWorkStage::Publication, || {
            neighbors(connection)
        })?;
        self.review_delta = true;
        Ok(())
    }
}

/// Materialize only direct keys before adding neighbors to the same table.
fn neighbors(connection: &Connection) -> DbResult<()> {
    let mut queue = connection.prepare_cached(QUEUE)?;
    visit_edges(
        connection,
        "WITH files AS MATERIALIZED (SELECT path FROM temp.review_delta WHERE source=1)
        SELECT path FROM files",
        |_, other, _| {
            queue.execute([other])?;
            Ok(())
        },
    )
}

/// Persist every uncovered file before applying the bounded recursive scope walk.
pub(crate) fn publish(connection: &Connection, generation: IndexGeneration) -> DbResult<()> {
    neighbors(connection)?;
    let generation = i64::try_from(generation.get())
        .map_err(|_overflow| DbError::PublicationGenerationOverflow)?;
    connection.execute(
        "INSERT INTO architecture_impact(kind,key,generation,reason)
         SELECT 'path',d.path,?1,CASE d.source WHEN 1 THEN 'source' ELSE 'connection' END
         FROM temp.review_delta d WHERE NOT EXISTS(
           SELECT 1 FROM architecture_inputs WHERE kind='file' AND input=d.path
         ) ON CONFLICT(kind,key) DO UPDATE SET generation=excluded.generation,reason=excluded.reason",
         [generation])?;
    let mut touched = connection.prepare_cached(SUBJECTS)?;
    let mut update = connection.prepare_cached(RECORD)?;
    let mut subjects = BTreeMap::<String, ImpactReason>::new();
    let mut budget = WORK_LIMIT;
    let mut paths = connection.prepare_cached(
        "SELECT path,source FROM temp.review_delta d
        WHERE EXISTS(SELECT 1 FROM architecture_inputs WHERE kind='file' AND input=d.path)",
    )?;
    let mut files = paths.query([])?;
    'paths: while let Some(file) = files.next()? {
        let path: String = file.get(0)?;
        let reason = if file.get::<_, bool>(1)? {
            ImpactReason::Source
        } else {
            ImpactReason::Connection
        };
        let mut rows = touched.query(params![path, budget + 1, rusqlite::types::Null, false])?;
        while let Some(row) = rows.next()? {
            if budget == 0 {
                update.execute(params![
                    "limit",
                    ".",
                    generation,
                    ImpactReason::Limit.as_str(),
                    0
                ])?;
                break 'paths;
            }
            budget -= 1;
            let key: String = row.get(0)?;
            let cause = if row.get::<_, bool>(1)? {
                reason
            } else {
                ImpactReason::Scope
            };
            subjects
                .entry(key)
                .and_modify(|previous| *previous = (*previous).min(cause))
                .or_insert(cause);
        }
    }
    drop(files);
    for (subject, reason) in subjects {
        update.execute(params!["subject", subject, generation, reason.as_str(), 0])?;
    }
    connection.execute("DELETE FROM temp.review_delta", [])?;
    Ok(())
}

/// Decode the stored closed set without returning raw database contents in diagnostics.
fn impact(generation: i64, reason: &str, model_revision: i64) -> DbResult<ReviewImpact> {
    Ok(ReviewImpact {
        model_revision: (model_revision != 0)
            .then(|| MemoryRevision::try_from(model_revision))
            .transpose()?,
        generation: IndexGeneration::new(
            u64::try_from(generation).map_err(|_value| DbError::ReviewInvalid)?,
        ),
        reason: [
            ImpactReason::Source,
            ImpactReason::Connection,
            ImpactReason::Scope,
            ImpactReason::Limit,
        ]
        .into_iter()
        .find(|value| value.as_str() == reason)
        .ok_or(DbError::ReviewInvalid)?,
    })
}

impl AtlasStore {
    /// Recover a single verified change even when another process published it.
    ///
    /// # Errors
    /// Reports storage failures. Stale or missing markers never authorize reuse.
    pub fn task_progress_path(&self, generation: IndexGeneration) -> DbResult<Option<String>> {
        let row: Option<String> = self
            .connection
            .prepare_cached("SELECT value FROM metadata WHERE key=?1")?
            .query_row([TASK_PROGRESS], |row| row.get(0))
            .optional()?;
        Ok(row.and_then(|value| {
            value
                .strip_prefix(&format!("{generation}:"))
                .map(str::to_owned)
        }))
    }

    /// Does a proposal or a cross-file graph relation rely on this file?
    ///
    /// # Errors
    /// Reports failures reading the indexed source or its dependencies.
    pub fn has_review_connections(&self, path: &str) -> DbResult<bool> {
        let direct: bool = self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM architecture_inputs WHERE kind='file' AND input=?1)",
            [path],
            |row| row.get(0),
        )?;
        Ok(direct || self.connection.prepare_cached(ENDPOINTS)?.exists([path])?)
    }

    /// Unknown targets have no inbound edge. A missing coverage row also
    /// leaves caller discovery uncertain, as does exceeding the file budget.
    ///
    /// # Errors
    /// Reports an interrupted read or change of publication.
    pub fn review_inbound_incomplete(
        &self,
        project: projectatlas_core::graph::ProjectInstanceId,
        generation: IndexGeneration,
        control: &IndexWorkControl,
    ) -> DbResult<bool> {
        use projectatlas_core::{graph::GraphRelationKind, symbols::RelationKind};
        if self.repository_graph_has_relation_gaps(
            project,
            generation,
            |kind| kind != GraphRelationKind::Legacy(RelationKind::Contains),
            Some(control),
        )? {
            return Ok(true);
        }
        crate::with_sqlite_read_progress(
            &self.connection,
            Some(control),
            IndexWorkStage::RepositoryTraversal,
            || {
                Ok(self.connection.query_row(
                    "SELECT COUNT(*) > ?1 OR COUNT(*) FILTER (WHERE NOT EXISTS (
                         SELECT 1 FROM graph_coverage g
                         WHERE g.scope_kind='path' AND g.scope_path=f.path
                           AND g.relation_scope IS NULL AND g.relation_kind IS NULL
                           AND g.project_instance_id=?2
                     )) > 0
                     FROM (SELECT path FROM nodes WHERE kind='file' LIMIT ?1+1) f",
                    params![WORK_LIMIT, &project.as_bytes()[..]],
                    |row| row.get(0),
                )?)
            },
        )
    }

    /// Compare direct callers and dependencies without including project-specific keys.
    /// Missing hashes or a high-degree file require a conservative review.
    ///
    /// # Errors
    /// Reports an interrupted or invalid graph read.
    pub fn review_connections(
        &self,
        path: &str,
        control: &IndexWorkControl,
    ) -> DbResult<Option<Vec<[u8; 32]>>> {
        let sql = format!(
            "SELECT n.content_hash, r.relation_kind, r.relation_scope, r.confidence, r.completeness,
                    a.repository_path, a.entity_kind, a.symbol_name, a.symbol_kind, a.symbol_parent, a.symbol_signature,
                    b.repository_path, b.entity_kind, b.symbol_name, b.symbol_kind, b.symbol_parent, b.symbol_signature
             FROM ({ENDPOINTS}) edge
             JOIN graph_relations r ON r.relation_key=edge.relation_key
             JOIN graph_entities a ON a.entity_key=r.source_entity_key
             JOIN graph_entities b ON b.entity_key=r.target_entity_key
             JOIN nodes n ON n.path=edge.repository_path"
        );
        crate::with_sqlite_read_progress(
            &self.connection,
            Some(control),
            IndexWorkStage::RepositoryTraversal,
            || {
                let mut query = self.connection.prepare_cached(&sql)?;
                let mut rows = query.query([path])?;
                let mut connections = Vec::new();
                while let Some(row) = rows.next()? {
                    if connections.len() == usize::from(WORK_LIMIT)
                        || row.get_ref(0)? == rusqlite::types::ValueRef::Null
                    {
                        return Ok(None);
                    }
                    let mut digest = blake3::Hasher::new();
                    for i in 0..row.as_ref().column_count() {
                        let field = row
                            .get_ref(i)?
                            .as_str_or_null()
                            .map_err(|_type| DbError::ReviewInvalid)?;
                        digest.update(&serde_json::to_vec(&field)?);
                    }
                    connections.push(*digest.finalize().as_bytes());
                }
                connections.sort_unstable();
                Ok(Some(connections))
            },
        )
    }

    /// Most recent incomplete discovery, or the latest invalidation of the supplied subject.
    ///
    /// # Errors
    /// Reports an invalid reason, generation or storage failure.
    pub fn review_impact(&self, subject: Option<&MemoryKey>) -> DbResult<Option<ReviewImpact>> {
        let row: Option<(i64, String, i64)> = self
            .connection
            .prepare_cached(
                "SELECT generation,reason,model_revision FROM architecture_impact
             WHERE (kind='subject' AND key=?1) OR (kind='limit' AND key='.')
             ORDER BY generation DESC,model_revision DESC,kind LIMIT 1",
            )?
            .query_row([subject.map(MemoryKey::as_str)], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?;
        row.map(|(generation, reason, revision)| impact(generation, &reason, revision))
            .transpose()
    }

    /// Recover affected files that have not yet been included in a proposal.
    ///
    /// # Errors
    /// Reports invalid state or a failed SQLite read.
    pub fn unassigned_review_paths(
        &self,
        after: Option<&str>,
        limit: u8,
    ) -> DbResult<Vec<ChangedPath>> {
        let mut stmt = self.connection.prepare_cached(
            "SELECT key,generation,reason FROM architecture_impact
             WHERE kind='path' AND key>?1 ORDER BY key LIMIT ?2",
        )?;
        let mut rows = stmt.query(params![after.unwrap_or_default(), limit])?;
        let mut changes = Vec::new();
        while let Some(row) = rows.next()? {
            changes.push(ChangedPath {
                path: row.get(0)?,
                impact: impact(row.get(1)?, &row.get::<_, String>(2)?, 0)?,
            });
        }
        Ok(changes)
    }
}
