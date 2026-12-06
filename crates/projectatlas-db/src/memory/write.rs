//! Revision-conditional authored Memory Atlas writes.

use super::{FactPayload, MemoryStoreState, initiative_key, load_state, maintenance};
use crate::{AtlasStore, DbError, DbResult};
use projectatlas_core::memory::{
    MemoryAgentInstance, MemoryAssignmentSelector, MemoryAttribution, MemoryBudgetLimits,
    MemoryContractError, MemoryFact, MemoryFactBody, MemoryIdentity, MemoryInitiative,
    MemoryLifecycle, MemoryReview, MemoryRevision, MemorySkillScope, MemoryUpdate,
    MemoryUpdateOutcome, MemoryUsage, MemoryWriteScope,
};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use std::collections::BTreeSet;

pub(super) mod lane;

/// Stable key used to compare prepared new content to retained content before any change.
const EXISTING_FACT: &str = "
    SELECT retained_bytes, payload = ?3 FROM memory_atlas_facts
    WHERE kind = ?1 AND stable_key = ?2";
/// Explicit removal selects one complete stable identity by primary key.
const REMOVE_FACT: &str = "
    DELETE FROM memory_atlas_facts WHERE kind = ?1 AND stable_key = ?2 RETURNING retained_bytes";
/// Complete replacement of one fact including all normalized filters and owner metadata.
const UPSERT_FACT: &str = "
    INSERT INTO memory_atlas_facts
        (kind, stable_key, reviewed, initiative_key, expires_at, revision, updated_at, payload, retained_bytes)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
    ON CONFLICT(kind, stable_key) DO UPDATE SET
        reviewed = excluded.reviewed, initiative_key = excluded.initiative_key,
        expires_at = excluded.expires_at, revision = excluded.revision, updated_at = excluded.updated_at,
        payload = excluded.payload, retained_bytes = excluded.retained_bytes";

/// One replacement validated and encoded before attempting to open a writer.
struct PreparedFact {
    /// Storage identity used for stable replacement and deduplication.
    identity: MemoryIdentity,
    /// Review state persisted independently for bounded selection.
    reviewed: bool,
    /// Explicit issue or specification task filter, when present.
    initiative: Option<String>,
    /// Expiry of an eligible volatile shared checkpoint.
    expiry: Option<i64>,
    /// Canonical content encoding including store-supplied attribution.
    payload: String,
    /// Exact retained UTF-8 bytes calculated on the prepared payload.
    bytes: u32,
}

/// One bounded shared-context reflection after field validation.
struct PreparedBatch {
    /// Previously observed target scope revision.
    expected: MemoryRevision,
    /// Complete replacements keyed by responsibility and canonical identity.
    upsert: Vec<PreparedFact>,
    /// Exact obsolete or superseded identities.
    remove: BTreeSet<MemoryIdentity>,
}

/// Shared batches are encoded before entering the write transaction.
enum PreparedUpdate {
    /// Validated shared reflection.
    Shared(PreparedBatch),
    /// Assignment or checkpoint lifecycle operation.
    Lane(Box<MemoryUpdate>),
}

/// Authority established by the trusted local route or by independent host evidence.
/// No variant is deserializable from a caller's Memory Atlas request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MemoryWriteAuthority {
    /// Existing CLI or raw stdio MCP local operator trust.
    LocalOperator,
    /// Independently admitted agent writing its private lane and explicit publication.
    VerifiedCheckpoint {
        /// Exact host-bound actor instance.
        actor: MemoryAgentInstance,
    },
    /// Independently verified parent binding for one exact delegated lifecycle.
    VerifiedParent {
        /// Exact host-bound parent.
        actor: MemoryAgentInstance,
        /// Exact child assignment this parent is authorized to administer.
        target: MemoryAssignmentSelector,
    },
    /// Independently authorized project memory author for the current worktree.
    VerifiedProjectAuthor {
        /// Exact host-bound actor instance.
        actor: MemoryAgentInstance,
    },
}

