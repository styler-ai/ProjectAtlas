//! Exact agent recovery and explicitly shareable worktree projections.

use super::maintenance::TERMINAL_RETENTION;
use super::write::lane::{
    AssignmentPrivate, AssignmentShareable, CheckpointPayload, HandoffPayload, assignment_status,
    decode_stored,
};
use super::{MemoryStoreState, load_state};
use crate::{AtlasStore, DbError, DbResult};
use projectatlas_core::graph::ProjectInstanceId;
use projectatlas_core::memory::{
    MemoryAssignment, MemoryAssignmentProjection, MemoryAssignmentSelector,
    MemoryAssignmentSnapshot, MemoryAssignmentStatus, MemoryBudgetLimits, MemoryCheckpointSnapshot,
    MemoryContractError, MemoryHandoffProjection, MemoryKey, MemoryRevision,
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::num::NonZeroU32;

impl AssignmentShareable {
    /// Build the same shareable projection for exact lookups and workspace pages.
    fn project(
        self,
        target: MemoryAssignmentSelector,
        revision: MemoryRevision,
        status: MemoryAssignmentStatus,
    ) -> MemoryAssignmentProjection {
        MemoryAssignmentProjection {
            target,
            revision,
            status,
            parent: self.parent,
            attribution: self.attribution,
            initiative: self.initiative,
            scope: self.scope,
        }
    }
}

/// Private progress for an admitted agent, with independent scope stamps and project sequence.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MemoryAgentStoreSnapshot {
    /// Exact database identity and authored sequence.
    pub state: MemoryStoreState,
    /// Exact assignment and private terms. Absence indicates an unknown lane.
    pub assignment: Option<MemoryAssignmentSnapshot>,
    /// Revision required for a conditional checkpoint write to this lane.
    pub checkpoint_revision: MemoryRevision,
    /// Last current checkpoint under the current active assignment revision.
    pub checkpoint: Option<MemoryCheckpointSnapshot>,
}

/// Direct primary-key lookup for private terms in the explicitly selected lane.
const AGENT_ASSIGNMENT: &str = "
    SELECT status, assignment_revision, checkpoint_revision, updated_at, shareable, private_terms
    FROM memory_atlas_assignments WHERE agent_instance = ?1 AND assignment_key = ?2
      AND (status = 'active' OR updated_at > ?3)";
/// Select only the current private checkpoint while the governing assignment remains active.
const AGENT_CHECKPOINT: &str = "
    SELECT c.revision, c.assignment_revision, c.updated_at, c.payload
    FROM memory_atlas_assignments AS a JOIN memory_atlas_checkpoints AS c
      ON a.agent_instance = c.agent_instance AND a.assignment_key = c.assignment_key
    WHERE a.agent_instance = ?1 AND a.assignment_key = ?2 AND a.status = 'active'
      AND c.slot = 'current' AND c.assignment_revision = a.assignment_revision";
/// Serve only the visible assignment columns along the partial active index.
const ACTIVE_ASSIGNMENTS: &str = "
    SELECT agent_instance, assignment_key, status, assignment_revision, shareable
    FROM memory_atlas_assignments INDEXED BY idx_memory_assignments_active
    WHERE status = 'active' ORDER BY agent_instance, assignment_key LIMIT ?1 OFFSET ?2";
/// A live publication must match the current exact assignment revision.
const LIVE_HANDOFF: &str = "
    SELECT h.revision, h.assignment_revision, h.published_at, h.payload
    FROM memory_atlas_assignments AS a JOIN memory_atlas_handoffs AS h
      ON a.agent_instance = h.agent_instance AND a.assignment_key = h.assignment_key
    WHERE a.agent_instance = ?1 AND a.assignment_key = ?2 AND a.status = 'active'
      AND h.assignment_revision = a.assignment_revision";

impl AtlasStore {
    /// Hold writer exclusion across one short, session-local delivery decision.
    ///
    /// The caller must acquire the control registration first when applicable.
    /// No message, credential, checkpoint or assignment text is read or written.
    ///
    /// # Errors
    ///
    /// Refuses a replaced project, inactive or revised assignment, or a busy store.
    pub fn with_active_assignment<T>(
        &self,
        target: &MemoryAssignmentSelector,
        revision: MemoryRevision,
        action: impl FnOnce() -> T,
    ) -> DbResult<T> {
        self.require_mutation_scope()?;
        self.connection.busy_timeout(std::time::Duration::ZERO)?;
        let result = self.with_validated_write(|_| {
            self.require_active_assignment(target, revision)?;
            Ok(action())
        });
        self.connection.busy_timeout(crate::SQLITE_BUSY_TIMEOUT)?;
        result
    }

    /// Validate one assignment by exact key in the caller's snapshot or write transaction.
    ///
    /// # Errors
    /// Refuses a foreign, inactive or revised assignment and storage failures.
    pub fn require_active_assignment(
        &self,
        target: &MemoryAssignmentSelector,
        revision: MemoryRevision,
    ) -> DbResult<()> {
        self.active_assignment(target, revision, |_| Ok(()))
    }

