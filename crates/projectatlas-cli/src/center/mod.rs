//! Local browser session shared by the graph and architecture views.

mod architecture;
mod graph;
mod host;
mod http;
mod live;
mod recovery;

pub(crate) use recovery::guide_memory;

use crate::{Cli, CliError, open_index_for_current_read};
use projectatlas_core::graph::ProjectInstanceId;
use std::path::PathBuf;

/// Immutable checkout identity captured at session start.
struct Checkout {
    /// The control atlas and immutable registration captured at admission.
    registration: Option<Registration>,
    /// Private host admissions and explicitly published activity.
    agents: host::Agents,
    /// Direction expires with this session and is never part of a graph snapshot.
    inbox: host::Inbox,
    /// Current mapping shared across tabs.
    live: live::Publication,
    /// Canonical selected checkout.
    root: PathBuf,
    /// Project-local database.
    db: PathBuf,
    /// Selected scan configuration.
    config: Option<PathBuf>,
    /// Retain the native SQLite object even across replacement with a copied database.
    identity: projectatlas_db::DatabaseFileIdentity,
    /// Durable identity captured on admission.
    project: ProjectInstanceId,
    /// Shared source observation across all requests and tabs for this checkout.
    observations: crate::runtime::SourceObservationRegistry,
}

/// Retain the control identity to detect retirement and alias reuse.
struct Registration {
    /// Control root that owns the registration.
    root: PathBuf,
    /// Control database for lifecycle verification.
    db: PathBuf,
    /// Native control database selected with this registration.
    identity: projectatlas_db::DatabaseFileIdentity,
    /// The original control identity.
    project: ProjectInstanceId,
    /// Captured active worktree lifecycle.
    row: projectatlas_db::WorktreeRegistration,
}

/// Refuse a changed route without revealing project paths.
fn wrong_checkout() -> CliError {
    CliError::InvalidInput("wrong_checkout".into())
}

impl Checkout {
    /// Revalidate the selected control, registration and Git worktree lifecycle.
    fn verify_route(&self) -> Result<(), CliError> {
        if let Some(binding) = &self.registration {
            let store = crate::open_atlas_store_read_only_for_project(&binding.db, &binding.root)?;
            let row =
                store
                    .worktree_registration(&binding.row.alias)
                    .map_err(|error| match error {
                        projectatlas_db::DbError::WorktreeRegistrationNotFound { .. } => {
                            wrong_checkout()
                        }
                        other => CliError::from(other),
                    })?;
            if !binding.identity.matches_store(&store)
                || store.project_instance_id()? != Some(binding.project)
                || row.registration_id != binding.row.registration_id
                || row.retired_at_epoch.is_some()
                || row.project_instance_id != Some(self.project)
                || row.last_root_identity.as_path() != self.root
                || row.git_administrative_identity != binding.row.git_administrative_identity
            {
                return Err(wrong_checkout());
            }
            crate::runtime::require_registered_worktree_lifecycle(&row, &self.root)
                .map_err(|_lifecycle| wrong_checkout())?;
        }
        Ok(())
    }

    /// Check both the logical project and actual opened SQLite object.
    fn verify_store(&self, store: &crate::AtlasStore) -> Result<(), CliError> {
        if store.project_instance_id()? != Some(self.project)
            || !self.identity.matches_path(&self.db)
            || !self.identity.matches_store(store)
        {
            return Err(wrong_checkout());
        }
        Ok(())
    }

    /// Open a read snapshot only if the checkout still owns the admitted atlas.
    fn store(&self) -> Result<crate::AtlasStore, CliError> {
        self.verify_route()?;
        let store = crate::open_atlas_store_read_only_for_project(&self.db, &self.root)?;
        self.verify_store(&store)?;
        Ok(store)
    }

    /// Hold control writer exclusion only for the final local decision.
    fn with_registration<T>(
        &self,
        local: impl FnOnce() -> Result<T, CliError>,
    ) -> Result<T, CliError> {
        if let Some(binding) = &self.registration {
            let control =
                crate::runtime::open_existing_atlas_store_for_project(&binding.db, &binding.root)?;
            if !binding.identity.matches_store(&control)
                || control.project_instance_id()? != Some(binding.project)
            {
                return Err(wrong_checkout());
            }
            control.with_active_worktree_registration(
                binding.row.registration_id,
                &binding.row.alias,
                |guard| {
                    let row = guard.registration();
                    if row.project_instance_id != Some(self.project)
                        || row.last_root_identity.as_path() != self.root
                        || row.git_administrative_identity
                            != binding.row.git_administrative_identity
                    {
                        return Ok(Err(wrong_checkout()));
                    }
                    Ok(local())
                },
            )?
        } else {
            local()
        }
    }

    /// Present the same short selector as the control atlas.
    fn alias(&self) -> &str {
        self.registration
            .as_ref()
            .map_or("main", |r| r.row.alias.as_str())
    }
}

/// Admit only the current checkout and explicitly selected registered siblings.
pub(super) fn serve(
    cli: &Cli,
    graph_only: bool,
    aliases: &[String],
    host_stdin: bool,
) -> Result<(), CliError> {
    if aliases.len() > 3 {
        return Err(CliError::InvalidInput(
            "Select at most three registered siblings".into(),
        ));
    }
    let control = open_index_for_current_read(cli)?;
    let project = control.project_instance_id()?.ok_or_else(wrong_checkout)?;
    let root = cli.project_root()?;
    let mut checkouts = vec![Checkout {
        root: root.clone(),
        identity: control
            .session_database_file_identity()
            .ok_or_else(wrong_checkout)?,
        db: cli.db.clone(),
        config: cli.config.clone(),
        project,
        observations: crate::SourceObservationRegistry::default(),
        registration: None,
        agents: host::Agents::default(),
        inbox: host::Inbox::default(),
        live: live::Publication::default(),
    }];
    for alias in aliases {
        let row = control.worktree_registration(&projectatlas_db::WorktreeAlias::parse(alias)?)?;
        let child_root = row.last_root_identity.as_path().to_path_buf();
        let db = child_root.join(crate::DEFAULT_DB_PATH);
        crate::runtime::require_registered_worktree_lifecycle(&row, &child_root)?;
        let selected = crate::open_atlas_store_read_only_for_project(&db, &child_root)?;
        let child = Checkout {
            db,
            identity: selected
                .session_database_file_identity()
                .ok_or_else(wrong_checkout)?,
            root: child_root,
            config: None,
            project: row.project_instance_id.ok_or_else(wrong_checkout)?,
            observations: crate::SourceObservationRegistry::default(),
            registration: Some(Registration {
                root: root.clone(),
                identity: control
                    .session_database_file_identity()
                    .ok_or_else(wrong_checkout)?,
                db: cli.db.clone(),
                project,
                row,
            }),
            agents: host::Agents::default(),
            inbox: host::Inbox::default(),
            live: live::Publication::default(),
        };
        if checkouts.iter().any(|c| c.project == child.project) {
            return Err(wrong_checkout());
        }
        drop(child.store()?);
        checkouts.push(child);
    }
    drop(control);
    http::serve(&checkouts, graph_only, host_stdin)
        .map_err(|source| CliError::Io { path: root, source })
}
