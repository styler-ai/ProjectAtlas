//! Conditional assignment, checkpoint, and shared handoff mutations.

use super::{MemoryStoreState, add_checkpoint, fits, forget_checkpoint, forget_row, retain_row};
use crate::{DbError, DbResult};
use projectatlas_core::memory::{
    MemoryAgentInstance, MemoryAssignment, MemoryAssignmentChange, MemoryAssignmentSelector,
    MemoryAssignmentStatus, MemoryAttribution, MemoryBudgetLimits, MemoryCheckpoint,
    MemoryCheckpointChange, MemoryContractError, MemoryHandoff, MemoryInitiative, MemoryPressure,
    MemoryPressureBand, MemoryReference, MemoryRevision, MemoryText, MemoryUpdate,
    MemoryUpdateOutcome, MemoryUsage, MemoryWriteScope,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// Previous private checkpoints are eligible for expiry or pressure cleanup after a lane changes.
const PRIOR_CHECKPOINT_SECONDS: i64 = 7 * 24 * 60 * 60;
/// Bound exact lane metadata and its two author-controlled projections to one read.
const READ_ASSIGNMENT: &str = "
    SELECT status, assignment_revision, checkpoint_revision, retained_bytes, shareable, private_terms
    FROM memory_atlas_assignments WHERE agent_instance = ?1 AND assignment_key = ?2";
/// Current private checkpoint content used to identify an exact no-op.
const READ_CHECKPOINT: &str = "
    SELECT assignment_revision, retained_bytes, payload FROM memory_atlas_checkpoints
    WHERE agent_instance = ?1 AND assignment_key = ?2 AND slot = 'current'";
/// Current handoff content used to identify an exact no-op.
const READ_HANDOFF: &str = "
    SELECT assignment_revision, retained_bytes, payload FROM memory_atlas_handoffs
    WHERE agent_instance = ?1 AND assignment_key = ?2";
/// Normalized shareable assignment fields. Private instructions never enter this column.
#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::memory) struct AssignmentShareable {
    /// Explicit parent actor if the admitted route established one.
    pub parent: Option<MemoryAgentInstance>,
    /// Permitted issue or specification task.
    pub initiative: Option<MemoryInitiative>,
    /// Portable boundaries allowed in an assignment projection.
    pub scope: Vec<MemoryReference>,
    /// Origin reported by the writer, independently of submitted fields.
    pub attribution: MemoryAttribution,
}

/// Assignment content reserved for its admitted recovery view.
#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::memory) struct AssignmentPrivate {
    /// Parent's intended task outcome.
    pub outcome: MemoryText,
    /// Constraints intended only for the assigned agent.
    pub constraints: Option<MemoryText>,
    /// Parent's completion criteria.
    pub completion: MemoryText,
}

/// Store-bound encoding of agent-authored progress.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::memory) struct CheckpointPayload {
    /// Authorship derived from the admitted route.
    pub attribution: MemoryAttribution,
    /// Private current progress and evidence.
    pub checkpoint: MemoryCheckpoint,
}

/// Store-bound encoding of explicitly shared progress.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::memory) struct HandoffPayload {
    /// Authorship derived from the admitted route.
    pub attribution: MemoryAttribution,
    /// Only material the agent chose to publish.
    pub handoff: MemoryHandoff,
}

/// Active assignment metadata and previous normalized values from the writer snapshot.
struct AssignmentRow {
    /// Assignment lifecycle state.
    status: MemoryAssignmentStatus,
    /// Assignment terms revision.
    revision: MemoryRevision,
    /// Checkpoint and handoff scope revision.
    checkpoint_revision: MemoryRevision,
    /// Retained UTF-8 bytes for both JSON columns.
    bytes: u32,
    /// Shareable metadata used to check the parent binding.
    shareable: AssignmentShareable,
    /// Exact bound private terms used for change detection.
    private: AssignmentPrivate,
}

/// Lane-specific persisted value for exact content and assignment comparisons.
struct RevisionedPayload {
    /// Assignment revision from the authorized write.
    assignment_revision: MemoryRevision,
    /// Previously retained UTF-8 bytes.
    bytes: u32,
    /// Canonical encoding of the accepted payload.
    payload: String,
}

