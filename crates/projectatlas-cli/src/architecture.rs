//! Local architecture commands. No Center session, hook or MCP registration is required.

use crate::{
    Cli, CliError, SourceObservationRegistry, absolute_path, encode_agent_payload, memory,
    print_output, runtime, write_stderr,
};
use projectatlas_core::architecture::{ReviewAction, ReviewRequest, Reviewer};
use projectatlas_core::memory::{MemoryKey, MemoryRevision};
use projectatlas_db::{AtlasStore, DbError};
use projectatlas_service::architecture::{
    ReviewAdmission, ReviewAuthority, ReviewChange, ReviewError, ReviewPage, ReviewSelection,
    inspect_review, prepare_review, review_page,
};
use serde::{Deserialize, Serialize};
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};

/// Shared transport-safe reason for a rejected architecture change.
pub(crate) fn refusal(error: &CliError) -> Option<ReviewError> {
    use projectatlas_service::ServiceError;
    match error {
        CliError::Service(ServiceError::Review(reason)) => Some(*reason),
        CliError::Service(ServiceError::Db(error)) | CliError::Db(error) => match error {
            DbError::ReviewConflict => Some(ReviewError::Stale),
            DbError::ReviewRequestReused => Some(ReviewError::RequestReused),
            DbError::ReviewInvalid => Some(ReviewError::InvalidRecord),
            _ => None,
        },
        _ => None,
    }
}

#[cfg_attr(
    not(test),
    expect(
        clippy::missing_docs_in_private_items,
        reason = "Clap preserves parent command help when the shared subcommands have no container rustdoc"
    )
)]
#[derive(Debug, clap::Subcommand)]
#[command(defer = true)]
pub(crate) enum ArchitectureCommand {
    /// List proposed components, relationships and current review states.
    Overview {
        /// Resume after the last subject from the previous page.
        #[arg(long)]
        after: Option<String>,
    },
    /// Review finding counts, topic coverage and changes for this checkout.
    Monitor {
        /// Filter the open list and trend by one assessment tag.
        #[arg(long)]
        topic: Option<String>,
        /// Filter by low, medium or high impact.
        #[arg(long)]
        impact: Option<String>,
        /// Filter by limited, supported or reproduced evidence.
        #[arg(long)]
        confidence: Option<String>,
        /// Current review state, e.g. failed or `awaiting_decision`.
        #[arg(long, conflicts_with = "at")]
        status: Option<String>,
        /// One component or connection key.
        #[arg(long)]
        subject: Option<String>,
        /// One reviewer instance.
        #[arg(long)]
        agent: Option<String>,
        /// Search the finding and recommendation.
        #[arg(long)]
        search: Option<String>,
        /// Read the findings open at this retained review revision.
        #[arg(long)]
        at: Option<String>,
        /// Continue the list after the last returned subject.
        #[arg(long)]
        after: Option<String>,
    },
    /// Recover outstanding work without triggering an agent or refreshing the index.
    Pending {
        /// Resume after the last subject from the previous page.
        #[arg(long)]
        after: Option<String>,
        /// Resume only the unmapped files, using the previous `next_after_path`.
        #[arg(long, conflicts_with = "after")]
        after_path: Option<String>,
        /// Compare this checkout's direct review evidence with a registered sibling.
        #[arg(long, conflicts_with = "after_path")]
        worktree: Option<String>,
    },
    /// Read local checklist progress for an exact, active assignment.
    Tasks {
        /// Target and `assignment_revision` JSON. Pass `-` for stdin.
        #[arg(long)]
        input: PathBuf,
    },
    /// Inspect evidence and prior judgments, or preview a proposed scope.
    Inspect {
        /// Stable subject ID.
        subject: String,
        /// Proposed scope JSON. Pass `-` for stdin.
        #[arg(long)]
        scope: Option<PathBuf>,
    },
    /// Read local changes, a subject's full records, or an earlier authored model.
    History {
        /// Optional stable subject ID. Omit for checkout-wide changes.
        subject: Option<String>,
        /// Return versions older than this revision.
        #[arg(long)]
        before: Option<String>,
        /// Reconstruct boundaries at this exact revision, without live source or activity.
        #[arg(long, conflicts_with_all = ["subject", "before"])]
        at: Option<String>,
        /// Continue a historical model with the returned `next_after` cursor.
        #[arg(long, requires = "at")]
        after: Option<String>,
    },
    /// Preview or confirm cleanup of old publication stamps. Preserve authored history.
    Compact {
        /// Keep publication metadata for this many days.
        #[arg(long, required_unless_present = "max_bytes")]
        keep_days: Option<u32>,
        /// Bound retained publication bytes, keeping the latest revision.
        #[arg(long)]
        max_bytes: Option<u64>,
        /// Apply one batch after previewing the same policy.
        #[arg(long, requires = "preview_token")]
        apply: bool,
        /// Pass the exact token returned by the preview.
        #[arg(long, requires = "apply")]
        preview_token: Option<String>,
    },
    /// Propose a scope, claim a review or submit the assigned agent's assessment.
    Update {
        /// JSON with reviewer and request. Pass `-` for stdin.
        #[arg(long)]
        input: PathBuf,
    },
    /// Confirm a decision, retirement or observed check result interactively.
    Confirm {
        /// JSON request to review at the terminal.
        #[arg(long)]
        input: PathBuf,
    },
}

