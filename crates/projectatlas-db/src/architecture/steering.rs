//! Durable receipts for operator-approved work. Live messages, drafts, and
//! bearer credentials stay with the host and never enter this store.

use crate::{AtlasStore, DbError, DbResult};
use projectatlas_core::IndexGeneration;
use projectatlas_core::architecture::{ReviewAction, Reviewer};
use projectatlas_core::memory::{MemoryKey, MemoryRevision};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

/// The only recovery lookups are by request ID or latest request for a subject.
pub(crate) fn create_schema(connection: &Connection) -> DbResult<()> {
    connection.execute_batch(
        "CREATE TABLE architecture_steering (
           sequence INTEGER PRIMARY KEY,
           apply_id TEXT NOT NULL UNIQUE CHECK(length(apply_id) BETWEEN 1 AND 96),
           subject TEXT NOT NULL CHECK(length(subject) BETWEEN 1 AND 96),
           digest TEXT NOT NULL CHECK(length(digest)=64),
           payload BLOB NOT NULL CHECK(length(payload) BETWEEN 1 AND 4096)
         ) STRICT;
         CREATE INDEX idx_steering_subject ON architecture_steering(subject, sequence);",
    )?;
    Ok(())
}

/// Identity of a single immutable authorization, independent of a live connection.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    /// Opaque ID issued during review.
    pub apply_id: MemoryKey,
    /// Component or relationship in this checkout.
    pub subject: MemoryKey,
    /// Latest subject revision when the operator reviewed the request.
    pub revision: MemoryRevision,
    /// Verified evidence that motivated this change.
    pub evidence_revision: MemoryKey,
    /// Only this assignment revision may carry out the work.
    pub recipient: Reviewer,
    /// Fingerprint of the approved payload including scope and recipient.
    pub digest: MemoryKey,
}

/// Acknowledgment and even completion at the host are distinct from verification.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum Progress {
    /// Committed before enqueue. A restart can leave delivery unknown.
    Approved,
    /// One admitted recipient reserved the delivery.
    Claimed,
    /// The named host received the request.
    Delivered,
    /// The assigned agent accepted the request.
    Acknowledged,
    /// The host reserved the single execution attempt.
    Started,
    /// The agent reports completion. Independent checks are outstanding.
    Reported {
        /// Source publication at the handoff to verification.
        generation: IndexGeneration,
        /// Only verification against this reported evidence can close the work.
        evidence_revision: MemoryKey,
        /// Later verification must refer to a subsequent review.
        revision: MemoryRevision,
    },
    /// The operator withdrew approval before execution.
    Canceled,
    /// The recipient or operator confirmed failure after reconciliation.
    Failed,
    /// The verifier recorded passing checks against an accepted review.
    Verified {
        /// Durable review event containing the checks.
        revision: MemoryRevision,
    },
}

impl Progress {
    /// No transition can grant a second execution attempt.
    fn follows(&self, prior: &Self) -> bool {
        use Progress::{
            Acknowledged, Approved, Canceled, Claimed, Delivered, Failed, Reported, Started,
            Verified,
        };
        matches!(
            (prior, self),
            (Approved, Claimed)
                | (Claimed, Delivered)
                | (Delivered, Acknowledged)
                | (Acknowledged, Started)
                | (Started, Reported { .. })
                | (
                    Approved | Claimed | Delivered | Acknowledged,
                    Canceled | Failed
                )
                | (Started | Reported { .. }, Failed)
        ) || matches!((prior,self),
            (Reported {revision: report, ..}, Verified {revision}) if revision > report)
    }

    /// Keep an uncertain outcome visible until reconciled by an authorized actor.
    #[must_use]
    pub const fn terminal(&self) -> bool {
        matches!(self, Self::Canceled | Self::Failed | Self::Verified { .. })
    }
}

/// One durable transition at the host or verification boundary.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    /// Recorded server time in seconds.
    pub recorded_at: i64,
    /// Action that became durable.
    pub progress: Progress,
}