    /// Get just the published work boundary of a current assignment.
    ///
    /// # Errors
    /// Rejects a stale lifecycle or malformed shareable references.
    pub fn active_assignment_projection(
        &self,
        target: &MemoryAssignmentSelector,
        revision: MemoryRevision,
    ) -> DbResult<MemoryAssignmentProjection> {
        self.active_assignment(target, revision, |row| {
            let terms: AssignmentShareable = decode_stored(column_text(row, 0)?)?;
            Ok(terms.project(target.clone(), revision, MemoryAssignmentStatus::Active))
        })
    }

    /// Reuse one keyed authorization predicate without reading private terms or checkpoints.
    fn active_assignment<T>(
        &self,
        target: &MemoryAssignmentSelector,
        revision: MemoryRevision,
        read: impl FnOnce(&Row<'_>) -> DbResult<T>,
    ) -> DbResult<T> {
        require_exact_target(
            self.validated_project_instance_id
                .ok_or(DbError::ProjectInstanceIdentityMissing)?,
            target,
        )?;
        let mut statement = self.connection.prepare_cached(
            "SELECT shareable FROM memory_atlas_assignments
             WHERE agent_instance=?1 AND assignment_key=?2 AND assignment_revision=?3 AND status='active'",
        )?;
        let mut rows = statement.query(params![
            target.agent_instance.as_str(),
            target.assignment.as_str(),
            revision.as_i64()
        ])?;
        read(rows.next()?.ok_or(MemoryContractError::ScopeNotAdmitted)?)
    }

    /// Read private terms and progress for one already authorized lifecycle.
    ///
    /// # Errors
    ///
    /// Returns an error when the target is outside the verified store, or
    /// when SQLite or typed record admission fails.
    pub fn memory_agent_snapshot(
        &self,
        target: &MemoryAssignmentSelector,
        evaluated_at: u64,
    ) -> DbResult<MemoryAgentStoreSnapshot> {
        let terminal_cutoff = i64::try_from(evaluated_at)
            .map_err(|_range| MemoryContractError::InvalidLifecycle)?
            .saturating_sub(TERMINAL_RETENTION);
        self.with_memory_snapshot(|connection, project_instance| {
            require_exact_target(project_instance, target)?;
            let state = load_state(connection, project_instance)?;
            let (assignment, checkpoint_revision) =
                agent_terms(connection, target, terminal_cutoff)?;
            let checkpoint = agent_checkpoint(connection, target)?;
            Ok(MemoryAgentStoreSnapshot {
                state,
                assignment,
                checkpoint_revision,
                checkpoint,
            })
        })
    }

    /// Read a bounded set of active assignments with the shareable columns only.
    ///
    /// # Errors
    ///
    /// Returns an error when the database binding or any selected record is invalid.
    pub fn memory_assignment_projections(
        &self,
        offset: u32,
        limit: NonZeroU32,
    ) -> DbResult<(Vec<MemoryAssignmentProjection>, bool)> {
        let limit = limit.get().min(MemoryBudgetLimits::MAXIMUM.recovery_rows);
        self.with_memory_snapshot(|connection, project_instance| {
            let mut statement = connection.prepare_cached(ACTIVE_ASSIGNMENTS)?;
            let mut rows = statement.query(params![
                limit + 1,
                offset.min(MemoryBudgetLimits::MAXIMUM.rows)
            ])?;
            let mut assignments = Vec::new();
            while let Some(row) = rows.next()? {
                if assignments.len() == limit as usize {
                    return Ok((assignments, true));
                }
                let shareable: AssignmentShareable = decode_stored(column_text(row, 4)?)?;
                assignments.push(shareable.project(
                    MemoryAssignmentSelector {
                        project_instance,
                        agent_instance: MemoryKey::try_from(column_text(row, 0)?.to_owned())?,
                        assignment: MemoryKey::try_from(column_text(row, 1)?.to_owned())?,
                    },
                    MemoryRevision::try_from(row.get::<_, i64>(3)?)?,
                    assignment_status(column_text(row, 2)?)?,
                ));
            }
            Ok((assignments, false))
        })
    }

    /// Confirm only the public revision for one exact, active assignment.
    ///
    /// An admitted lane without a publication returns `None`. This intentionally
    /// reads neither private checkpoint progress nor the handoff payload.
    ///
    /// # Errors
    ///
    /// Rejects a missing, inactive, revised or incorrectly bound assignment.
    pub fn memory_handoff_revision(
        &self,
        target: &MemoryAssignmentSelector,
        assignment_revision: MemoryRevision,
    ) -> DbResult<Option<MemoryRevision>> {
        self.with_memory_snapshot(|connection, project_instance| {
            require_exact_target(project_instance, target)?;
            let revision = connection
                .prepare_cached(
                    "SELECT h.revision FROM memory_atlas_assignments AS a
                 LEFT JOIN memory_atlas_handoffs AS h
                   ON h.agent_instance = a.agent_instance AND h.assignment_key = a.assignment_key
                   AND h.assignment_revision = a.assignment_revision
                 WHERE a.agent_instance = ?1 AND a.assignment_key = ?2
                   AND a.assignment_revision = ?3 AND a.status = 'active'",
                )?
                .query_row(
                    params![
                        target.agent_instance.as_str(),
                        target.assignment.as_str(),
                        assignment_revision.as_i64()
                    ],
                    |row| row.get::<_, Option<i64>>(0),
                )
                .optional()?
                .ok_or(MemoryContractError::ScopeNotAdmitted)?;
            Ok(revision.map(MemoryRevision::try_from).transpose()?)
        })
    }

    /// Read a current explicit publication for an already authorized exact lane.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid target binding or storage state.
    pub fn memory_handoff_projection(
        &self,
        target: &MemoryAssignmentSelector,
    ) -> DbResult<Option<MemoryHandoffProjection>> {
        self.with_memory_snapshot(|connection, project_instance| {
            require_exact_target(project_instance, target)?;
            let mut statement = connection.prepare_cached(LIVE_HANDOFF)?;
            let mut rows = statement.query(params![
                target.agent_instance.as_str(),
                target.assignment.as_str()
            ])?;
            rows.next()?
                .map(|row| {
                    let value: HandoffPayload = decode_stored(column_text(row, 3)?)?;
                    Ok(MemoryHandoffProjection {
                        target: target.clone(),
                        revision: MemoryRevision::try_from(row.get::<_, i64>(0)?)?,
                        assignment_revision: MemoryRevision::try_from(row.get::<_, i64>(1)?)?,
                        published_at: epoch(row, 2)?,
                        attribution: value.attribution,
                        handoff: value.handoff,
                    })
                })
                .transpose()
        })
    }
}

/// Load private terms and the checkpoint stamp after exact actor and root admission by the caller.
fn agent_terms(
    connection: &Connection,
    target: &MemoryAssignmentSelector,
    terminal_cutoff: i64,
) -> DbResult<(Option<MemoryAssignmentSnapshot>, MemoryRevision)> {
    let mut statement = connection.prepare_cached(AGENT_ASSIGNMENT)?;
    let mut rows = statement.query(params![
        target.agent_instance.as_str(),
        target.assignment.as_str(),
        terminal_cutoff
    ])?;
    let Some(row) = rows.next()? else {
        return Ok((None, MemoryRevision::INITIAL));
    };
    let shareable: AssignmentShareable = decode_stored(column_text(row, 4)?)?;
    let private: AssignmentPrivate = decode_stored(column_text(row, 5)?)?;
    let assignment = MemoryAssignmentSnapshot {
        revision: MemoryRevision::try_from(row.get::<_, i64>(1)?)?,
        status: assignment_status(column_text(row, 0)?)?,
        attribution: shareable.attribution,
        updated_at: epoch(row, 3)?,
        terms: MemoryAssignment {
            parent: shareable.parent,
            outcome: private.outcome,
            initiative: shareable.initiative,
            scope: shareable.scope,
            constraints: private.constraints,
            completion: private.completion,
        },
    };
    Ok((
        Some(assignment),
        MemoryRevision::try_from(row.get::<_, i64>(2)?)?,
    ))
}

/// Return current progress only, excluding archived or revoked content.
fn agent_checkpoint(
    connection: &Connection,
    target: &MemoryAssignmentSelector,
) -> DbResult<Option<MemoryCheckpointSnapshot>> {
    let mut statement = connection.prepare_cached(AGENT_CHECKPOINT)?;
    let mut rows = statement.query(params![
        target.agent_instance.as_str(),
        target.assignment.as_str()
    ])?;
    rows.next()?
        .map(|row| {
            let value: CheckpointPayload = decode_stored(column_text(row, 3)?)?;
            Ok(MemoryCheckpointSnapshot {
                revision: MemoryRevision::try_from(row.get::<_, i64>(0)?)?,
                assignment_revision: MemoryRevision::try_from(row.get::<_, i64>(1)?)?,
                updated_at: epoch(row, 2)?,
                attribution: value.attribution,
                checkpoint: value.checkpoint,
            })
        })
        .transpose()
}

/// Reject the same lifecycle keys selecting a different worktree database.
fn require_exact_target(
    project: ProjectInstanceId,
    target: &MemoryAssignmentSelector,
) -> DbResult<()> {
    if project != target.project_instance {
        return Err(MemoryContractError::ScopeNotAdmitted.into());
    }
    Ok(())
}

/// Borrow an expected text column without dumping raw database content in a failure.
fn column_text<'row>(row: &'row Row<'_>, index: usize) -> DbResult<&'row str> {
    row.get_ref(index)?
        .as_str()
        .map_err(|_column| DbError::MemoryStateInvalid)
}

/// Convert stored signed SQLite time into the validated public epoch representation.
fn epoch(row: &Row<'_>, index: usize) -> DbResult<u64> {
    u64::try_from(row.get::<_, i64>(index)?).map_err(|_range| DbError::MemoryStateInvalid)
}
