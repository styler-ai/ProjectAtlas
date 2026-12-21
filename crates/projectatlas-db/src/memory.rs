//! Worktree-local authored Memory Atlas storage, independent of source publication.

use crate::{AtlasStore, DbError, DbResult};
use projectatlas_core::graph::ProjectInstanceId;
use projectatlas_core::memory::{
    MemoryAttribution, MemoryBudgetLimits, MemoryFact, MemoryIdentity, MemoryInitiative,
    MemoryKind, MemoryRevision, MemoryUsage, StoredMemoryFact,
};
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::num::NonZeroU32;

mod maintenance;
mod read;
mod write;

pub use maintenance::{MemoryCleanupReport, MemoryValidationReport};
pub use read::MemoryAgentStoreSnapshot;
pub use write::MemoryWriteAuthority;

#[cfg(test)]
mod tests;

/// Stable storage contract for Memory Atlas. Filter columns and lane stamps are
/// independent of encoded content so bounded reads and comparisons stay in SQL.
const MEMORY_SCHEMA_SQL: &str = "
    CREATE TABLE memory_atlas_state (
        singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
        sequence INTEGER NOT NULL CHECK (sequence >= 0),
        shared_revision INTEGER NOT NULL CHECK (shared_revision BETWEEN 0 AND sequence),
        retained_bytes INTEGER NOT NULL CHECK (retained_bytes >= 0),
        retained_rows INTEGER NOT NULL CHECK (retained_rows >= 0),
        checkpoint_rows INTEGER NOT NULL CHECK (checkpoint_rows BETWEEN 0 AND retained_rows),
        cursor_key BLOB NOT NULL CHECK (length(cursor_key) = 32)
    ) STRICT;

    CREATE TABLE memory_atlas_facts (
        kind TEXT NOT NULL CHECK (kind IN (
            'project_goal', 'project_scope', 'architecture', 'system_pattern', 'technical_context',
            'decision', 'workflow', 'skill_route', 'plugin_route', 'checkpoint'
        )),
        stable_key TEXT NOT NULL CHECK (length(stable_key) > 0),
        reviewed INTEGER NOT NULL CHECK (reviewed IN (0, 1)),
        initiative_key TEXT,
        expires_at INTEGER CHECK (expires_at IS NULL OR (kind = 'checkpoint' AND expires_at > 0)),
        revision INTEGER NOT NULL CHECK (revision > 0),
        updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
        payload TEXT NOT NULL CHECK (json_valid(payload) AND json_type(payload) = 'object'),
        retained_bytes INTEGER NOT NULL CHECK (retained_bytes = length(CAST(payload AS BLOB))),
        PRIMARY KEY (kind, stable_key)
    ) STRICT, WITHOUT ROWID;

    CREATE INDEX idx_memory_facts_project
        ON memory_atlas_facts (kind, stable_key)
        WHERE reviewed = 1 AND initiative_key IS NULL;

    CREATE UNIQUE INDEX idx_memory_facts_skill_identity
        ON memory_atlas_facts (
            COALESCE(initiative_key, ''), json_extract(payload, '$.fact.body.route.selector')
        )
        WHERE reviewed = 1 AND kind = 'skill_route';
    CREATE INDEX idx_memory_facts_initiative
        ON memory_atlas_facts (initiative_key, reviewed, kind, stable_key)
        WHERE initiative_key IS NOT NULL;
    CREATE INDEX idx_memory_facts_expiry
        ON memory_atlas_facts (expires_at, kind, stable_key)
        WHERE expires_at IS NOT NULL;

    CREATE TABLE memory_atlas_assignments (
        agent_instance TEXT NOT NULL CHECK (length(agent_instance) > 0),
        assignment_key TEXT NOT NULL CHECK (length(assignment_key) > 0),
        status TEXT NOT NULL CHECK (status IN ('active', 'completed', 'cancelled')),
        assignment_revision INTEGER NOT NULL CHECK (assignment_revision > 0),
        checkpoint_revision INTEGER NOT NULL CHECK (checkpoint_revision >= 0),
        updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
        shareable TEXT NOT NULL CHECK (json_valid(shareable) AND json_type(shareable) = 'object'),
        private_terms TEXT NOT NULL CHECK (json_valid(private_terms) AND json_type(private_terms) = 'object'),
        retained_bytes INTEGER NOT NULL CHECK (retained_bytes =
            length(CAST(shareable AS BLOB)) + length(CAST(private_terms AS BLOB))),
        PRIMARY KEY (agent_instance, assignment_key)
    ) STRICT, WITHOUT ROWID;

    CREATE INDEX idx_memory_assignments_active
        ON memory_atlas_assignments (agent_instance, assignment_key) WHERE status = 'active';

    CREATE INDEX idx_memory_assignments_terminal_age
        ON memory_atlas_assignments (updated_at, agent_instance, assignment_key)
        WHERE status IN ('completed', 'cancelled');

    CREATE TABLE memory_atlas_checkpoints (
        agent_instance TEXT NOT NULL,
        assignment_key TEXT NOT NULL,
        slot TEXT NOT NULL CHECK (slot IN ('current', 'prior')),
        revision INTEGER NOT NULL CHECK (revision > 0),
        assignment_revision INTEGER NOT NULL CHECK (assignment_revision > 0),
        updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
        expires_at INTEGER CHECK (expires_at IS NULL OR (slot = 'prior' AND expires_at > 0)),
        payload TEXT NOT NULL CHECK (json_valid(payload) AND json_type(payload) = 'object'),
        retained_bytes INTEGER NOT NULL CHECK (retained_bytes = length(CAST(payload AS BLOB))),
        PRIMARY KEY (agent_instance, assignment_key, slot),
        FOREIGN KEY (agent_instance, assignment_key)
            REFERENCES memory_atlas_assignments (agent_instance, assignment_key) ON DELETE CASCADE,
        CHECK (slot = 'current' OR expires_at IS NOT NULL)
    ) STRICT, WITHOUT ROWID;

    CREATE INDEX idx_memory_checkpoints_expiry
        ON memory_atlas_checkpoints (expires_at, agent_instance, assignment_key)
        WHERE slot = 'prior';

    CREATE TABLE memory_atlas_handoffs (
        agent_instance TEXT NOT NULL,
        assignment_key TEXT NOT NULL,
        revision INTEGER NOT NULL CHECK (revision > 0),
        assignment_revision INTEGER NOT NULL CHECK (assignment_revision > 0),
        published_at INTEGER NOT NULL CHECK (published_at >= 0),
        payload TEXT NOT NULL CHECK (json_valid(payload) AND json_type(payload) = 'object'),
        retained_bytes INTEGER NOT NULL CHECK (retained_bytes = length(CAST(payload AS BLOB))),
        PRIMARY KEY (agent_instance, assignment_key),
        FOREIGN KEY (agent_instance, assignment_key)
            REFERENCES memory_atlas_assignments (agent_instance, assignment_key) ON DELETE CASCADE
    ) STRICT, WITHOUT ROWID;

    INSERT INTO memory_atlas_state
        (singleton, sequence, shared_revision, retained_bytes, retained_rows, checkpoint_rows, cursor_key)
        VALUES (1, 0, 0, 0, 0, 0, randomblob(32));