/// Explicit local assignment, rechecked on the admitted connection.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AgentUpdate {
    /// Agent and active assignment revision.
    reviewer: Reviewer,
    /// Proposed operation.
    request: ReviewRequest,
}

/// The same receipt is returned on an exact retry.
#[derive(Serialize)]
pub(crate) struct Receipt<'a> {
    /// Idempotency key.
    request_id: &'a MemoryKey,
    /// Subject selected by the caller.
    subject: &'a MemoryKey,
    /// Committed revision.
    revision: MemoryRevision,
}

/// Read a single UTC timestamp for an observed assignment or claim.
pub(crate) fn now() -> Result<i64, CliError> {
    i64::try_from(memory::now()?).map_err(|_overflow| DbError::ReviewInvalid.into())
}

/// Decode an explicit key with the shared canonical syntax.
fn key(value: &str) -> Result<MemoryKey, CliError> {
    MemoryKey::try_from(value.to_owned()).map_err(|source| DbError::from(source).into())
}

/// The operator must see the exact decision and selected checkout before the write.
fn confirm(root: &Path, request: &ReviewRequest) -> Result<ReviewAuthority<'static>, CliError> {
    let refused = || CliError::Service(ReviewError::OutsideScope.into());
    let authority = match request.change {
        ReviewAction::Decide { .. } | ReviewAction::Retire { .. } => ReviewAuthority::Architect,
        ReviewAction::Verify { .. } => ReviewAuthority::Verifier,
        _ => return Err(refused()),
    };
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err(refused());
    }
    write_stderr(&format!(
        "Checkout {}\n{}\nType the request ID to confirm this record, or Enter to cancel.\n",
        root.display(),
        serde_json::to_string_pretty(request)?
    ))?;
    let mut reply = String::new();
    io::stdin().read_line(&mut reply)?;
    if reply.trim() != request.request_id.as_str() {
        return Err(refused());
    }
    Ok(authority)
}

impl<'a> Receipt<'a> {
    /// Build the same acknowledgement for a retry as for a fresh commit.
    pub(crate) fn new(request: &'a ReviewRequest, revision: MemoryRevision) -> Self {
        Self {
            request_id: &request.request_id,
            subject: &request.subject,
            revision,
        }
    }
}

/// Source preparation precedes short-lived host, registration and SQLite exclusion.
pub(crate) struct PreparedReview {
    /// Verified checkout-local writer. No transaction is held during preparation.
    pub(crate) writer: AtlasStore,
    /// Observation revalidated inside the final transaction.
    admission: runtime::VerifiedMutationAdmission,
    /// Optional Git context collected before the final source witness.
    checkout: Option<projectatlas_core::architecture::ReviewCheckout>,
}

impl PreparedReview {
    /// Establish a fresh witness for an authorized write.
    pub(crate) fn prepare(
        observations: &SourceObservationRegistry,
        db: &Path,
        root: &Path,
        config: Option<&Path>,
        request: &ReviewRequest,
        control: &crate::IndexWorkControl,
    ) -> Result<Self, CliError> {
        let writer = runtime::open_current_store(db, root)?;
        if writer.project_instance_id()? != Some(request.project_instance) {
            return Err(CliError::Service(ReviewError::OutsideScope.into()));
        }
        let checkout =
            projectatlas_service::architecture::timeline::observe_review_checkout(root, control);
        let admission = observations.admit_mutation(db, root, config, control)?;
        Ok(Self {
            writer,
            admission,
            checkout,
        })
    }

