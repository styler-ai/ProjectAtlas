//! Exact logical cleanup preview, apply, and authored usage verification.

use super::{MemoryStoreState, load_state, sign_memory_context};
use crate::{AtlasStore, DbError, DbResult};
use projectatlas_core::graph::ProjectInstanceId;
use projectatlas_core::memory::{
    MemoryBudgetLimits, MemoryContractError, MemoryPressure, MemoryRevision, MemoryUsage,
};
use rusqlite::{Connection, params};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Maximum age of terminal assignment packets before automatic reclamation.
pub(super) const TERMINAL_RETENTION: i64 = 7 * 24 * 60 * 60;
/// Maximum elapsed time between a cleanup preview and its application.
const CLEANUP_PREVIEW_TTL: u64 = 5 * 60;

/// Content-free logical cleanup result with the exact selected authored sequence.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct MemoryCleanupReport {
    /// Root-bound project instance.
    pub project_instance: ProjectInstanceId,
    /// Authored sequence before the preview or actual cleanup.
    pub observed_sequence: MemoryRevision,
    /// Authored sequence after the operation, if it committed a change.
    pub sequence: MemoryRevision,
    /// Captured evaluation time as Unix seconds.
    pub evaluated_at: u64,
    /// Whether this invocation applied a changed cleanup plan.
    pub applied: bool,
    /// Opaque apply token bound to the preview's root, snapshot, time, and limits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_token: Option<String>,
    /// Observed pre-cleanup counts.
    pub before: MemoryUsage,
    /// Predicted or committed post-cleanup counts.
    pub after: MemoryUsage,
    /// Pressure remaining after eligible cleanup.
    pub pressure: MemoryPressure,
}

/// Content-free comparison of stored and reconstructed accounting.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct MemoryValidationReport {
    /// Root-bound project instance.
    pub project_instance: ProjectInstanceId,
    /// Sequence of the validated snapshot.
    pub sequence: MemoryRevision,
    /// Recomputed logical usage and selected budgets.
    pub pressure: MemoryPressure,
}

/// Exact pair of validated opaque identifiers used to address one agent lane.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
struct LaneKey(String, String);

/// One eligible terminal packet or archived checkpoint read without its content.
#[derive(Debug)]
struct LaneCandidate {
    /// Exact stable lane scope.
    key: LaneKey,
    /// Expiry or last accepted update time, according to the particular candidate query.
    age: i64,
    /// Current accounted payload bytes.
    bytes: u32,
}

/// Ordered eligible removals chosen under one SQLite snapshot.
pub(super) struct CleanupPlan {
    /// Expired shared initiative checkpoints, keyed by their stable identity.
    shared: Vec<String>,
    /// Archived private checkpoints, keyed by agent and assignment.
    history: BTreeSet<LaneKey>,
    /// Archived terminal assignment packets with cascading deletions.
    terminal: BTreeSet<LaneKey>,
    /// Accounted post-cleanup usage for the same selected snapshot.
    usage: MemoryUsage,
}

impl CleanupPlan {
    /// Return post-cleanup policy counts.
    pub(super) const fn after(&self) -> MemoryUsage {
        self.usage
    }

    /// Indicate whether the shared context revision must advance.
    pub(super) fn changed_shared(&self) -> bool {
        !self.shared.is_empty()
    }

    /// Return whether the eligible cleanup contains a durable state change.
    fn changed(&self) -> bool {
        self.changed_shared() || !self.history.is_empty() || !self.terminal.is_empty()
    }