";

/// Create the authored storage in the caller's migration transaction.
pub(crate) fn create_schema(connection: &Connection) -> DbResult<()> {
    connection.execute_batch(MEMORY_SCHEMA_SQL)?;
    Ok(())
}

/// Clear all authored Memory Atlas state in an unpublished worktree copy.
/// The copy remains isolated until the hydration owner publishes it.
pub(crate) fn clear_for_hydration(connection: &Connection) -> DbResult<()> {
    connection.execute_batch(
        "DELETE FROM memory_atlas_handoffs;
         DELETE FROM memory_atlas_checkpoints;
         DELETE FROM memory_atlas_assignments;
         DELETE FROM memory_atlas_facts;
         UPDATE memory_atlas_state
             SET sequence = 0, shared_revision = 0,
                 retained_bytes = 0, retained_rows = 0, checkpoint_rows = 0, cursor_key = randomblob(32)
             WHERE singleton = 1;",
    )?;
    Ok(())
}

/// Shared fact selection applied in SQLite before materializing caller-visible rows.
#[derive(Clone, Copy)]
pub enum MemoryFactFilter<'scope> {
    /// Project-wide reviewed context, leaving issue-specific facts to the explicit issue filter.
    Project,
    /// Reviewed facts of one responsibility, including any associated initiative.
    Kind(MemoryKind),
    /// A specific kind from exclusively project-wide context.
    ProjectKind(MemoryKind),
    /// Reviewed facts scoped to the exact active issue or specification task.
    Initiative(&'scope MemoryInitiative),
    /// One exact reviewed fact identity.
    Exact(&'scope MemoryIdentity),
}

/// Metadata bound to an exact project identity and authoring snapshot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MemoryStoreState {
    /// Unique database identity for this worktree.
    pub project_instance: ProjectInstanceId,
    /// Last sequence advanced by any authored scope.
    pub sequence: MemoryRevision,
    /// Latest revision of shared project context.
    pub shared_revision: MemoryRevision,
    /// Accounted row, checkpoint, and UTF-8 bytes within this snapshot.
    pub usage: MemoryUsage,
}