/// A bounded record of one request. It cannot deliver or execute anything.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    /// Scope that was presented for confirmation.
    pub approval: Approval,
    /// Monotonic, acyclic progression from approval to an outcome.
    pub history: Vec<Transition>,
}

impl Receipt {
    /// Return the last recorded step, never an inferred outcome.
    ///
    /// # Errors
    /// An empty receipt has no authorization.
    pub fn latest(&self) -> DbResult<&Transition> {
        self.history.last().ok_or(DbError::ReviewInvalid)
    }

    /// Do not deserialize a corrupt sequence as an executable instruction.
    fn validate(&self) -> DbResult<()> {
        let a = &self.approval;
        if a.revision == MemoryRevision::INITIAL
            || a.recipient.assignment_revision == MemoryRevision::INITIAL
            || a.digest.as_str().len() != 64
            || !a.digest.as_str().bytes().all(|b| b.is_ascii_hexdigit())
            || self.history.iter().any(|entry| matches!(entry.progress,
                Progress::Reported{generation,revision,..} if generation==IndexGeneration::ZERO || revision<a.revision))
            || self
                .history
                .first()
                .is_none_or(|step| step.progress != Progress::Approved || step.recorded_at < 0)
            || self.history.windows(2).any(|w| {
                !w[1].progress.follows(&w[0].progress) || w[1].recorded_at < w[0].recorded_at
            })
        {
            return Err(DbError::ReviewInvalid);
        }
        Ok(())
    }

    /// Encode only typed, bounded fields without including data in errors.
    fn encode(&self) -> DbResult<Vec<u8>> {
        self.validate()?;
        serde_json::to_vec(self).map_err(|_invalid| DbError::ReviewInvalid)
    }
}

/// A replay returns the same receipt without granting the side effect again.
#[derive(Debug)]
pub struct Recorded {
    /// Durable result, including after a lost response.
    pub receipt: Receipt,
    /// Only a new transition can enqueue a request or begin execution.
    pub changed: bool,
}

impl AtlasStore {
    /// Read one receipt using a unique ID or the indexed subject history.
    fn read_steering(&self, sql: &str, key: &MemoryKey) -> DbResult<Option<Receipt>> {
        let mut stmt = self.connection.prepare_cached(sql)?;
        let mut rows = stmt.query([key.as_str()])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let bytes = row
            .get_ref(3)?
            .as_blob()
            .map_err(|_invalid| DbError::ReviewInvalid)?;
        let receipt: Receipt =
            serde_json::from_slice(bytes).map_err(|_invalid| DbError::ReviewInvalid)?;
        let a = &receipt.approval;
        let field = |i: usize| {
            row.get_ref(i)?
                .as_str()
                .map_err(|_invalid| DbError::ReviewInvalid)
        };
        if self.validated_project_instance_id != Some(a.recipient.target.project_instance)
            || a.apply_id.as_str() != field(0)?
            || a.subject.as_str() != field(1)?
            || a.digest.as_str() != field(2)?
        {
            return Err(DbError::ReviewInvalid);
        }
        receipt.validate()?;
        Ok(Some(receipt))
    }

    /// Recover an approved request without reconstructing the private message.
    ///
    /// # Errors
    /// Rejects inconsistent bindings, malformed rows and database errors.
    pub fn steering_receipt(&self, id: &MemoryKey) -> DbResult<Option<Receipt>> {
        self.read_steering(
            "SELECT apply_id,subject,digest,payload FROM architecture_steering WHERE apply_id=?1",
            id,
        )
    }

    /// Find a pending or completed action when revisiting a component after restart.
    ///
    /// # Errors
    /// Rejects inconsistent bindings, malformed rows and database errors.
    pub fn latest_steering(&self, subject: &MemoryKey) -> DbResult<Option<Receipt>> {
        self.read_steering("SELECT apply_id,subject,digest,payload FROM architecture_steering WHERE subject=?1 ORDER BY sequence DESC LIMIT 1", subject)
    }