    /// Commit only while the checkout and caller's authority are still current.
    pub(crate) fn submit<'a>(
        &self,
        request: &'a ReviewRequest,
        change: ReviewChange<'_>,
        before: impl FnOnce(&AtlasStore) -> Result<(), CliError>,
        after: impl FnOnce(&AtlasStore) -> Result<(), CliError>,
    ) -> Result<Receipt<'a>, CliError> {
        let writer = &self.writer;
        let revision = crate::with_source_commit(writer, || {
            before(writer)?;
            let revision = change
                .with_checkout(self.checkout.clone())
                .commit(writer, now()?)?;
            self.admission.verify(writer)?;
            after(writer)?;
            Ok(revision)
        })?;
        Ok(Receipt::new(request, revision))
    }
}

/// Apply the normal agent rendering to an already bounded response.
fn output(cli: &Cli, value: &impl Serialize) -> Result<(), CliError> {
    print_output(cli.format, || encode_agent_payload(value), value)
}

/// Keep input failures private and specific to the command using the shared reader.
fn read_input<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, CliError> {
    memory::read_input(path).map_err(|error| match error {
        CliError::Db(DbError::MemoryContract(_)) => {
            CliError::Service(ReviewError::InvalidRecord.into())
        }
        other => other,
    })
}

/// A pending queue from before the reported changes. Never expose it as a current page.
#[derive(Serialize)]
struct PendingRecovery<'a> {
    /// Saved changes that still need publication.
    refresh_required: &'a runtime::IndexRefreshRequired,
    /// Recovery command for this checkout.
    next: crate::CliNextCall<'a>,
    /// Work already outstanding at the last confirmed publication.
    last_confirmed: ReviewPage,
}

/// Compare two current snapshots without opening a writer or borrowing a sibling decision.
fn pending_worktree(
    cli: &Cli,
    root: &Path,
    alias: &str,
    after: Option<&MemoryKey>,
) -> Result<(), CliError> {
    let binding = runtime::registration::Registration::select(
        &runtime::open_atlas_store_read_only_for_project(&cli.db, root)?,
        &cli.db,
        root,
        alias,
    )?;
    let work = runtime::standalone_index_work_control();
    let stores = runtime::open_federated_atlas_stores_for_project(
        &cli.db,
        root,
        cli.config.as_deref(),
        &[root.to_owned(), binding.path().to_owned()],
        Some(&["main".into(), binding.alias().into()]),
        &work,
    )?;
    let [source, sibling] = stores.as_slice() else {
        return Err(runtime::registration::wrong_checkout());
    };
    binding.verify_pair(source.store(), sibling.store())?;
    let page = projectatlas_service::pending_worktree_reviews(stores, after, now()?, &work)?;
    if binding.verify_route()?.review_revision()? != page.revision {
        return Err(CliError::Service(ReviewError::Stale.into()));
    }
    output(cli, &page)
}