impl MemoryWriteAuthority {
    /// Check operation ownership before the holder can inspect or update the lane.
    fn admit(
        &self,
        request: &MemoryUpdate,
        project: projectatlas_core::graph::ProjectInstanceId,
    ) -> DbResult<MemoryAttribution> {
        let actor = match (self, request) {
            (Self::LocalOperator, _) => return Ok(MemoryAttribution::LocalOperator),
            (Self::VerifiedProjectAuthor { actor }, MemoryUpdate::SharedContext { .. })
                if actor.project_instance == project =>
            {
                actor
            }
            (Self::VerifiedCheckpoint { actor }, MemoryUpdate::Checkpoint { target, .. })
                if actor.project_instance == project
                    && target.project_instance == project
                    && actor.agent_instance == target.agent_instance =>
            {
                actor
            }
            (
                Self::VerifiedParent {
                    actor,
                    target: authorized,
                },
                MemoryUpdate::Assignment { target, .. },
            ) if target == authorized && target.project_instance == project => actor,
            _ => return Err(MemoryContractError::ScopeNotAdmitted.into()),
        };
        Ok(MemoryAttribution::VerifiedAgent {
            actor: actor.clone(),
        })
    }
}

impl AtlasStore {
    /// Apply one conditional authored mutation to the exact selected database.
    ///
    /// # Errors
    ///
    /// Returns an error when the request or limits are invalid, the store
    /// has no admitted writable project binding, or `SQLite` refuses the transaction.
    pub fn apply_memory_update(
        &self,
        request: MemoryUpdate,
        authority: &MemoryWriteAuthority,
        limits: MemoryBudgetLimits,
        now: u64,
    ) -> DbResult<MemoryUpdateOutcome> {
        let limits = limits.validate()?;
        let database_time =
            i64::try_from(now).map_err(|_range| MemoryContractError::InvalidLifecycle)?;
        let project_instance = self
            .validated_project_instance_id
            .ok_or(DbError::ProjectInstanceIdentityMissing)?;
        let attribution = authority.admit(&request, project_instance)?;
        let request = match request {
            MemoryUpdate::SharedContext {
                expected_revision,
                upsert,
                remove,
            } => PreparedUpdate::Shared(prepare_shared_batch(
                expected_revision,
                upsert,
                remove,
                &attribution,
                now,
            )?),
            update => PreparedUpdate::Lane(Box::new(update)),
        };
        self.require_mutation_scope()?;
        let root = self
            .validated_project_root_identity
            .as_ref()
            .ok_or(DbError::ProjectRootMissing)?;
        let transaction =
            Transaction::new_unchecked(&self.connection, TransactionBehavior::Immediate)?;
        let result = crate::schema::validate_active_native_binding(
            &transaction,
            Some(root),
            Some(project_instance),
        )
        .and_then(|()| load_state(&transaction, project_instance))
        .and_then(|state| match request {
            PreparedUpdate::Shared(batch) => {
                update_shared(&transaction, state, batch, limits, database_time)
            }
            PreparedUpdate::Lane(update) => lane::update(
                &transaction,
                state,
                *update,
                &attribution,
                limits,
                database_time,
            ),
        });
        finish_update(transaction, result)
    }
}

/// Commit changed state only. Typed conflicts and pressure always roll back.
fn finish_update(
    transaction: Transaction<'_>,
    result: DbResult<MemoryUpdateOutcome>,
) -> DbResult<MemoryUpdateOutcome> {
    match result {
        Ok(result @ MemoryUpdateOutcome::Changed { .. }) => {
            transaction.commit()?;
            Ok(result)
        }
        Ok(result) => {
            transaction.rollback()?;
            Ok(result)
        }
        Err(operation) => match transaction.rollback() {
            Ok(()) => Err(operation),
            Err(rollback) => Err(DbError::TransactionRollback {
                operation: Box::new(operation),
                rollback,
            }),
        },
    }
}