/// One bounded fact selection and the metadata read in the same transaction.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MemoryStorePage {
    /// Exact sequence, usage, and worktree binding.
    pub state: MemoryStoreState,
    /// Decoded fact rows within the applied SQL limit.
    pub facts: Vec<StoredMemoryFact>,
    /// The bounded SQL query established that one more eligible row exists.
    pub more: bool,
}

/// Shared authored content. Sequence and time live in normalized SQL columns.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct FactPayload {
    /// Attribution supplied by the admitted mutation route.
    attribution: MemoryAttribution,
    /// Typed replacement content originally supplied by an authorized caller.
    fact: MemoryFact,
}

/// Indexed read of all current reviewed project-wide facts.
const PROJECT_FACT_PAGE: &str = "
    SELECT kind, stable_key, revision, updated_at, payload
    FROM memory_atlas_facts
    INDEXED BY idx_memory_facts_project
    WHERE reviewed = 1 AND initiative_key IS NULL AND (expires_at IS NULL OR expires_at > ?1)
    ORDER BY kind, stable_key LIMIT ?2 OFFSET ?3";
/// Indexed read of one known kind, ordered by canonical identity.
const KIND_FACT_PAGE: &str = "
    SELECT kind, stable_key, revision, updated_at, payload
    FROM memory_atlas_facts
    WHERE reviewed = 1 AND kind = ?3 AND (expires_at IS NULL OR expires_at > ?1)
    ORDER BY stable_key LIMIT ?2 OFFSET ?4";
/// Read a specific kind restricted to reviewed project-wide context.
const PROJECT_KIND_PAGE: &str = "
    SELECT kind, stable_key, revision, updated_at, payload
    FROM memory_atlas_facts INDEXED BY idx_memory_facts_project
    WHERE reviewed = 1 AND initiative_key IS NULL AND kind = ?3
      AND (expires_at IS NULL OR expires_at > ?1)
    ORDER BY stable_key LIMIT ?2 OFFSET ?4";
/// Indexed read of one exact active initiative's current facts.
const INITIATIVE_FACT_PAGE: &str = "
    SELECT kind, stable_key, revision, updated_at, payload
    FROM memory_atlas_facts
    WHERE initiative_key = ?3 AND reviewed = 1 AND (expires_at IS NULL OR expires_at > ?1)
    ORDER BY kind, stable_key LIMIT ?2 OFFSET ?4";
/// Primary-key read of one stable identity.
const EXACT_FACT_PAGE: &str = "
    SELECT kind, stable_key, revision, updated_at, payload
    FROM memory_atlas_facts
    WHERE kind = ?2 AND stable_key = ?3 AND reviewed = 1 AND (expires_at IS NULL OR expires_at > ?1)
    LIMIT 1";