/// Run against only the requested checkout. Reads never initialize, migrate or repair it.
pub(crate) fn run(cli: &Cli, command: &ArchitectureCommand) -> Result<(), CliError> {
    let root = cli.project_root()?;
    if !cli.db.is_file() {
        return Err(runtime::index_init_required(&root, &cli.db));
    }
    let config = cli.config.as_deref();
    let read = || {
        runtime::open_exact_saved_source_matches_index_controlled(
            &cli.db,
            &root,
            config,
            &runtime::standalone_index_work_control(),
        )
    };
    let update = |request: &ReviewRequest, authority| {
        let change = {
            let store = runtime::open_atlas_store_read_only_for_project(&cli.db, &root)?;
            match prepare_review(&store, request, authority, now()?)? {
                ReviewAdmission::Recorded(revision) => {
                    return output(cli, &Receipt::new(request, revision));
                }
                ReviewAdmission::Ready(change) => change,
            }
        };
        let prepared = PreparedReview::prepare(
            &SourceObservationRegistry::default(),
            &absolute_path(&cli.db)?,
            &root,
            config.map(absolute_path).transpose()?.as_deref(),
            request,
            &runtime::standalone_index_work_control(),
        )?;
        output(
            cli,
            &prepared.submit(request, change, |_| Ok(()), |_| Ok(()))?,
        )
    };
    match command {
        ArchitectureCommand::Tasks { input } => {
            let reviewer: Reviewer = read_input(input)?;
            output(
                cli,
                &projectatlas_service::tasks::assignment_tasks(
                    &read()?.store,
                    &reviewer.target,
                    reviewer.assignment_revision,
                )?,
            )
        }
        ArchitectureCommand::Update { input } => {
            let update_input: AgentUpdate = read_input(input)?;
            update(
                &update_input.request,
                ReviewAuthority::Agent(&update_input.reviewer),
            )
        }
        ArchitectureCommand::Confirm { input } => {
            let request = read_input(input)?;
            update(&request, confirm(&root, &request)?)
        }
        ArchitectureCommand::Compact {
            keep_days,
            max_bytes,
            apply,
            preview_token,
        } => {
            let store = if *apply {
                runtime::open_current_store(&cli.db, &root)?
            } else {
                runtime::open_atlas_store_read_only_for_project(&cli.db, &root)?
            };
            output(
                cli,
                &store.compact_review_origins(
                    now()?,
                    *keep_days,
                    *max_bytes,
                    preview_token.as_deref(),
                )?,
            )
        }
        ArchitectureCommand::History {
            subject,
            before,
            at,
            after,
        } => {
            use projectatlas_service::architecture::timeline::{review_model_at, review_timeline};
            let store = runtime::open_atlas_store_read_only_for_project(&cli.db, &root)?;
            if let Some(at) = at {
                let revision = MemoryRevision::try_from(at.clone()).map_err(DbError::from)?;
                let after = after
                    .clone()
                    .map(MemoryRevision::try_from)
                    .transpose()
                    .map_err(DbError::from)?;
                return output(cli, &review_model_at(&store, revision, after)?);
            }
            let before = before
                .clone()
                .map(MemoryRevision::try_from)
                .transpose()
                .map_err(DbError::from)?;
            if let Some(subject) = subject {
                output(cli, &store.review_history(&key(subject)?, before)?)
            } else {
                output(cli, &review_timeline(&store, before)?)
            }
        }
        ArchitectureCommand::Monitor {
            topic,
            impact,
            confidence,
            status,
            subject,
            agent,
            search,
            at,
            after,
        } => {
            let query = serde_json::from_value(
                serde_json::json!({ "topic":topic,"impact":impact,"confidence":confidence,
                "status":status,"subject":subject,"agent":agent,"search":search,"at":at,"after":after }),
            )?;
            output(
                cli,
                &projectatlas_service::architecture::monitor::read_monitor(
                    &read()?.store,
                    now()?,
                    &query,
                )?,
            )
        }
        ArchitectureCommand::Overview { after } => {
            let after = after.as_deref().map(key).transpose()?;
            output(
                cli,
                &review_page(
                    &read()?.store,
                    after.as_ref(),
                    ReviewSelection::Overview,
                    now()?,
                )?,
            )
        }
        ArchitectureCommand::Pending {
            after,
            after_path,
            worktree,
        } => {
            let after = after.as_deref().map(key).transpose()?;
            if let Some(alias) = worktree {
                return pending_worktree(cli, &root, alias, after.as_ref());
            }
            let selection = ReviewSelection::Pending {
                after_path: after_path.as_deref(),
            };
            let (store, refresh) = runtime::open_pending_index(&cli.db, &root, config)?;
            let page = review_page(&store, after.as_ref(), selection, now()?)?;
            match &refresh {
                None => output(cli, &page),
                Some(report) => output(
                    cli,
                    &PendingRecovery {
                        refresh_required: report,
                        next: report.into(),
                        last_confirmed: page,
                    },
                ),
            }
        }
        ArchitectureCommand::Inspect { subject, scope } => {
            let proposal = scope.as_deref().map(read_input).transpose()?;
            output(
                cli,
                &inspect_review(&read()?.store, &key(subject)?, proposal.as_ref(), now()?)?,
            )
        }
    }
}