/// Reject ambiguous identities and broken invariants before opening a database writer.
fn prepare_shared_batch(
    expected: MemoryRevision,
    facts: Vec<MemoryFact>,
    obsolete: Vec<MemoryIdentity>,
    attribution: &MemoryAttribution,
    now: u64,
) -> DbResult<PreparedBatch> {
    if facts.len().saturating_add(obsolete.len()) > MemoryBudgetLimits::MAXIMUM.rows as usize {
        return Err(MemoryContractError::InvalidRequest.into());
    }
    let mut identities = BTreeSet::new();
    let mut remove = BTreeSet::new();
    for identity in obsolete {
        if !identities.insert(identity.clone()) {
            return Err(MemoryContractError::InvalidRequest.into());
        }
        remove.insert(identity);
    }
    let mut upsert = Vec::with_capacity(facts.len());
    for fact in facts {
        let identity = fact.identity();
        if !identities.insert(identity.clone()) {
            return Err(MemoryContractError::InvalidRequest.into());
        }
        if let MemoryFactBody::Decision {
            supersedes: Some(key),
        } = &fact.body
        {
            let superseded = MemoryIdentity {
                kind: identity.kind,
                key: key.clone(),
            };
            if !identities.insert(superseded.clone()) {
                return Err(MemoryContractError::InvalidRequest.into());
            }
            remove.insert(superseded);
        }
        fact.lifecycle.validate(identity.kind, now)?;
        let initiative = match &fact.body {
            MemoryFactBody::SkillRoute { route } => match &route.scope {
                MemorySkillScope::ProjectGoal => None,
                MemorySkillScope::ActiveIssue { target } => Some(initiative_key(target)?),
            },
            MemoryFactBody::Checkpoint {
                issue: Some(issue), ..
            } => Some(initiative_key(&MemoryInitiative::Issue {
                issue: issue.clone(),
            })?),
            _ => None,
        };
        let expiry = match fact.lifecycle {
            MemoryLifecycle::Current => None,
            MemoryLifecycle::Volatile { expires_at } => Some(
                i64::try_from(expires_at)
                    .map_err(|_range| MemoryContractError::InvalidLifecycle)?,
            ),
        };
        let reviewed = fact.review == MemoryReview::Reviewed;
        let payload = serde_json::to_string(&FactPayload {
            attribution: attribution.clone(),
            fact,
        })
        .map_err(|_private_encoding| DbError::MemoryStateInvalid)?;
        let bytes =
            u32::try_from(payload.len()).map_err(|_range| MemoryContractError::InvalidRequest)?;
        if bytes > MemoryBudgetLimits::MAXIMUM.record_bytes {
            return Err(MemoryContractError::InvalidRequest.into());
        }
        upsert.push(PreparedFact {
            identity,
            reviewed,
            initiative,
            expiry,
            payload,
            bytes,
        });
    }
    Ok(PreparedBatch {
        expected,
        upsert,
        remove,
    })
}

