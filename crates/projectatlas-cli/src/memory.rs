//! CLI and MCP adapters for worktree-local Memory Atlas operations.

use crate::{Cli, CliError, OutputFormat, atlas_map, runtime};
use clap::Subcommand;
use projectatlas_core::graph::ProjectInstanceId;
use projectatlas_core::memory::{
    MAX_MEMORY_REQUEST_BYTES, MemoryBudgetLimits, MemoryContractError, MemoryRead, MemoryReadMode,
    MemoryReadScope, MemoryRecoveryPage, MemoryUpdate, MemoryUpdateOutcome, decode_memory_request,
};
use projectatlas_db::{AtlasStore, DbError, MemoryWriteAuthority};
use projectatlas_service::memory::{
    MemoryOutput, MemoryReadAuthority, MemorySourceState, recover_memory,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

// Shared public memory operations for one exact selected checkout.
#[cfg_attr(
    not(test),
    expect(
        clippy::missing_docs_in_private_items,
        reason = "Clap preserves the owning command's help description when the shared subcommands have no container rustdoc"
    )
)]
#[derive(Debug, Subcommand)]
#[command(defer = true)]
pub(crate) enum MemoryCommand {
    /// Read project guidance, an exact admitted agent lane, or a published projection.
    Read {
        /// JSON Memory Atlas read input. Pass `-` for stdin, or omit for shared recovery.
        #[arg(long)]
        input: Option<PathBuf>,
        /// Verify a structural generation for source-reference navigation.
        #[arg(long)]
        source: bool,
    },
    /// Report capability, revisions and pressure without returning authored content.
    Status,
    /// Recompute and verify authored memory accounting without reading record text.
    Validate,
    /// Preview or explicitly apply deterministic eligible retention cleanup.
    Compact {
        /// Apply the exact plan returned by a recent preview.
        #[arg(long, requires = "preview_token")]
        apply: bool,
        /// Opaque token from the preview.
        #[arg(long, requires = "apply")]
        preview_token: Option<String>,
    },
    /// Submit one exact revision-conditional authored-memory change.
    Update {
        /// Explicit JSON request file. Pass `-` for stdin.
        #[arg(long)]
        input: PathBuf,
        /// Suppress success output for a background-maintenance no-op.
        #[arg(long)]
        quiet: bool,
    },
}

/// Remove the unreleased authored tables from a test fixture prepared as an older schema.
#[cfg(test)]
pub(crate) fn drop_fixture_schema(connection: &rusqlite::Connection) -> rusqlite::Result<()> {
    connection.execute_batch(
        "DROP TABLE IF EXISTS memory_atlas_handoffs;
         DROP TABLE IF EXISTS memory_atlas_checkpoints;
         DROP TABLE IF EXISTS memory_atlas_assignments;
         DROP TABLE IF EXISTS memory_atlas_facts;
         DROP TABLE IF EXISTS memory_atlas_state;",
    )
}

/// Capability and accounting that can be included in ordinary settings without private content.
#[derive(Debug, Serialize)]
pub(crate) struct MemorySettings {
    /// Initialised Memory Atlas capability is available in this exact checkout.
    pub(crate) available: bool,
    /// Effective validated worktree-local budgets.
    pub(crate) limits: MemoryBudgetLimits,
    /// Shared project context stamp, if admitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) shared_revision: Option<projectatlas_core::memory::MemoryRevision>,
    /// Database-wide authored change sequence, if admitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) sequence: Option<projectatlas_core::memory::MemoryRevision>,
    /// Content-free retained capacity status, if admitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) pressure: Option<projectatlas_core::memory::MemoryPressure>,
}

impl MemorySettings {
    /// Form a settings projection without fetching or serializing authored data.
    pub(crate) fn from_state(
        limits: MemoryBudgetLimits,
        state: Option<projectatlas_db::MemoryStoreState>,
    ) -> Self {
        Self {
            available: state.is_some(),
            limits,
            shared_revision: state.map(|value| value.shared_revision),
            sequence: state.map(|value| value.sequence),
            pressure: state.map(|value| limits.pressure(value.usage)),
        }
    }
}