/// Validate root identity and dispatch a typed lane operation inside the admitted writer.
pub(super) fn update(
    connection: &Connection,
    state: MemoryStoreState,
    operation: MemoryUpdate,
    attribution: &MemoryAttribution,
    limits: MemoryBudgetLimits,
    now: i64,
) -> DbResult<MemoryUpdateOutcome> {
    match operation {
        MemoryUpdate::Assignment {
            target,
            expected_revision,
            change,
        } => {
            assert_target(&state, &target)?;
            change_assignment(
                connection,
                state,
                &target,
                expected_revision,
                change,
                attribution,
                limits,
                now,
            )
        }
        MemoryUpdate::Checkpoint {
            target,
            expected_revision,
            assignment_revision,
            change,
        } => {
            assert_target(&state, &target)?;
            assert_agent_actor(&target, attribution)?;
            change_checkpoint(
                connection,
                state,
                target,
                expected_revision,
                assignment_revision,
                change,
                attribution,
                limits,
                now,
            )
        }
        MemoryUpdate::SharedContext { .. } => Err(MemoryContractError::InvalidRequest.into()),
    }
}

/// Refuse a reused alias or a different checkout even if the scoped keys match.
fn assert_target(state: &MemoryStoreState, target: &MemoryAssignmentSelector) -> DbResult<()> {
    if target.project_instance != state.project_instance {
        return Err(MemoryContractError::ScopeNotAdmitted.into());
    }
    Ok(())
}

/// When the host promises actor enforcement, honor the independently bound agent.
fn assert_agent_actor(
    target: &MemoryAssignmentSelector,
    attribution: &MemoryAttribution,
) -> DbResult<()> {
    if let MemoryAttribution::VerifiedAgent { actor } = attribution
        && (actor.project_instance != target.project_instance
            || actor.agent_instance != target.agent_instance)
    {
        return Err(MemoryContractError::ScopeNotAdmitted.into());
    }
    Ok(())
}

/// A verified actor may administer a lane only as its recorded parent.
fn assert_parent_actor(
    parent: Option<&MemoryAgentInstance>,
    target: &MemoryAssignmentSelector,
    attribution: &MemoryAttribution,
) -> DbResult<()> {
    if let MemoryAttribution::VerifiedAgent { actor } = attribution
        && (parent != Some(actor)
            || (actor.project_instance == target.project_instance
                && actor.agent_instance == target.agent_instance))
    {
        return Err(MemoryContractError::ScopeNotAdmitted.into());
    }
    Ok(())
}

/// Parse a constrained database status without retaining unexpected content.
pub(in crate::memory) fn assignment_status(status: &str) -> DbResult<MemoryAssignmentStatus> {
    match status {
        "active" => Ok(MemoryAssignmentStatus::Active),
        "completed" => Ok(MemoryAssignmentStatus::Completed),
        "cancelled" => Ok(MemoryAssignmentStatus::Cancelled),
        _ => Err(DbError::MemoryStateInvalid),
    }
}

/// Decode canonical persisted data without echoing private text on corrupted storage.
pub(in crate::memory) fn decode_stored<T: DeserializeOwned>(value: &str) -> DbResult<T> {
    if value.len() > MemoryBudgetLimits::MAXIMUM.record_bytes as usize {
        return Err(DbError::MemoryStateInvalid);
    }
    serde_json::from_str(value).map_err(|_private_storage| DbError::MemoryStateInvalid)
}

/// Encode one content record and measure the actual UTF-8 bytes.
fn encode<T: Serialize>(content: &T) -> DbResult<(String, u32)> {
    let value =
        serde_json::to_string(content).map_err(|_private_encoding| DbError::MemoryStateInvalid)?;
    let bytes = u32::try_from(value.len()).map_err(|_range| MemoryContractError::InvalidRequest)?;
    if bytes > MemoryBudgetLimits::MAXIMUM.record_bytes {
        return Err(MemoryContractError::InvalidRequest.into());
    }
    Ok((value, bytes))
}

/// Read an assignment by its exact scoped primary key inside the writer transaction.
fn read_assignment(
    connection: &Connection,
    target: &MemoryAssignmentSelector,
) -> DbResult<Option<AssignmentRow>> {
    let mut statement = connection.prepare_cached(READ_ASSIGNMENT)?;
    let mut rows = statement.query(params![
        target.agent_instance.as_str(),
        target.assignment.as_str()
    ])?;
    rows.next()?
        .map(|row| {
            let fields = |index| {
                row.get_ref(index)?
                    .as_str()
                    .map_err(|_column| DbError::MemoryStateInvalid)
            };
            Ok(AssignmentRow {
                status: assignment_status(fields(0)?)?,
                revision: MemoryRevision::try_from(row.get::<_, i64>(1)?)?,
                checkpoint_revision: MemoryRevision::try_from(row.get::<_, i64>(2)?)?,
                bytes: row.get(3)?,
                shareable: decode_stored(fields(4)?)?,
                private: decode_stored(fields(5)?)?,
            })
        })
        .transpose()
}