/// Apply shared-context replacement and expiry in one revision-conditional transaction.
fn update_shared(
    connection: &Connection,
    state: MemoryStoreState,
    batch: PreparedBatch,
    limits: MemoryBudgetLimits,
    now: i64,
) -> DbResult<MemoryUpdateOutcome> {
    if batch.expected != state.shared_revision {
        return Ok(MemoryUpdateOutcome::Conflict {
            scope: MemoryWriteScope::SharedContext,
            revision: state.shared_revision,
        });
    }
    let oversize = batch
        .upsert
        .iter()
        .filter(|fact| fact.bytes > limits.record_bytes)
        .map(|fact| fact.identity.clone())
        .collect::<Vec<_>>();
    if !oversize.is_empty() {
        return Ok(MemoryUpdateOutcome::Pressure {
            pressure: projectatlas_core::memory::MemoryPressure {
                band: projectatlas_core::memory::MemoryPressureBand::OverBudget,
                ..limits.pressure(state.usage)
            },
            candidates: oversize,
        });
    }
    let mut usage = state.usage;
    let mut changed = false;
    let mut remove = connection.prepare_cached(REMOVE_FACT)?;
    for identity in batch.remove {
        if let Some(bytes) = remove
            .query_row(
                params![identity.kind.as_str(), identity.key.as_str()],
                |row| row.get::<_, u32>(0),
            )
            .optional()?
        {
            forget_fact(&mut usage, identity.kind, bytes)?;
            changed = true;
        }
    }
    drop(remove);
    let mut existing = connection.prepare_cached(EXISTING_FACT)?;
    let mut upsert = connection.prepare_cached(UPSERT_FACT)?;
    for fact in batch.upsert {
        let old = existing
            .query_row(
                params![
                    fact.identity.kind.as_str(),
                    fact.identity.key.as_str(),
                    fact.payload
                ],
                |row| Ok((row.get::<_, u32>(0)?, row.get::<_, bool>(1)?)),
            )
            .optional()?;
        if old.is_some_and(|(_, same)| same) {
            continue;
        }
        if let Some((bytes, _)) = old {
            forget_fact(&mut usage, fact.identity.kind, bytes)?;
        }
        retain_row(&mut usage, fact.bytes)?;
        if fact.identity.kind == projectatlas_core::memory::MemoryKind::Checkpoint {
            add_checkpoint(&mut usage)?;
        }
        let new_revision = state.sequence.next()?;
        upsert.execute(params![
            fact.identity.kind.as_str(),
            fact.identity.key.as_str(),
            fact.reviewed,
            fact.initiative,
            fact.expiry,
            new_revision.as_i64(),
            now,
            fact.payload,
            fact.bytes
        ])?;
        changed = true;
    }
    drop(existing);
    drop(upsert);
    if !changed {
        return Ok(MemoryUpdateOutcome::Unchanged {
            revision: state.shared_revision,
        });
    }
    let cleanup = maintenance::plan(connection, usage, limits, now)?;
    cleanup.apply(connection)?;
    usage = cleanup.after();
    if !fits(limits, usage) {
        return Ok(MemoryUpdateOutcome::Pressure {
            pressure: limits.pressure(usage),
            candidates: Vec::new(),
        });
    }
    let revision = state.sequence.next()?;
    connection.execute(
        "UPDATE memory_atlas_state SET sequence = ?1, shared_revision = ?1,
         retained_bytes = ?2, retained_rows = ?3, checkpoint_rows = ?4 WHERE singleton = 1",
        params![
            revision.as_i64(),
            usage.retained_bytes,
            usage.rows,
            usage.checkpoints
        ],
    )?;
    Ok(MemoryUpdateOutcome::Changed {
        revision,
        scope: MemoryWriteScope::SharedContext,
    })
}

/// Count one removed shared fact once, including any checkpoint capacity.
fn forget_fact(
    usage: &mut MemoryUsage,
    kind: projectatlas_core::memory::MemoryKind,
    bytes: u32,
) -> DbResult<()> {
    if kind == projectatlas_core::memory::MemoryKind::Checkpoint {
        forget_checkpoint(usage, bytes)
    } else {
        forget_row(usage, bytes)
    }
}

/// Count one additional current or historical checkpoint.
fn add_checkpoint(usage: &mut MemoryUsage) -> DbResult<()> {
    usage.checkpoints = usage
        .checkpoints
        .checked_add(1)
        .ok_or(DbError::MemoryStateInvalid)?;
    Ok(())
}

/// Count one removed checkpoint and its storage bytes.
fn forget_checkpoint(usage: &mut MemoryUsage, bytes: u32) -> DbResult<()> {
    forget_row(usage, bytes)?;
    usage.checkpoints = usage
        .checkpoints
        .checked_sub(1)
        .ok_or(DbError::MemoryStateInvalid)?;
    Ok(())
}

/// Account for one retained content row, rejecting impossible counter overflow.
fn retain_row(usage: &mut MemoryUsage, bytes: u32) -> DbResult<()> {
    usage.retained_bytes = usage
        .retained_bytes
        .checked_add(bytes)
        .ok_or(DbError::MemoryStateInvalid)?;
    usage.rows = usage
        .rows
        .checked_add(1)
        .ok_or(DbError::MemoryStateInvalid)?;
    Ok(())
}

/// Account for one removed content row, rejecting inconsistent counters.
fn forget_row(usage: &mut MemoryUsage, bytes: u32) -> DbResult<()> {
    usage.retained_bytes = usage
        .retained_bytes
        .checked_sub(bytes)
        .ok_or(DbError::MemoryStateInvalid)?;
    usage.rows = usage
        .rows
        .checked_sub(1)
        .ok_or(DbError::MemoryStateInvalid)?;
    Ok(())
}

/// Check the total retained bounds reached by the proposed post-cleanup snapshot.
fn fits(limits: MemoryBudgetLimits, usage: MemoryUsage) -> bool {
    usage.retained_bytes <= limits.retained_bytes
        && usage.rows <= limits.rows
        && usage.checkpoints <= limits.checkpoints
}
