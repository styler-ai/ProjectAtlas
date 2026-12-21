//! Local browser session shared by the graph and architecture views.

mod appearance;
mod architecture;
mod graph;
mod host;
mod http;
mod live;
pub(super) mod paired;
mod recovery;
mod tracker;

pub(super) use paired::CenterCommand;
pub(crate) use recovery::guide_memory;

use crate::runtime::registration::{Registration, wrong_checkout};
use crate::{Cli, CliError, open_index_for_current_read};
use projectatlas_core::graph::ProjectInstanceId;
use std::path::PathBuf;

/// Maximum simultaneous assignment rows in each checkout publication.
const ASSIGNMENT_LIMIT: u32 = 32;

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

impl Checkout {
    /// Revalidate the selected control, registration and Git worktree lifecycle.
    fn verify_route(&self) -> Result<(), CliError> {
        if let Some(binding) = &self.registration {
            binding.verify_route()?;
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
        match &self.registration {
            Some(binding) => binding.with_active(local),
            None => local(),
        }
    }

    /// Present the same short selector as the control atlas.
    fn alias(&self) -> &str {
        self.registration
            .as_ref()
            .map_or("main", Registration::alias)
    }

    /// A local display label only. Never expose the parent path or infer a Git branch.
    fn name(&self) -> Option<&str> {
        self.root.file_name()?.to_str().filter(|name| {
            !name.trim().is_empty()
                && !name.chars().any(|c| {
                    c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                })
        })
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
        let binding = Registration::select(&control, &cli.db, &root, alias)?;
        let child = Checkout {
            db: binding.path().join(crate::DEFAULT_DB_PATH),
            identity: binding.file.clone(),
            root: binding.path().to_owned(),
            config: None,
            project: binding.target,
            observations: crate::SourceObservationRegistry::default(),
            registration: Some(binding),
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
    let initial = appearance::initial_theme(control.initial_schema_version()?);
    drop(control);
    http::serve(&checkouts, graph_only, host_stdin, initial)
        .map_err(|source| CliError::Io { path: root, source })
}