/// Execute the selected memory operation using the ordinary CLI root authority.
pub(crate) fn run(cli: &Cli, command: &MemoryCommand) -> Result<(), CliError> {
    let root = cli.project_root()?;
    let target = MemoryTarget::new(&cli.db, cli.config.as_deref(), &root, None);
    let output = output_for(cli.format);
    match command {
        MemoryCommand::Read { input, source } => {
            let mut request = input.as_deref().map_or_else(
                || Ok(default_request(MemoryReadScope::SharedContext)),
                read_input::<MemoryRead>,
            )?;
            request.source |= *source;
            let result = target.read(&request, output)?;
            print_line(&output.render(&result)?)?;
        }
        MemoryCommand::Status => {
            let result = target.read(&default_request(MemoryReadScope::Status), output)?;
            print_line(&output.render(&result)?)?;
        }
        MemoryCommand::Validate => {
            let report = target
                .open_read()?
                .validate_memory_storage(target.limits()?)?;
            print_serialized(output, &report)?;
        }
        MemoryCommand::Compact {
            apply,
            preview_token,
        } => {
            let limits = target.limits()?;
            let time = now()?;
            let report = if *apply {
                let token = preview_token
                    .as_deref()
                    .ok_or_else(|| DbError::from(MemoryContractError::InvalidRequest))?;
                target
                    .open_write()?
                    .apply_memory_cleanup(limits, time, token)?
            } else {
                target.open_read()?.preview_memory_cleanup(limits, time)?
            };
            print_serialized(output, &report)?;
        }
        MemoryCommand::Update { input, quiet } => {
            let result = target.update(read_input(input)?)?;
            if !*quiet || !matches!(result, MemoryUpdateOutcome::Unchanged { .. }) {
                print_serialized(output, &result)?;
            }
        }
    }
    Ok(())
}

/// Stable request defaults shared with optional session recovery.
pub(crate) const fn default_request(scope: MemoryReadScope) -> MemoryRead {
    MemoryRead {
        scope,
        mode: MemoryReadMode::Recover,
        identity: None,
        kind: None,
        initiative: None,
        query: None,
        limit: None,
        cursor: None,
        source: false,
    }
}

/// Shared explicit target selected by the normal CLI or MCP root resolver.
pub(crate) struct MemoryTarget<'target> {
    /// Exact database cohort selector.
    db: &'target Path,
    /// Exactly selected project configuration.
    config: Option<&'target Path>,
    /// Canonical repository root admitted by the outer adapter.
    root: &'target Path,
    /// Captured registry identity for a routed alias.
    expected: Option<ProjectInstanceId>,
}

impl<'target> MemoryTarget<'target> {
    /// Carry exact root and alias evidence already admitted by the caller.
    pub(crate) const fn new(
        db: &'target Path,
        config: Option<&'target Path>,
        root: &'target Path,
        expected: Option<ProjectInstanceId>,
    ) -> Self {
        Self {
            db,
            config,
            root,
            expected,
        }
    }

    /// Run one bounded read without refreshing source, mutating telemetry, or making a database.
    pub(crate) fn read(
        &self,
        request: &MemoryRead,
        output: MemoryOutput,
    ) -> Result<MemoryRecoveryPage, CliError> {
        let limits = self.limits()?;
        if request.source {
            let control = runtime::standalone_index_work_control();
            match runtime::open_exact_saved_source_matches_index_controlled(
                self.db,
                self.root,
                self.config,
                &control,
            ) {
                Ok(exact) => {
                    self.verify_store(&exact.store)?;
                    let source = exact
                        .store
                        .index_publication()?
                        .map_or(MemorySourceState::RefreshRequired, |entry| {
                            MemorySourceState::Fresh(entry.generation)
                        });
                    let mut page = recover_memory(
                        &exact.store,
                        request,
                        &MemoryReadAuthority::LocalOperator,
                        limits,
                        source,
                        output,
                        now()?,
                    )?;
                    match crate::center::guide_memory(
                        &exact.store,
                        &control,
                        &mut page,
                        limits.recovery_bytes,
                        output,
                    ) {
                        Ok(()) => return Ok(page),
                        // A save raced the catalog read. Never retain the old binding.
                        Err(CliError::RefreshRequired(_)) => {}
                        Err(error) => return Err(error),
                    }
                }
                Err(CliError::RefreshRequired(_) | CliError::VerificationIncomplete(_)) => {}
                Err(error) => return Err(error),
            }
        }
        let store = self.open_read()?;
        Ok(recover_memory(
            &store,
            request,
            &MemoryReadAuthority::LocalOperator,
            limits,
            if request.source {
                MemorySourceState::RefreshRequired
            } else {
                MemorySourceState::Unverified
            },
            output,
            now()?,
        )?)
    }

    /// Apply one already decoded operation under the explicit trusted local write boundary.
    pub(crate) fn update(&self, request: MemoryUpdate) -> Result<MemoryUpdateOutcome, CliError> {
        let limits = self.limits()?;
        let store = self.open_write()?;
        Ok(store.apply_memory_update(
            request,
            &MemoryWriteAuthority::LocalOperator,
            limits,
            now()?,
        )?)
    }