    /// Apply only the exact metadata-selected removals in the writer transaction.
    pub(super) fn apply(&self, connection: &Connection) -> DbResult<()> {
        if !self.shared.is_empty() {
            let keys = encode_keys(&self.shared)?;
            let changed = connection
                .prepare_cached(
                    "DELETE FROM memory_atlas_facts WHERE kind = 'checkpoint'
                 AND stable_key IN (SELECT value FROM json_each(?1))",
                )?
                .execute([keys])?;
            if changed != self.shared.len() {
                return Err(DbError::MemoryStateInvalid);
            }
        }
        if !self.history.is_empty() {
            let keys = encode_keys(&self.history)?;
            let changed = connection
                .prepare_cached(
                    "DELETE FROM memory_atlas_checkpoints WHERE slot = 'prior'
                 AND (agent_instance, assignment_key) IN (
                    SELECT value ->> 0, value ->> 1 FROM json_each(?1)
                 )",
                )?
                .execute([keys])?;
            if changed != self.history.len() {
                return Err(DbError::MemoryStateInvalid);
            }
        }
        if !self.terminal.is_empty() {
            let keys = encode_keys(&self.terminal)?;
            let changed = connection.prepare_cached(
                "DELETE FROM memory_atlas_assignments WHERE status IN ('completed', 'cancelled')
                 AND (agent_instance, assignment_key) IN (
                    SELECT value ->> 0, value ->> 1 FROM json_each(?1)
                 )",
            )?.execute([keys])?;
            if changed != self.terminal.len() {
                return Err(DbError::MemoryStateInvalid);
            }
        }
        Ok(())
    }
}

impl AtlasStore {
    /// Compare the singleton counters with the bounded authored record inventory.
    ///
    /// # Errors
    ///
    /// Returns an error when the exact binding or stored accounting is invalid.
    pub fn validate_memory_storage(
        &self,
        limits: MemoryBudgetLimits,
    ) -> DbResult<MemoryValidationReport> {
        let limits = limits.validate()?;
        self.with_memory_snapshot(|connection, project_instance| {
            let state = load_state(connection, project_instance)?;
            let usage = connection.query_row(
                "SELECT SUM(retained_bytes), SUM(rows), SUM(checkpoints) FROM (
                   SELECT COALESCE(SUM(retained_bytes), 0) retained_bytes, COUNT(*) rows,
                          COUNT(CASE WHEN kind = 'checkpoint' THEN 1 END) checkpoints FROM memory_atlas_facts
                   UNION ALL SELECT COALESCE(SUM(retained_bytes), 0), COUNT(*), 0 FROM memory_atlas_assignments
                   UNION ALL SELECT COALESCE(SUM(retained_bytes), 0), COUNT(*), COUNT(*) FROM memory_atlas_checkpoints
                   UNION ALL SELECT COALESCE(SUM(retained_bytes), 0), COUNT(*), 0 FROM memory_atlas_handoffs
                 )", [], |row| Ok(MemoryUsage { retained_bytes: row.get(0)?, rows: row.get(1)?, checkpoints: row.get(2)? }),
            )?;
            if usage != state.usage { return Err(DbError::MemoryStateInvalid); }
            Ok(MemoryValidationReport { project_instance, sequence: state.sequence, pressure: limits.pressure(usage) })
        })
    }

    /// Preview logical eligible cleanup through the same planner as accepted writes.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid root binding, runtime budget, or stored state.
    pub fn preview_memory_cleanup(
        &self,
        limits: MemoryBudgetLimits,
        now: u64,
    ) -> DbResult<MemoryCleanupReport> {
        let limits = limits.validate()?;
        let database_time = database_time(now)?;
        self.with_memory_snapshot(|connection, project_instance| {
            let state = load_state(connection, project_instance)?;
            let cleanup = plan(connection, state.usage, limits, database_time)?;
            let mut result = report(state, limits, cleanup.usage, now, None);
            let tag = cleanup_tag(connection, state.sequence, now, limits)?;
            result.preview_token = Some(format!("{now}.{}", tag.to_hex()));
            Ok(result)
        })
    }

    /// Apply the authenticated cleanup under the exact preview's evaluation instant.
    ///
    /// # Errors
    ///
    /// Returns an error when the preview is stale, root binding is unavailable,
    /// sequence advancement fails, or the database refuses the transaction.
    pub fn apply_memory_cleanup(
        &self,
        limits: MemoryBudgetLimits,
        now: u64,
        preview_token: &str,
    ) -> DbResult<MemoryCleanupReport> {
        let limits = limits.validate()?;
        let project_instance = self
            .validated_project_instance_id
            .ok_or(DbError::ProjectInstanceIdentityMissing)?;
        if self.validated_project_root_identity.is_none() {
            return Err(DbError::ProjectRootMissing);
        }
        self.with_validated_write(|connection| {
            let state = load_state(connection, project_instance)?;
            let evaluated_at =
                verify_cleanup_token(connection, state.sequence, limits, now, preview_token)?;
            let cleanup = plan(
                connection,
                state.usage,
                limits,
                database_time(evaluated_at)?,
            )?;
            if !cleanup.changed() {
                return Ok(report(state, limits, cleanup.usage, evaluated_at, None));
            }
            if !fits(limits, cleanup.usage) {
                return Err(DbError::MemoryCleanupPressure);
            }
            let revised = state.sequence.next()?;
            cleanup.apply(connection)?;
            connection.execute(
                "UPDATE memory_atlas_state SET sequence = ?1,
                 shared_revision = CASE WHEN ?2 THEN ?1 ELSE shared_revision END,
                 retained_bytes = ?3, retained_rows = ?4, checkpoint_rows = ?5 WHERE singleton = 1",
                params![
                    revised.as_i64(),
                    cleanup.changed_shared(),
                    cleanup.usage.retained_bytes,
                    cleanup.usage.rows,
                    cleanup.usage.checkpoints
                ],
            )?;
            Ok(report(
                state,
                limits,
                cleanup.usage,
                evaluated_at,
                Some(revised),
            ))
        })
    }
}

