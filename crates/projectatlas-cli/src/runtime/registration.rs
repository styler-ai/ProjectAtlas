//! Bind a registered sibling to its Git lifecycle and the two native database files.

use crate::{AtlasStore, CliError, DEFAULT_DB_PATH};
use projectatlas_core::graph::ProjectInstanceId;
use projectatlas_db::{DatabaseFileIdentity, DbError, WorktreeAlias, WorktreeRegistration};
use std::path::{Path, PathBuf};

/// Refuse a changed route without revealing project paths.
pub(crate) fn wrong_checkout() -> CliError {
    CliError::InvalidInput("wrong_checkout".into())
}

/// Retain the control identity to detect retirement and alias reuse.
pub(crate) struct Registration {
    /// Control root that owns the registration.
    root: PathBuf,
    /// Control database for lifecycle verification.
    db: PathBuf,
    /// Native control database selected with this registration.
    identity: DatabaseFileIdentity,
    /// The original control identity.
    project: ProjectInstanceId,
    /// Captured active worktree lifecycle.
    row: WorktreeRegistration,
    /// The sibling's bound project identity.
    pub(crate) target: ProjectInstanceId,
    /// The sibling's native database file at admission.
    pub(crate) file: DatabaseFileIdentity,
}

impl Registration {
    /// Only a live, bound registration can authorize the second read.
    pub(crate) fn select(
        control: &AtlasStore,
        db: &Path,
        root: &Path,
        alias: &str,
    ) -> Result<Self, CliError> {
        let row = control.worktree_registration(&WorktreeAlias::parse(alias)?)?;
        let path = row.last_root_identity.as_path();
        super::require_registered_worktree_lifecycle(&row, path)
            .map_err(|_lifecycle| wrong_checkout())?;
        let database = path.join(DEFAULT_DB_PATH);
        if !database.is_file() {
            return Err(super::federated_worktree_error(
                super::index_init_required(path, &database),
                alias,
            ));
        }
        let project = control.project_instance_id()?.ok_or_else(wrong_checkout)?;
        let target = row
            .project_instance_id
            .filter(|id| *id != project)
            .ok_or_else(wrong_checkout)?;
        let selected = super::open_atlas_store_read_only_for_project(&database, path)
            .map_err(|error| super::federated_worktree_error(error, alias))?;
        if selected.project_instance_id()? != Some(target) {
            return Err(wrong_checkout());
        }
        Ok(Self {
            root: root.into(),
            db: db.into(),
            project,
            target,
            row,
            identity: control
                .session_database_file_identity()
                .ok_or_else(wrong_checkout)?,
            file: selected
                .session_database_file_identity()
                .ok_or_else(wrong_checkout)?,
        })
    }

    /// Canonical native root of the admitted sibling.
    pub(crate) fn path(&self) -> &Path {
        self.row.last_root_identity.as_path()
    }

    /// Original human-facing selector.
    pub(crate) fn alias(&self) -> &str {
        self.row.alias.as_str()
    }

    /// Check the control file and logical project on a fresh open.
    fn verify_control(&self, store: &AtlasStore) -> Result<(), CliError> {
        if !self.identity.matches_store(store) || store.project_instance_id()? != Some(self.project)
        {
            return Err(wrong_checkout());
        }
        Ok(())
    }

    /// Never exchange the admitted target for a different file during a read.
    pub(crate) fn verify_pair(
        &self,
        control: &AtlasStore,
        sibling: &AtlasStore,
    ) -> Result<(), CliError> {
        self.verify_control(control)?;
        if !self.file.matches_store(sibling) || sibling.project_instance_id()? != Some(self.target)
        {
            return Err(wrong_checkout());
        }
        Ok(())
    }

    /// Check identity fields without coupling routing to telemetry revisions.
    fn verify_row(&self, row: &WorktreeRegistration) -> Result<(), CliError> {
        if row.registration_id != self.row.registration_id
            || row.retired_at_epoch.is_some()
            || row.project_instance_id != Some(self.target)
            || row.last_root_identity != self.row.last_root_identity
            || row.git_administrative_identity != self.row.git_administrative_identity
        {
            return Err(wrong_checkout());
        }
        Ok(())
    }

    /// Reopen the catalog so an older reader cannot conceal retirement.
    pub(crate) fn verify_route(&self) -> Result<AtlasStore, CliError> {
        let control = super::open_atlas_store_read_only_for_project(&self.db, &self.root)?;
        self.verify_control(&control)?;
        let row = control
            .worktree_registration(&self.row.alias)
            .map_err(|error| match error {
                DbError::WorktreeRegistrationNotFound { .. } => wrong_checkout(),
                other => CliError::from(other),
            })?;
        self.verify_row(&row)?;
        super::require_registered_worktree_lifecycle(&row, self.path())
            .map_err(|_lifecycle| wrong_checkout())?;
        if !self.file.matches_path(&self.path().join(DEFAULT_DB_PATH)) {
            return Err(wrong_checkout());
        }
        Ok(control)
    }

    /// Hold control writer exclusion only for the final local decision.
    pub(crate) fn with_active<T>(
        &self,
        local: impl FnOnce() -> Result<T, CliError>,
    ) -> Result<T, CliError> {
        let control = super::open_current_store(&self.db, &self.root)?;
        self.verify_control(&control)?;
        control.with_active_worktree_registration(
            self.row.registration_id,
            &self.row.alias,
            |guard| Ok(self.verify_row(guard.registration()).and_then(|()| local())),
        )?
    }
}