    /// Admit writable access without implicit migration, initialization, or rebinding.
    fn open_write(&self) -> Result<AtlasStore, CliError> {
        let observed = self.open_read()?.memory_store_state()?.project_instance;
        let admission = runtime::preflight_managed_database(self.db, self.root)?;
        let path = runtime::admitted_database_path(self.db, admission.as_ref());
        let store = AtlasStore::open_current_for_memory(path, self.root)
            .map_err(runtime::project_store_error)?;
        if store.project_instance_id()? != Some(observed) {
            return Err(DbError::from(MemoryContractError::ScopeNotAdmitted).into());
        }
        Ok(store)
    }

    /// Load the exact selected checkout's bounded configuration.
    fn limits(&self) -> Result<MemoryBudgetLimits, CliError> {
        self.config
            .map_or_else(
                || atlas_map::load_atlas_config_for_root(self.root),
                |path| atlas_map::load_atlas_config(Some(path)),
            )
            .map(|config| config.memory_atlas)
            .map_err(CliError::from)
    }

    /// Open a non-mutating root-bound store for the selected project.
    fn open_read(&self) -> Result<AtlasStore, CliError> {
        let store = runtime::open_atlas_store_read_only_for_project(self.db, self.root)?;
        self.verify_store(&store)?;
        Ok(store)
    }

    /// A reused alias must not select a replacement database.
    fn verify_store(&self, store: &AtlasStore) -> Result<(), CliError> {
        if let Some(expected) = self.expected
            && store.project_instance_id()? != Some(expected)
        {
            return Err(DbError::from(MemoryContractError::ScopeNotAdmitted).into());
        }
        Ok(())
    }
}

/// MCP already owns the parsed value. Bound the encoded copy before decoding it.
#[derive(Default)]
struct MemoryRequestBytes(Vec<u8>);

impl Write for MemoryRequestBytes {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_MEMORY_REQUEST_BYTES - self.0.len() {
            return Err(io::Error::from(io::ErrorKind::FileTooLarge));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Parse a JSON value from the host adapter with content-free input errors.
pub(crate) fn decode_value<T: DeserializeOwned>(input: &serde_json::Value) -> Result<T, CliError> {
    let mut content = MemoryRequestBytes::default();
    serde_json::to_writer(&mut content, input)
        .map_err(|_private_wire| DbError::from(MemoryContractError::InvalidRequest))?;
    Ok(decode_memory_request(&content.0).map_err(DbError::from)?)
}

/// Read at most one bounded input from trusted operator stdin or an explicit file.
fn read_input<T: DeserializeOwned>(path: &Path) -> Result<T, CliError> {
    let mut buffer = Vec::new();
    let limit = MAX_MEMORY_REQUEST_BYTES as u64 + 1;
    let read = if path == Path::new("-") {
        io::stdin().lock().take(limit).read_to_end(&mut buffer)
    } else {
        std::fs::File::open(path).and_then(|file| file.take(limit).read_to_end(&mut buffer))
    };
    read.map_err(|source| CliError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(decode_memory_request(&buffer).map_err(DbError::from)?)
}

/// Match the shared byte-budget renderer to this exact public CLI format.
const fn output_for(format: OutputFormat) -> MemoryOutput {
    match format {
        OutputFormat::Json => MemoryOutput::Json,
        OutputFormat::Toon => MemoryOutput::Toon,
    }
}

/// Write the already bounded response with the ordinary terminal line delimiter.
fn print_line(content: &str) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{content}")
}

/// Render content-free administrative responses with the selected public format.
fn print_serialized(output: MemoryOutput, result: &impl Serialize) -> Result<(), CliError> {
    let content = match output {
        MemoryOutput::Json => serde_json::to_string(result)?,
        MemoryOutput::Toon => projectatlas_core::toon::encode_agent_payload(result),
    };
    Ok(print_line(&content)?)
}

/// Capture one wall-clock instant for a scoped read or atomic write.
fn now() -> Result<u64, CliError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .map_err(|_time_error| DbError::from(MemoryContractError::InvalidLifecycle).into())
}

#[cfg(test)]
mod tests {
    use super::{MAX_MEMORY_REQUEST_BYTES, MemoryRequestBytes};
    use serde_json::Value;

    #[test]
    fn memory_mcp_encoding_stops_at_the_exact_request_limit() {
        let exact = Value::String("x".repeat(MAX_MEMORY_REQUEST_BYTES - 2));
        let oversized = Value::String("x".repeat(MAX_MEMORY_REQUEST_BYTES - 1));
        let mut accepted = MemoryRequestBytes::default();
        assert!(serde_json::to_writer(&mut accepted, &exact).is_ok());
        assert_eq!(accepted.0.len(), MAX_MEMORY_REQUEST_BYTES);
        let mut rejected = MemoryRequestBytes::default();
        assert!(serde_json::to_writer(&mut rejected, &oversized).is_err());
        assert!(rejected.0.len() <= MAX_MEMORY_REQUEST_BYTES);
    }
}