/// Verify that the current root, sequence, and limits can apply the preview unchanged.
fn verify_cleanup_token(
    connection: &Connection,
    sequence: MemoryRevision,
    limits: MemoryBudgetLimits,
    now: u64,
    token: &str,
) -> DbResult<u64> {
    let stale = || DbError::MemoryCleanupStale { current: sequence };
    if token.len() > 85 {
        return Err(stale());
    }
    let (time, tag) = token.split_once('.').ok_or_else(stale)?;
    let time = time.parse::<u64>().map_err(|_encoding| stale())?;
    let elapsed = now.checked_sub(time).ok_or_else(stale)?;
    let tag = blake3::Hash::from_hex(tag).map_err(|_encoding| stale())?;
    if elapsed >= CLEANUP_PREVIEW_TTL || cleanup_tag(connection, sequence, time, limits)? != tag {
        return Err(stale());
    }
    Ok(time)
}

/// Authenticate the preview policy inputs without serializing any stored content.
fn cleanup_tag(
    connection: &Connection,
    sequence: MemoryRevision,
    time: u64,
    limits: MemoryBudgetLimits,
) -> DbResult<blake3::Hash> {
    let context = serde_json::to_vec(&("memory-cleanup-v1", sequence, time, limits))
        .map_err(|_encoding| DbError::MemoryStateInvalid)?;
    sign_memory_context(connection, &context)
}

/// Convert a captured operation instant to its constrained storage representation.
fn database_time(now: u64) -> DbResult<i64> {
    i64::try_from(now).map_err(|_range| MemoryContractError::InvalidLifecycle.into())
}

/// Report only the usage and revision of the same captured preview or commit.
fn report(
    state: MemoryStoreState,
    limits: MemoryBudgetLimits,
    after: MemoryUsage,
    now: u64,
    revised: Option<MemoryRevision>,
) -> MemoryCleanupReport {
    MemoryCleanupReport {
        project_instance: state.project_instance,
        observed_sequence: state.sequence,
        sequence: revised.unwrap_or(state.sequence),
        evaluated_at: now,
        applied: revised.is_some(),
        preview_token: None,
        before: state.usage,
        after,
        pressure: limits.pressure(after),
    }
}