/// Read one exact checkpoint or handoff without bringing any sibling lane into memory.
fn read_payload(
    connection: &Connection,
    query: &str,
    target: &MemoryAssignmentSelector,
) -> DbResult<Option<RevisionedPayload>> {
    let mut statement = connection.prepare_cached(query)?;
    let mut rows = statement.query(params![
        target.agent_instance.as_str(),
        target.assignment.as_str()
    ])?;
    rows.next()?
        .map(|row| {
            let raw = row
                .get_ref(2)?
                .as_str()
                .map_err(|_column| DbError::MemoryStateInvalid)?;
            if raw.len() > MemoryBudgetLimits::MAXIMUM.record_bytes as usize {
                return Err(DbError::MemoryStateInvalid);
            }
            Ok(RevisionedPayload {
                assignment_revision: MemoryRevision::try_from(row.get::<_, i64>(0)?)?,
                bytes: row.get(1)?,
                payload: raw.to_owned(),
            })
        })
        .transpose()
}

/// Convert authored assignment terms into distinct visible and private storage projections.
fn split_terms(
    terms: MemoryAssignment,
    attribution: &MemoryAttribution,
) -> (AssignmentShareable, AssignmentPrivate) {
    let MemoryAssignment {
        parent,
        initiative,
        scope,
        outcome,
        constraints,
        completion,
    } = terms;
    (
        AssignmentShareable {
            parent,
            initiative,
            scope,
            attribution: attribution.clone(),
        },
        AssignmentPrivate {
            outcome,
            constraints,
            completion,
        },
    )
}