/// Filter exact scopes, select logical fact/skill keys and bound them before decoding payloads.
const APPLICABLE_FACT_PAGE: &str = "
    WITH eligible AS MATERIALIZED (
        SELECT kind, stable_key, initiative_key FROM memory_atlas_facts
        INDEXED BY idx_memory_facts_project
        WHERE reviewed = 1 AND initiative_key IS NULL AND (expires_at IS NULL OR expires_at > ?1)
          AND (?3 IS NULL OR kind = ?3) AND (?4 IS NULL OR stable_key = ?4)
        UNION ALL
        SELECT kind, stable_key, initiative_key FROM memory_atlas_facts
        INDEXED BY idx_memory_facts_initiative
        WHERE reviewed = 1 AND initiative_key = ?2 AND (expires_at IS NULL OR expires_at > ?1)
          AND (?3 IS NULL OR kind = ?3) AND (?4 IS NULL OR stable_key = ?4)
    ),
    members AS MATERIALIZED (
        SELECT e.kind, e.stable_key, e.initiative_key,
               CASE WHEN ?5 AND e.kind = 'skill_route'
                    THEN json_extract(f.payload, '$.fact.body.route.selector')
                    ELSE e.stable_key END AS item,
               CASE WHEN ?5 THEN CASE e.kind
                    WHEN 'project_goal' THEN 0 WHEN 'project_scope' THEN 1 WHEN 'skill_route' THEN 2
                    WHEN 'architecture' THEN 3 WHEN 'system_pattern' THEN 4 WHEN 'technical_context' THEN 5
                    WHEN 'checkpoint' THEN 6 WHEN 'decision' THEN 7 WHEN 'workflow' THEN 8 ELSE 9 END
                    ELSE 0 END AS priority,
               CASE WHEN ?5 AND e.kind = 'skill_route'
                    THEN (e.initiative_key IS NOT NULL) * 65536
                         + json_extract(f.payload, '$.fact.body.route.read_order')
                    WHEN ?5 AND ?6 IS NOT NULL
                    THEN NOT atlas_memory_contains(json_extract(f.payload, '$.fact.summary'), ?6)
                    ELSE 0 END AS relevance
        FROM eligible AS e JOIN memory_atlas_facts AS f USING (kind, stable_key)
    ),
    selected AS MATERIALIZED (
        SELECT kind, item, MIN(priority) AS priority, MIN(relevance) AS relevance
        FROM members GROUP BY kind, item
        ORDER BY priority, relevance, kind, item LIMIT ?7 OFFSET ?8
    )
    SELECT f.kind, f.stable_key, f.revision, f.updated_at, f.payload, s.item
    FROM selected AS s JOIN members AS m USING (kind, item)
    JOIN memory_atlas_facts AS f USING (kind, stable_key)
    ORDER BY s.priority, s.relevance, s.kind, s.item, m.initiative_key, m.stable_key";

/// Scope and ranking controls for an exact memory recovery or list query.
#[derive(Clone, Copy)]
pub struct MemoryFactPageSelection<'scope> {
    /// Exact initiative permitted alongside project context, when applicable.
    pub initiative: Option<&'scope MemoryInitiative>,
    /// Explicit exact reviewed fact selector, when requested.
    pub identity: Option<&'scope MemoryIdentity>,
    /// Optional shared responsibility filter.
    pub kind: Option<MemoryKind>,
    /// Rank context and deduplicate applicable skill routes.
    pub ranked: bool,
    /// Case-folded query used by ranked recovery.
    pub query: Option<&'scope str>,
}

/// Scoped logical page, with at most two payloads per merged skill route.
pub struct MemoryApplicablePage {
    /// Eligible payloads selected by the logical row limit.
    pub facts: Vec<StoredMemoryFact>,
    /// Whether a further logical item exists under the exact filters.
    pub more: bool,
}

impl AtlasStore {
    /// Return content-free Memory Atlas metadata for the exact selected project.
    ///
    /// # Errors
    ///
    /// Returns an error when the captured database binding no longer matches,
    /// a compatible exact-root atlas was not selected, or the state is invalid.
    pub fn memory_store_state(&self) -> DbResult<MemoryStoreState> {
        self.with_memory_snapshot(load_state)
    }

    /// Authenticate a Memory Atlas continuation through the selected database's private key.
    ///
    /// # Errors
    ///
    /// Returns an error when the verified binding changed or the private store key is invalid.
    pub fn sign_memory_cursor(&self, bytes: &[u8]) -> DbResult<blake3::Hash> {
        self.with_memory_snapshot(|connection, _project| sign_memory_context(connection, bytes))
    }

    /// Read a bounded shared-context page under one exact worktree snapshot.
    ///
    /// # Errors
    ///
    /// Returns an error when the selected database binding changed, a bound is
    /// unrepresentable, `SQLite` refuses the read, or decoded state is invalid.
    pub fn memory_fact_page(
        &self,
        filter: MemoryFactFilter<'_>,
        evaluated_at: u64,
        offset: u32,
        limit: NonZeroU32,
    ) -> DbResult<MemoryStorePage> {
        let evaluated_at =
            i64::try_from(evaluated_at).map_err(|_range| DbError::MemoryStateInvalid)?;
        let limit = limit.get().min(MemoryBudgetLimits::MAXIMUM.recovery_rows);
        let offset = offset.min(MemoryBudgetLimits::MAXIMUM.rows);
        self.with_memory_snapshot(|connection, project_instance| {
            let state = load_state(connection, project_instance)?;
            let (facts, more) = load_fact_page(connection, filter, evaluated_at, offset, limit)?;
            Ok(MemoryStorePage { state, facts, more })
        })
    }