/// Plan eligible removals in stable order without decoding any private record content.
pub(super) fn plan(
    connection: &Connection,
    usage: MemoryUsage,
    limits: MemoryBudgetLimits,
    now: i64,
) -> DbResult<CleanupPlan> {
    let mut cleanup = CleanupPlan {
        shared: Vec::new(),
        history: BTreeSet::new(),
        terminal: BTreeSet::new(),
        usage,
    };
    let mut statement = connection.prepare_cached(
        "SELECT stable_key, retained_bytes FROM memory_atlas_facts INDEXED BY idx_memory_facts_expiry
         WHERE expires_at IS NOT NULL AND expires_at <= ?1
         ORDER BY expires_at, kind, stable_key LIMIT ?2",
    )?;
    let mut expired = statement.query(params![now, MemoryBudgetLimits::MAXIMUM.rows])?;
    while let Some(row) = expired.next()? {
        let key = row.get(0)?;
        subtract(&mut cleanup.usage, row.get(1)?, true)?;
        cleanup.shared.push(key);
    }
    let prior = candidates(
        connection,
        "SELECT agent_instance, assignment_key, expires_at, retained_bytes
         FROM memory_atlas_checkpoints INDEXED BY idx_memory_checkpoints_expiry WHERE slot = 'prior'
         ORDER BY expires_at, agent_instance, assignment_key LIMIT ?1",
        MemoryBudgetLimits::MAXIMUM.checkpoints,
    )?;
    let terminal = candidates(
        connection,
        "SELECT agent_instance, assignment_key, updated_at, retained_bytes
         FROM memory_atlas_assignments INDEXED BY idx_memory_assignments_terminal_age
         WHERE status IN ('completed', 'cancelled')
         ORDER BY updated_at, agent_instance, assignment_key LIMIT ?1",
        MemoryBudgetLimits::MAXIMUM.rows,
    )?;
    let prior_size: BTreeMap<_, _> = prior.iter().map(|row| (&row.key, row.bytes)).collect();
    for row in prior.iter().take_while(|row| row.age <= now) {
        forget_prior(&mut cleanup, row)?;
    }
    if let Some(cutoff) = now
        .checked_sub(TERMINAL_RETENTION)
        .filter(|time| *time >= 0)
    {
        for row in terminal.iter().take_while(|row| row.age <= cutoff) {
            forget_terminal(&mut cleanup, row, &prior_size)?;
        }
    }
    for row in &prior {
        if fits(limits, cleanup.usage) {
            break;
        }
        if !cleanup.terminal.contains(&row.key) {
            forget_prior(&mut cleanup, row)?;
        }
    }
    for row in &terminal {
        if fits(limits, cleanup.usage) {
            break;
        }
        forget_terminal(&mut cleanup, row, &prior_size)?;
    }
    Ok(cleanup)
}

/// Select a bounded index-ordered list of only eligible archived metadata.
fn candidates(connection: &Connection, sql: &str, limit: u32) -> DbResult<Vec<LaneCandidate>> {
    let mut statement = connection.prepare_cached(sql)?;
    let entries = statement
        .query_map([limit], |row| {
            Ok(LaneCandidate {
                key: LaneKey(row.get(0)?, row.get(1)?),
                age: row.get(2)?,
                bytes: row.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(entries)
}

/// Deduplicate an archived checkpoint selected by expiry and by pressure.
fn forget_prior(cleanup: &mut CleanupPlan, row: &LaneCandidate) -> DbResult<()> {
    if cleanup.history.insert(row.key.clone()) {
        subtract(&mut cleanup.usage, row.bytes, true)?;
    }
    Ok(())
}

/// Account for cascaded history exactly once when its terminal assignment is selected.
fn forget_terminal(
    cleanup: &mut CleanupPlan,
    row: &LaneCandidate,
    prior: &BTreeMap<&LaneKey, u32>,
) -> DbResult<()> {
    if cleanup.terminal.insert(row.key.clone()) {
        subtract(&mut cleanup.usage, row.bytes, false)?;
        if !cleanup.history.contains(&row.key)
            && let Some(bytes) = prior.get(&row.key)
        {
            subtract(&mut cleanup.usage, *bytes, true)?;
        }
    }
    Ok(())
}

/// Validate retained counters as one planned content row is removed.
fn subtract(usage: &mut MemoryUsage, bytes: u32, checkpoint: bool) -> DbResult<()> {
    usage.rows = usage
        .rows
        .checked_sub(1)
        .ok_or(DbError::MemoryStateInvalid)?;
    usage.retained_bytes = usage
        .retained_bytes
        .checked_sub(bytes)
        .ok_or(DbError::MemoryStateInvalid)?;
    usage.checkpoints = usage
        .checkpoints
        .checked_sub(u32::from(checkpoint))
        .ok_or(DbError::MemoryStateInvalid)?;
    Ok(())
}

/// Check retained budgets after each candidate category.
fn fits(limits: MemoryBudgetLimits, usage: MemoryUsage) -> bool {
    usage.retained_bytes <= limits.retained_bytes
        && usage.rows <= limits.rows
        && usage.checkpoints <= limits.checkpoints
}

/// Encode only identities selected by the planner into a prepared statement argument.
fn encode_keys<T: Serialize>(keys: &T) -> DbResult<String> {
    serde_json::to_string(keys).map_err(|_private_encoding| DbError::MemoryStateInvalid)
}