/// Write an assignment after checking its exact scope revision, actor, and lifecycle.
fn change_assignment(
    connection: &Connection,
    state: MemoryStoreState,
    target: &MemoryAssignmentSelector,
    expected: MemoryRevision,
    change: MemoryAssignmentChange,
    attribution: &MemoryAttribution,
    limits: MemoryBudgetLimits,
    now: i64,
) -> DbResult<MemoryUpdateOutcome> {
    let old = read_assignment(connection, target)?;
    let actual = old
        .as_ref()
        .map_or(MemoryRevision::INITIAL, |current| current.revision);
    let scope = MemoryWriteScope::Assignment {
        target: target.clone(),
    };
    if let Some(old) = &old {
        assert_parent_actor(old.shareable.parent.as_ref(), target, attribution)?;
    }
    if actual != expected {
        return Ok(MemoryUpdateOutcome::Conflict {
            scope,
            revision: actual,
        });
    }
    let mut usage = state.usage;
    let revision;
    match change {
        MemoryAssignmentChange::Admit { terms } => {
            if old.is_some() {
                return Ok(MemoryUpdateOutcome::AssignmentUnavailable);
            }
            assert_parent_actor(terms.parent.as_ref(), target, attribution)?;
            revision = state.sequence.next()?;
            if target
                .assignment
                .as_str()
                .split_once('-')
                .is_none_or(|(birth, label)| birth != revision.to_string() || label.is_empty())
            {
                return Ok(MemoryUpdateOutcome::StaleAdmission {
                    sequence: state.sequence,
                });
            }
            let (shareable, private) = split_terms(terms, attribution);
            let Some((shareable, private, bytes)) = prepare_terms(&shareable, &private, limits)?
            else {
                return Ok(record_pressure(limits, usage));
            };
            connection.prepare_cached(
                "INSERT INTO memory_atlas_assignments
                 (agent_instance, assignment_key, status, assignment_revision, checkpoint_revision, updated_at, shareable, private_terms, retained_bytes)
                 VALUES (?1, ?2, 'active', ?3, 0, ?4, ?5, ?6, ?7)",
            )?.execute(params![target.agent_instance.as_str(), target.assignment.as_str(), revision.as_i64(), now, shareable, private, bytes])?;
            retain_row(&mut usage, bytes)?;
        }
        MemoryAssignmentChange::Revise { terms } => {
            let Some(old) = old.filter(|row| row.status == MemoryAssignmentStatus::Active) else {
                return Ok(MemoryUpdateOutcome::AssignmentUnavailable);
            };
            assert_parent_actor(terms.parent.as_ref(), target, attribution)?;
            let (shareable, private) = split_terms(terms, attribution);
            if old.shareable == shareable && old.private == private {
                return Ok(MemoryUpdateOutcome::Unchanged {
                    revision: old.revision,
                });
            }
            let Some((shareable, private, bytes)) = prepare_terms(&shareable, &private, limits)?
            else {
                return Ok(record_pressure(limits, usage));
            };
            revision = state.sequence.next()?;
            let checkpoint_revision = revoke_lane_current(
                connection,
                target,
                &mut usage,
                now,
                old.checkpoint_revision,
                revision,
            )?;
            connection.prepare_cached(
                "UPDATE memory_atlas_assignments SET assignment_revision = ?3, checkpoint_revision = ?4,
                 updated_at = ?5, shareable = ?6, private_terms = ?7, retained_bytes = ?8
                 WHERE agent_instance = ?1 AND assignment_key = ?2",
            )?.execute(params![target.agent_instance.as_str(), target.assignment.as_str(), revision.as_i64(), checkpoint_revision.as_i64(), now, shareable, private, bytes])?;
            forget_row(&mut usage, old.bytes)?;
            retain_row(&mut usage, bytes)?;
        }
        terminal => {
            let Some(old) = old else {
                return Ok(MemoryUpdateOutcome::AssignmentUnavailable);
            };
            let (requested, status_name) = match terminal {
                MemoryAssignmentChange::Complete => {
                    (MemoryAssignmentStatus::Completed, "completed")
                }
                MemoryAssignmentChange::Cancel => (MemoryAssignmentStatus::Cancelled, "cancelled"),
                _ => return Err(MemoryContractError::InvalidRequest.into()),
            };
            if old.status == requested {
                return Ok(MemoryUpdateOutcome::Unchanged {
                    revision: old.revision,
                });
            }
            if old.status != MemoryAssignmentStatus::Active {
                return Ok(MemoryUpdateOutcome::AssignmentUnavailable);
            }
            revision = state.sequence.next()?;
            let checkpoint_revision = revoke_lane_current(
                connection,
                target,
                &mut usage,
                now,
                old.checkpoint_revision,
                revision,
            )?;
            connection
                .prepare_cached(
                    "UPDATE memory_atlas_assignments SET status = ?3, assignment_revision = ?4,
                 checkpoint_revision = ?5, updated_at = ?6
                 WHERE agent_instance = ?1 AND assignment_key = ?2",
                )?
                .execute(params![
                    target.agent_instance.as_str(),
                    target.assignment.as_str(),
                    status_name,
                    revision.as_i64(),
                    checkpoint_revision.as_i64(),
                    now
                ])?;
        }
    }
    finish_lane_state(connection, usage, limits, now, revision, scope)
}

/// Encode both assignment projections and apply the record ceiling to their combined size.
fn prepare_terms(
    shareable: &AssignmentShareable,
    private: &AssignmentPrivate,
    limits: MemoryBudgetLimits,
) -> DbResult<Option<(String, String, u32)>> {
    let (shareable, shareable_bytes) = encode(shareable)?;
    let (private, private_bytes) = encode(private)?;
    let bytes = shareable_bytes
        .checked_add(private_bytes)
        .ok_or(DbError::MemoryStateInvalid)?;
    if bytes > limits.record_bytes {
        return Ok(None);
    }
    Ok(Some((shareable, private, bytes)))
}