    /// Select a bounded logical page under the exact project and admitted initiative.
    ///
    /// # Errors
    ///
    /// Returns an error when the root, query, SQLite connection, or selected records are invalid.
    pub fn memory_applicable_page(
        &self,
        selection: MemoryFactPageSelection<'_>,
        evaluated_at: u64,
        offset: u32,
        limit: NonZeroU32,
    ) -> DbResult<MemoryApplicablePage> {
        let time = i64::try_from(evaluated_at).map_err(|_range| DbError::MemoryStateInvalid)?;
        let initiative = selection.initiative.map(initiative_key).transpose()?;
        let kind = selection.identity.map(|id| id.kind).or(selection.kind);
        let key = selection.identity.map(|id| id.key.as_str());
        let limit = limit.get().min(MemoryBudgetLimits::MAXIMUM.recovery_rows);
        let offset = offset.min(MemoryBudgetLimits::MAXIMUM.rows);
        self.with_memory_snapshot(|connection, _project| {
            register_memory_contains(connection)?;
            let mut query = connection.prepare_cached(APPLICABLE_FACT_PAGE)?;
            let mut rows = query.query(params![
                time,
                initiative,
                kind.map(MemoryKind::as_str),
                key,
                selection.ranked,
                selection.query,
                limit + 1,
                offset
            ])?;
            let mut facts = Vec::new();
            let mut prior = None;
            let mut returned = 0;
            while let Some(row) = rows.next()? {
                let identity = (row.get::<_, String>(0)?, row.get::<_, String>(5)?);
                if prior.as_ref() != Some(&identity) {
                    if returned == limit {
                        return Ok(MemoryApplicablePage { facts, more: true });
                    }
                    returned += 1;
                    prior = Some(identity);
                }
                facts.push(decode_fact(row)?);
            }
            Ok(MemoryApplicablePage { facts, more: false })
        })
    }

    /// Run under the active root-bound read snapshot, or open a standalone read transaction.
    fn with_memory_snapshot<T>(
        &self,
        read: impl FnOnce(&Connection, ProjectInstanceId) -> DbResult<T>,
    ) -> DbResult<T> {
        let root = self
            .validated_project_root_identity
            .as_ref()
            .ok_or(DbError::ProjectRootMissing)?;
        let project_instance = self
            .validated_project_instance_id
            .ok_or(DbError::ProjectInstanceIdentityMissing)?;
        // A review can check a claim under the source writer. The outer
        // transaction owns commit and rollback for both kinds of snapshot.
        if self.has_active_transaction() {
            crate::schema::validate_active_native_binding(
                &self.connection,
                Some(root),
                Some(project_instance),
            )?;
            return read(&self.connection, project_instance);
        }
        let transaction =
            Transaction::new_unchecked(&self.connection, TransactionBehavior::Deferred)?;
        crate::schema::validate_active_native_binding(
            &transaction,
            Some(root),
            Some(project_instance),
        )?;
        let result = read(&transaction, project_instance)?;
        transaction.commit()?;
        Ok(result)
    }
}

/// Install the recovery-local Unicode match without storing a second copy of authored prose.
fn register_memory_contains(connection: &Connection) -> DbResult<()> {
    connection.create_scalar_function(
        "atlas_memory_contains",
        2,
        FunctionFlags::SQLITE_DETERMINISTIC | FunctionFlags::SQLITE_DIRECTONLY,
        |context| {
            let summary = context.get::<Option<String>>(0)?;
            let query = context.get::<String>(1)?;
            Ok(summary.is_some_and(|summary| summary.to_lowercase().contains(query.as_str())))
        },
    )?;
    Ok(())
}