    /// Reserve or advance approved work under the caller's validated publication.
    /// The caller checks source freshness, scope and actor permissions inside the
    /// same write transaction. Never dispatch until that transaction commits.
    ///
    /// # Errors
    /// Rejects inconsistent IDs, stale assignments, competing work, skipped
    /// stages, unrelated verification and failed writes.
    pub fn record_steering(
        &self,
        approval: &Approval,
        progress: Progress,
        now: i64,
    ) -> DbResult<Recorded> {
        use Progress::{Approved, Reported, Verified};
        self.with_validated_write(|connection| {
            let recipient = &approval.recipient;
            // An operator may withdraw a pending request even after reassignment.
            if !matches!(
                progress,
                Progress::Canceled | Progress::Failed | Verified { .. }
            ) {
                self.require_active_assignment(&recipient.target, recipient.assignment_revision)?;
            }
            let previous = self.steering_receipt(&approval.apply_id)?;
            let mut receipt = if let Some(receipt) = previous {
                if receipt.approval != *approval {
                    return Err(DbError::ReviewRequestReused);
                }
                if receipt
                    .history
                    .iter()
                    .any(|entry| entry.progress == progress)
                {
                    return Ok(Recorded {
                        receipt,
                        changed: false,
                    });
                }
                if !progress.follows(&receipt.latest()?.progress) {
                    return Err(DbError::ReviewConflict);
                }
                receipt
            } else {
                if progress != Approved
                    || self
                        .latest_steering(&approval.subject)?
                        .map(|prior| prior.latest().map(|step| !step.progress.terminal()))
                        .transpose()?
                        .unwrap_or(false)
                {
                    return Err(DbError::ReviewConflict);
                }
                Receipt {
                    approval: approval.clone(),
                    history: Vec::new(),
                }
            };
            let subject = &approval.subject;
            if !matches!(progress, Progress::Canceled | Progress::Failed) {
                let current = self.current_review(subject)?;
                let latest = current
                    .iter()
                    .max_by_key(|event| event.revision)
                    .ok_or(DbError::ReviewConflict)?;
                if let Verified { revision } = progress {
                    let Reported {
                        evidence_revision, ..
                    } = &receipt.latest()?.progress
                    else {
                        return Err(DbError::ReviewConflict);
                    };
                    if &latest.request.evidence_revision != evidence_revision
                        || revision != latest.revision
                        || !matches!(
                            latest.request.change,
                            ReviewAction::Verify { passed: true, .. }
                        )
                    {
                        return Err(DbError::ReviewConflict);
                    }
                } else if let Reported {
                    generation,
                    revision,
                    ..
                } = progress
                {
                    if latest.revision != revision
                        || self.repository_graph_generation()? != Some(generation)
                    {
                        return Err(DbError::ReviewConflict);
                    }
                } else if latest.revision != approval.revision
                    || latest.request.evidence_revision != approval.evidence_revision
                {
                    return Err(DbError::ReviewConflict);
                }
            }
            let insert = progress == Approved;
            receipt.history.push(Transition {
                recorded_at: now,
                progress,
            });
            let bytes = receipt.encode()?;
            let id = approval.apply_id.as_str();
            let changed = if insert {
                connection.execute(
                    "INSERT INTO architecture_steering(apply_id,subject,digest,payload)
                     VALUES(?1,?2,?3,?4)",
                    params![id, subject.as_str(), approval.digest.as_str(), bytes],
                )?
            } else {
                connection.execute(
                    "UPDATE architecture_steering SET payload=?2 WHERE apply_id=?1",
                    params![id, bytes],
                )?
            };
            if changed != 1 {
                return Err(DbError::ReviewConflict);
            }
            Ok(Recorded {
                receipt,
                changed: true,
            })
        })
    }
}