/// Conditionally update one agent's current progress and optional shared publication.
fn change_checkpoint(
    connection: &Connection,
    state: MemoryStoreState,
    target: MemoryAssignmentSelector,
    expected: MemoryRevision,
    assignment_revision: MemoryRevision,
    change: MemoryCheckpointChange,
    attribution: &MemoryAttribution,
    limits: MemoryBudgetLimits,
    now: i64,
) -> DbResult<MemoryUpdateOutcome> {
    let Some(assignment) = read_assignment(connection, &target)?
        .filter(|row| row.status == MemoryAssignmentStatus::Active)
    else {
        return Ok(MemoryUpdateOutcome::AssignmentUnavailable);
    };
    if assignment.revision != assignment_revision {
        return Ok(MemoryUpdateOutcome::Conflict {
            scope: MemoryWriteScope::Assignment { target },
            revision: assignment.revision,
        });
    }
    let scope = MemoryWriteScope::Checkpoint {
        target: target.clone(),
    };
    if assignment.checkpoint_revision != expected {
        return Ok(MemoryUpdateOutcome::Conflict {
            scope,
            revision: assignment.checkpoint_revision,
        });
    }
    let current = read_payload(connection, READ_CHECKPOINT, &target)?;
    let current_handoff = read_payload(connection, READ_HANDOFF, &target)?;
    if current
        .as_ref()
        .is_some_and(|row| row.assignment_revision != assignment_revision)
        || current_handoff
            .as_ref()
            .is_some_and(|row| row.assignment_revision != assignment_revision)
    {
        return Err(DbError::MemoryStateInvalid);
    }
    let mut usage = state.usage;
    let mut replacement_checkpoint = None;
    let mut replacement_handoff = None;
    let mut remove_publication = false;
    match change {
        MemoryCheckpointChange::Replace {
            checkpoint,
            handoff,
        } => {
            let checkpoint = encode(&CheckpointPayload {
                attribution: attribution.clone(),
                checkpoint,
            })?;
            if current
                .as_ref()
                .is_none_or(|old| old.payload != checkpoint.0)
            {
                replacement_checkpoint = Some(checkpoint);
                remove_publication = current_handoff.is_some() && handoff.is_none();
            }
            if let Some(handoff) = handoff {
                replacement_handoff = Some(encode(&HandoffPayload {
                    attribution: attribution.clone(),
                    handoff,
                })?);
            }
        }
        MemoryCheckpointChange::Publish { handoff } => {
            if current.is_none() {
                return Ok(MemoryUpdateOutcome::AssignmentUnavailable);
            }
            replacement_handoff = Some(encode(&HandoffPayload {
                attribution: attribution.clone(),
                handoff,
            })?);
        }
        MemoryCheckpointChange::Withdraw => remove_publication = current_handoff.is_some(),
    }
    if replacement_handoff
        .as_ref()
        .zip(current_handoff.as_ref())
        .is_some_and(|(new, existing)| new.0 == existing.payload)
    {
        replacement_handoff = None;
    }
    if replacement_checkpoint.is_none() && replacement_handoff.is_none() && !remove_publication {
        return Ok(MemoryUpdateOutcome::Unchanged {
            revision: assignment.checkpoint_revision,
        });
    }
    if [
        replacement_checkpoint.as_ref(),
        replacement_handoff.as_ref(),
    ]
    .into_iter()
    .flatten()
    .any(|record| record.1 > limits.record_bytes)
    {
        return Ok(record_pressure(limits, usage));
    }
    let revision = state.sequence.next()?;
    if let Some((payload, bytes)) = replacement_checkpoint {
        archive_current(connection, &target, &mut usage, now)?;
        connection.prepare_cached(
            "INSERT INTO memory_atlas_checkpoints
                 (agent_instance, assignment_key, slot, revision, assignment_revision, updated_at, expires_at, payload, retained_bytes)
             VALUES (?1, ?2, 'current', ?3, ?4, ?5, NULL, ?6, ?7)",
        )?.execute(params![target.agent_instance.as_str(), target.assignment.as_str(), revision.as_i64(), assignment_revision.as_i64(), now, payload, bytes])?;
        retain_row(&mut usage, bytes)?;
        add_checkpoint(&mut usage)?;
    }
    if let Some((payload, bytes)) = replacement_handoff {
        if let Some(old) = &current_handoff {
            forget_row(&mut usage, old.bytes)?;
        }
        connection.prepare_cached(
            "INSERT INTO memory_atlas_handoffs
                (agent_instance, assignment_key, revision, assignment_revision, published_at, payload, retained_bytes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(agent_instance, assignment_key) DO UPDATE SET
                 revision = excluded.revision, assignment_revision = excluded.assignment_revision,
                 published_at = excluded.published_at, payload = excluded.payload, retained_bytes = excluded.retained_bytes",
        )?.execute(params![target.agent_instance.as_str(), target.assignment.as_str(), revision.as_i64(), assignment_revision.as_i64(), now, payload, bytes])?;
        retain_row(&mut usage, bytes)?;
    } else if remove_publication {
        forget_handoff(connection, &target, &mut usage)?;
    }
    connection
        .prepare_cached(
            "UPDATE memory_atlas_assignments SET checkpoint_revision = ?3
         WHERE agent_instance = ?1 AND assignment_key = ?2",
        )?
        .execute(params![
            target.agent_instance.as_str(),
            target.assignment.as_str(),
            revision.as_i64()
        ])?;
    finish_lane_state(connection, usage, limits, now, revision, scope)
}

/// Clear a publication by its exact lane; return whether state was present.
fn forget_handoff(
    connection: &Connection,
    target: &MemoryAssignmentSelector,
    usage: &mut MemoryUsage,
) -> DbResult<bool> {
    let bytes = connection
        .prepare_cached(
            "DELETE FROM memory_atlas_handoffs WHERE agent_instance = ?1 AND assignment_key = ?2
         RETURNING retained_bytes",
        )?
        .query_row(
            params![target.agent_instance.as_str(), target.assignment.as_str()],
            |row| row.get::<_, u32>(0),
        )
        .optional()?;
    if let Some(bytes) = bytes {
        forget_row(usage, bytes)?;
    }
    Ok(bytes.is_some())
}

/// Archive only the latest previous checkpoint. Current slots never expire automatically.
fn archive_current(
    connection: &Connection,
    target: &MemoryAssignmentSelector,
    usage: &mut MemoryUsage,
    now: i64,
) -> DbResult<bool> {
    let args = params![target.agent_instance.as_str(), target.assignment.as_str()];
    let exists: bool = connection
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM memory_atlas_checkpoints
         WHERE agent_instance = ?1 AND assignment_key = ?2 AND slot = 'current')",
        )?
        .query_row(args, |row| row.get(0))?;
    if !exists {
        return Ok(false);
    }
    let bytes = connection.prepare_cached(
        "DELETE FROM memory_atlas_checkpoints
         WHERE agent_instance = ?1 AND assignment_key = ?2 AND slot = 'prior' RETURNING retained_bytes",
    )?.query_row(args, |row| row.get::<_, u32>(0)).optional()?;
    if let Some(bytes) = bytes {
        forget_checkpoint(usage, bytes)?;
    }
    let expiry = now
        .checked_add(PRIOR_CHECKPOINT_SECONDS)
        .ok_or(MemoryContractError::InvalidLifecycle)?;
    connection
        .prepare_cached(
            "UPDATE memory_atlas_checkpoints SET slot = 'prior', expires_at = ?3
         WHERE agent_instance = ?1 AND assignment_key = ?2 AND slot = 'current'",
        )?
        .execute(params![
            target.agent_instance.as_str(),
            target.assignment.as_str(),
            expiry
        ])?;
    Ok(true)
}