/// Read the singleton in the already admitted snapshot or write transaction.
fn load_state(
    connection: &Connection,
    project_instance: ProjectInstanceId,
) -> DbResult<MemoryStoreState> {
    let (sequence, shared_revision, usage) = connection.query_row(
        "SELECT sequence, shared_revision, retained_bytes, retained_rows, checkpoint_rows
         FROM memory_atlas_state WHERE singleton = 1",
        [],
        |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                MemoryUsage {
                    retained_bytes: row.get(2)?,
                    rows: row.get(3)?,
                    checkpoints: row.get(4)?,
                },
            ))
        },
    )?;
    Ok(MemoryStoreState {
        project_instance,
        sequence: MemoryRevision::try_from(sequence)?,
        shared_revision: MemoryRevision::try_from(shared_revision)?,
        usage,
    })
}

/// Authenticate an already root-bound read or write context without opening another transaction.
fn sign_memory_context(connection: &Connection, bytes: &[u8]) -> DbResult<blake3::Hash> {
    let key = connection.query_row(
        "SELECT cursor_key FROM memory_atlas_state WHERE singleton = 1",
        [],
        |row| row.get::<_, [u8; 32]>(0),
    )?;
    Ok(blake3::keyed_hash(&key, bytes))
}

/// Decode only rows that passed SQLite's filter and hard row bound.
fn load_fact_page(
    connection: &Connection,
    filter: MemoryFactFilter<'_>,
    now: i64,
    offset: u32,
    limit: u32,
) -> DbResult<(Vec<StoredMemoryFact>, bool)> {
    let sql = match filter {
        MemoryFactFilter::Project => PROJECT_FACT_PAGE,
        MemoryFactFilter::Kind(_) => KIND_FACT_PAGE,
        MemoryFactFilter::ProjectKind(_) => PROJECT_KIND_PAGE,
        MemoryFactFilter::Initiative(_) => INITIATIVE_FACT_PAGE,
        MemoryFactFilter::Exact(_) => EXACT_FACT_PAGE,
    };
    let mut statement = connection.prepare_cached(sql)?;
    let lookahead = limit + 1;
    let mut rows = match filter {
        MemoryFactFilter::Project => statement.query(params![now, lookahead, offset])?,
        MemoryFactFilter::Kind(kind) | MemoryFactFilter::ProjectKind(kind) => {
            statement.query(params![now, lookahead, kind.as_str(), offset])?
        }
        MemoryFactFilter::Initiative(scope) => {
            statement.query(params![now, lookahead, initiative_key(scope)?, offset])?
        }
        MemoryFactFilter::Exact(identity) => {
            if offset > 0 {
                return Ok((Vec::new(), false));
            }
            statement.query(params![now, identity.kind.as_str(), identity.key.as_str()])?
        }
    };
    let mut facts = Vec::new();
    while let Some(row) = rows.next()? {
        if facts.len() == limit as usize {
            return Ok((facts, true));
        }
        facts.push(decode_fact(row)?);
    }
    Ok((facts, false))
}

/// Stable encoding for issue and specification task filters.
fn initiative_key(initiative: &MemoryInitiative) -> DbResult<String> {
    serde_json::to_string(initiative).map_err(|_internal_encoding| DbError::MemoryStateInvalid)
}

/// Read and validate one content row without retaining raw decoder diagnostics.
fn decode_fact(row: &rusqlite::Row<'_>) -> DbResult<StoredMemoryFact> {
    let kind = row
        .get_ref(0)?
        .as_str()
        .map_err(|_invalid_column| DbError::MemoryStateInvalid)?;
    let key = row
        .get_ref(1)?
        .as_str()
        .map_err(|_invalid_column| DbError::MemoryStateInvalid)?;
    let payload = row
        .get_ref(4)?
        .as_str()
        .map_err(|_invalid_column| DbError::MemoryStateInvalid)?;
    let maximum = MemoryBudgetLimits::MAXIMUM.record_bytes as usize;
    if payload.len() > maximum {
        return Err(DbError::MemoryStateInvalid);
    }
    let payload: FactPayload = serde_json::from_str(payload)
        .map_err(|_private_storage_error| DbError::MemoryStateInvalid)?;
    if payload.fact.body.kind().as_str() != kind || payload.fact.key.as_str() != key {
        return Err(DbError::MemoryStateInvalid);
    }
    Ok(StoredMemoryFact {
        revision: MemoryRevision::try_from(row.get::<_, i64>(2)?)?,
        updated_at: u64::try_from(row.get::<_, i64>(3)?)
            .map_err(|_range| DbError::MemoryStateInvalid)?,
        attribution: payload.attribution,
        fact: payload.fact,
    })
}
