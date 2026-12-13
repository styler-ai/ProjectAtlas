//! Local browser session shared by the graph and architecture views.

mod graph;
mod http;

use crate::{Cli, CliError, open_index_for_current_read};
use projectatlas_core::graph::ProjectInstanceId;
use std::path::PathBuf;

/// Immutable checkout identity captured at session start.
struct Checkout {
    /// Canonical selected checkout.
    root: PathBuf,
    /// Project-local database.
    db: PathBuf,
    /// Selected scan configuration.
    config: Option<PathBuf>,
    /// Durable identity captured on admission.
    project: ProjectInstanceId,
    /// Shared source observation across all requests and tabs for this checkout.
    observations: crate::runtime::SourceObservationRegistry,
}

/// Serve the explicit local selection without retaining a SQLite read transaction.
pub(super) fn serve(cli: &Cli) -> Result<(), CliError> {
    let project = open_index_for_current_read(cli)?
        .project_instance_id()?
        .ok_or_else(|| {
            CliError::InvalidInput("Missing project identity. Run atlas init.".into())
        })?;
    let checkout = Checkout {
        root: cli.project_root()?,
        db: cli.db.clone(),
        config: cli.config.clone(),
        project,
        observations: crate::runtime::SourceObservationRegistry::default(),
    };
    http::serve(&checkout).map_err(|source| CliError::Io {
        path: checkout.root,
        source,
    })
}