/// Invalidate live progress and publication when a parent changes assignment authority.
fn revoke_lane_current(
    connection: &Connection,
    target: &MemoryAssignmentSelector,
    usage: &mut MemoryUsage,
    now: i64,
    old: MemoryRevision,
    new: MemoryRevision,
) -> DbResult<MemoryRevision> {
    let archived = archive_current(connection, target, usage, now)?;
    let withdrawn = forget_handoff(connection, target, usage)?;
    Ok(if archived || withdrawn { new } else { old })
}

/// Report a rejected record-bound write without exposing private record content.
fn record_pressure(limits: MemoryBudgetLimits, usage: MemoryUsage) -> MemoryUpdateOutcome {
    MemoryUpdateOutcome::Pressure {
        pressure: MemoryPressure {
            band: MemoryPressureBand::OverBudget,
            ..limits.pressure(usage)
        },
        candidates: Vec::new(),
    }
}

/// Publish one database sequence when the complete authored mutation fits its budgets.
fn finish_lane_state(
    connection: &Connection,
    mut usage: MemoryUsage,
    limits: MemoryBudgetLimits,
    now: i64,
    revision: MemoryRevision,
    scope: MemoryWriteScope,
) -> DbResult<MemoryUpdateOutcome> {
    let cleanup = crate::memory::maintenance::plan(connection, usage, limits, now)?;
    cleanup.apply(connection)?;
    usage = cleanup.after();
    let shared_changed = cleanup.changed_shared();
    if !fits(limits, usage) {
        return Ok(MemoryUpdateOutcome::Pressure {
            pressure: limits.pressure(usage),
            candidates: Vec::new(),
        });
    }
    connection.execute(
        "UPDATE memory_atlas_state SET sequence = ?1,
           shared_revision = CASE WHEN ?2 THEN ?1 ELSE shared_revision END,
           retained_bytes = ?3, retained_rows = ?4, checkpoint_rows = ?5 WHERE singleton = 1",
        params![
            revision.as_i64(),
            shared_changed,
            usage.retained_bytes,
            usage.rows,
            usage.checkpoints
        ],
    )?;
    Ok(MemoryUpdateOutcome::Changed { revision, scope })
}
