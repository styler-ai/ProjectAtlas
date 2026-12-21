//! Purpose: Coordinate shared `ProjectAtlas` CLI and MCP runtime workflows.
//! Shared runtime orchestration for the `ProjectAtlas` CLI and MCP adapters.

mod graph_projection;
mod index_budget;
mod module_resolution;
#[cfg(feature = "optional-parser-supervisor")]
mod optional_parser_runtime;
mod policy_watch;
pub(crate) mod registration;
mod source_observation;

#[cfg(test)]
pub(crate) use source_observation::VerifiedReadWork;
#[cfg(test)]
use source_observation::read_timing::Stage as ReadStage;

pub(crate) use source_observation::{
    SourceObservationRegistry, SourceReadAdmission, VerifiedMutationAdmission, VerifiedReadOutcome,
    VerifiedReadStamp,
};

use crate::atlas_map::{
    self, init_project_with_config, load_atlas_config, load_atlas_config_for_root,
    load_atlas_config_from_text,
};
use crate::structural::{
    document_summary_from_facts, is_scanner_fallback_summary, is_structural_summary_candidate,
    markdown_summary_from_facts, structural_summary_for_path,
};
use crate::{
    CliError, OutputFormat, WATCH_MODE_NOTIFY, WATCH_MODE_ONCE, WATCH_MODE_POLLING, truthy_env,
};
use blake3::Hasher;
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
#[cfg(feature = "optional-parser-supervisor")]
use projectatlas_cli::optional_parser_lifecycle::{
    OPTIONAL_PARSER_PACK_SELECTION_POLICY_PATH, OptionalParserPackLifecycle,
    OptionalParserPackLifecycleReport, OptionalParserPackProjectSelection,
};
use projectatlas_core::graph::{ExtendedRelationKind, GraphRelationKind, ProjectInstanceId};
use projectatlas_core::health::{
    CATEGORY_DUPLICATE_PURPOSE, CATEGORY_MISSING_PURPOSE, CATEGORY_PURPOSE_AGENT_REVIEW_REQUIRED,
    CATEGORY_REPEATED_TEMPORARY_FOLDER, CATEGORY_STALE_PURPOSE, CATEGORY_SUGGESTED_PURPOSE_REVIEW,
    HealthFinding, Severity,
};
use projectatlas_core::language::{
    ACCEPTED_LANGUAGE_CAPABILITY_SET_VERSION, ContentClassification, ContentSelection,
    LANGUAGE_CAPABILITY_REGISTRY_VERSION, LanguageRegistryReport, SymbolParserOwner,
    accepted_language_capability_digest, content_classification, detect_language_for_path,
    language_capability, language_registry_digest, language_registry_report,
    normalized_language_extension,
};
#[cfg(all(test, feature = "optional-parser-supervisor"))]
use projectatlas_core::optional_parser_pack::OPTIONAL_PARSER_PACK_PROJECTATLAS_VERSION;
use projectatlas_core::outline::estimate_tokens;
use projectatlas_core::relation_capabilities::{
    RelationFamilyInventoryReport, relation_family_inventory_report,
};
use projectatlas_core::symbols::{
    ParserKind, RelationKind, SourceParseMetadata, SymbolGraph, SymbolKind,
};
use projectatlas_core::telemetry::{
    TOKEN_BASELINE_DIRECTORY_WALK, TOKEN_BASELINE_SELECTED_CANDIDATES,
    TOKEN_BUCKET_NAVIGATION_AVOIDANCE, TOKEN_CONFIDENCE_INFERRED, TOKEN_CONFIDENCE_POLICY_ESTIMATE,
    UsageInstanceId, UsageInstanceOwner, usage_from_estimates_with_context, usage_from_text,
};
use projectatlas_core::toon::{encode_agent_payload, render_ranked_node_rows, render_symbol_rows};
use projectatlas_core::{
    CanonicalProjectRoot, IndexCancellation, IndexGeneration, IndexWorkControl, IndexWorkFailure,
    IndexWorkResource, IndexWorkStage, Node, NodeKind, Overview, PurposeSource, PurposeStatus,
    normalize_native_path_display, normalize_native_path_display_str, normalize_repo_path,
    purpose_review_signal, repo_path_to_native, validated_repo_file_key, validated_repo_node_key,
};
use projectatlas_db::{
    AtlasStore, ClassifiedSymbol, DatabasePublicationContractState, DatabasePublicationReport,
    DatabaseSchemaCompatibility, DatabaseSettingsReport, DbResult, FileContentClassification,
    HealthFindingsPage, HealthQuery, HealthScope, IndexPublication, IndexPublicationGuard,
    IndexPublicationState, IndexedFileText, MAX_FILE_CONTENT_CLASSIFICATION_PATHS,
    MAX_PURPOSE_CURATION_BATCH_ROWS, PurposeConditionalApplyRequest, PurposeConditionalApplyState,
    TelemetryRetentionState, WorktreeRegistration, WorktreeUsageSnapshot, database_settings_report,
    preflight_project_binding_read_only, read_legacy_project_root_candidate_read_only,
    read_project_root_identity_read_only, validate_database_location,
};
use projectatlas_fs::worktree::{
    GitManagerSourceSelection, GitRepositorySelection, GitWorktreeState, RepositoryStructure,
    git_administrative_identity, git_worktree_lifecycle_matches,
};
use projectatlas_fs::{
    FsError, RootScanPolicy, ScanLimits, ScanOptions, scan_path_with_policy_controlled, scan_repo,
    scan_repo_controlled, scan_repo_controlled_with_policy_evidence,
};
use projectatlas_service::{
    ClassifiedRankedNode, CoverageDiscoveryReport, FederatedInputWork, FederatedStore,
    FilePathMatcher, MAX_FEDERATED_DATABASE_BYTES, MAX_FEDERATED_INPUT_BYTES, NextStepReport,
    TokenReport, TokenReportRequest,
    build_next_report_with_selection as build_next_report_with_selection_service,
    load_agent_efficiency_comparison,
    load_classified_ranked_file_nodes_with_reasons as load_classified_ranked_file_nodes_with_reasons_service,
    load_ranked_file_nodes_with_reasons, load_ranked_folder_nodes_with_reasons,
    validate_federated_root_count,
};
use projectatlas_symbols::{
    DocumentExtractionError, MAX_DOCUMENT_COMPRESSED_BYTES, MarkdownFacts, SourceSemanticFacts,
    document_format_for_path, extract_document_symbol_facts_controlled,
    extract_document_text_controlled, extract_markdown_facts_controlled,
    extract_symbol_graph_with_semantics_controlled, semantic_resolution_contract_digest,
};
use rayon::ThreadPoolBuilder;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, TrySendError};
use std::thread;
use std::time::{Duration, Instant};

/// Maximum file size parsed for symbols by default.
pub(crate) const MAX_SYMBOL_FILE_BYTES: u64 = 2_000_000;
/// Default health rows returned when the caller does not request a page size.
pub(crate) const DEFAULT_HEALTH_LIMIT: usize = 50;
/// Maximum health rows returned in one payload.
pub(crate) const MAX_HEALTH_LIMIT: usize = 200;
/// Maximum JSON bytes read for one CLI purpose-review batch.
pub(crate) const MAX_PURPOSE_REVIEW_INPUT_FILE_BYTES: u64 = 2 * 1_024 * 1_024;
/// Stable serialized recommendation for host-owned purpose curator selection.
pub(crate) const PURPOSE_CURATOR_RECOMMENDED_REASONING: &str = "lowest_reliable_host_supported";
/// Default whole-operation deadline when no narrower parser limit is supplied.
const MAX_INDEX_WORK_TIMEOUT: Duration = Duration::from_mins(30);
/// Maximum UTF-8 source bytes retained while one publication is staged.
const MAX_STAGED_TEXT_BYTES: u64 = 512 * 1024 * 1024;
/// Maximum aggregate retained string bytes across one in-memory publication batch.
const MAX_PUBLICATION_STAGING_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Maximum scan-node mutations applied between publication cancellation checks.
const PUBLICATION_NODE_BATCH_SIZE: usize = 1_024;
/// Maximum deleted repository paths applied between publication cancellation checks.
const PUBLICATION_PATH_BATCH_SIZE: usize = 128;
/// Maximum persisted source texts applied between publication cancellation checks.
const PUBLICATION_TEXT_BATCH_SIZE: usize = 32;
/// Maximum symbol parse results retained before sequential persistence.
#[cfg(not(feature = "optional-parser-supervisor"))]
const SYMBOL_PARSE_BATCH_SIZE: usize = 64;
/// Maximum symbol candidates accepted by one publication.
const MAX_SYMBOL_PARSE_JOBS: usize = 100_000;
/// Maximum event paths accepted by one incremental watcher publication.
const MAX_INCREMENTAL_CHANGED_PATHS: usize = 100_000;
/// Maximum source bytes accepted by one incremental watcher publication.
const MAX_INCREMENTAL_SOURCE_BYTES: u64 = 1024 * 1024 * 1024;
/// Maximum native watcher events buffered before continuity becomes uncertain.
const WATCH_EVENT_QUEUE_CAPACITY: usize = 1_024;
/// Maximum indexing workers regardless of a larger caller request.
pub(crate) const INDEX_WORKER_SAFE_CEILING: usize = 32;
/// Chunk size used by cancellation-aware bounded source reads.
const CONTROLLED_SOURCE_READ_BUFFER_BYTES: usize = 8_192;
/// Maximum aggregate authored-purpose bytes inspected by one publication.
const MAX_PURPOSE_IMPORT_BYTES: u64 = 512 * 1_024 * 1_024;
/// Maximum complete config, map, or non-source purpose input size.
const MAX_PURPOSE_INPUT_FILE_BYTES: u64 = 16 * 1_024 * 1_024;
/// Maximum bytes in one repository path supplied to purpose review.
const MAX_PURPOSE_REVIEW_PATH_BYTES: usize = 4 * 1_024;
/// Maximum bytes in one non-path purpose-review string field.
const MAX_PURPOSE_REVIEW_FIELD_BYTES: usize = 64 * 1_024;
/// Purpose-review report field name for an item error.
const PURPOSE_REVIEW_REPORT_ERROR_FIELD: &str = "error";
/// Maximum aggregate string bytes admitted to one purpose-review batch.
const MAX_PURPOSE_REVIEW_INPUT_BYTES: usize = 512 * 1_024;
/// Maximum retained item/output bytes for one purpose-review report.
const MAX_PURPOSE_REVIEW_REPORT_BYTES: usize = 4 * 1_024 * 1_024;
/// Maximum source prefix inspected for a legacy purpose header.
const MAX_PURPOSE_HEADER_BYTES: u64 = 256 * 1_024;
/// Maximum normalized legacy purpose rows admitted by one publication.
const MAX_PURPOSE_IMPORT_RECORDS: u64 = 1_000_000;

/// Built-in purposes for reserved project-local `ProjectAtlas` metadata inputs.
const BUILTIN_PROJECTATLAS_PURPOSES: &[(&str, &str)] = &[
    (
        ".projectatlas",
        "Store project-local ProjectAtlas metadata, configuration, and runtime state.",
    ),
    (
        ".projectatlas/config.toml",
        "Configure project-local ProjectAtlas scan, lint, purpose, and output policy.",
    ),
    (
        ".projectatlas/projectatlas-nonsource-files.toon",
        "Declare project-local non-source file purposes for ProjectAtlas map compatibility.",
    ),
    (
        ".projectatlas/projectatlas-purpose-review.json",
        "Replay agent-reviewed ProjectAtlas purpose records into the local SQLite index.",
    ),
];
/// Core project-local files whose edits can change source-selection policy.
const CORE_INDEX_POLICY_PATHS: &[&str] = &[".projectatlas/config.toml", "projectatlas.toml"];

/// Resolved scan runtime policy shared by CLI and MCP adapters.
pub(crate) struct ScanRuntimePlan {
    /// Canonical project root.
    pub(crate) root: PathBuf,
    /// Optional `ProjectAtlas` config discovered for the root.
    pub(crate) config: Option<atlas_map::AtlasMapConfig>,
    /// Exact config file selected for this plan, if one exists.
    selected_config_path: Option<PathBuf>,
    /// Explicit config selector supplied by the caller, if any.
    config_path_override: Option<PathBuf>,
    /// Filesystem scanner options derived from config.
    pub(crate) scan_options: ScanOptions,
    /// `SQLite` text-index options derived from config and command override.
    pub(crate) text_options: TextIndexOptions,
    /// Explicit text-index limit supplied by the caller, if any.
    text_index_max_bytes_override: Option<u64>,
    /// Content-free optional parser selection bound into derived publication identity.
    #[cfg(feature = "optional-parser-supervisor")]
    optional_parser_selection: OptionalParserPackProjectSelection,
}

/// Deterministic purpose-import rows and the inputs that produced them.
struct PurposeImportSnapshot {
    /// Normalized purpose records staged by a full scan.
    records: Vec<atlas_map::ImportedPurposeRecord>,
    /// Digest of selected configuration, external inputs, and normalized rows.
    fingerprint: String,
}

/// Hard authored-purpose input limits for one publication attempt.
#[derive(Clone, Copy)]
struct PurposeImportLimits {
    /// Aggregate bytes read across all purpose inputs.
    total_bytes: u64,
    /// Maximum bytes in a complete config, map, or non-source input.
    complete_file_bytes: u64,
    /// Maximum prefix bytes inspected from one source file.
    header_bytes: u64,
    /// Maximum normalized records admitted after parsing.
    records: u64,
}

impl Default for PurposeImportLimits {
    fn default() -> Self {
        Self {
            total_bytes: MAX_PURPOSE_IMPORT_BYTES,
            complete_file_bytes: MAX_PURPOSE_INPUT_FILE_BYTES,
            header_bytes: MAX_PURPOSE_HEADER_BYTES,
            records: MAX_PURPOSE_IMPORT_RECORDS,
        }
    }
}

/// Operation-owned reader for authored purpose and publication inputs.
struct PurposeInputReader<'a> {
    /// Shared cancellation and deadline boundary for the publication.
    control: &'a IndexWorkControl,
    /// Byte and record limits for authored purpose inputs.
    limits: PurposeImportLimits,
    /// Inputs that must be consumed completely rather than as header prefixes.
    complete_paths: BTreeSet<PathBuf>,
    /// Configured legacy folder-purpose filename.
    purpose_filename: String,
    /// Exact digests retained only for complete publication-contract inputs.
    complete_digests: BTreeMap<PathBuf, String>,
}

/// Maximum changed paths included in a freshness failure payload.
const INDEX_FRESHNESS_SAMPLE_LIMIT: usize = 8;
/// Maximum affected paths a normal read may reconcile before answering.
const NORMAL_READ_REFRESH_MAX_PATHS: usize = 64;
/// Maximum current source bytes a normal read may reconcile before answering.
const NORMAL_READ_REFRESH_MAX_BYTES: u64 = 8 * 1024 * 1024;
/// Maximum current source bytes one navigation read may allocate and inspect.
const MAX_INDEXED_NAVIGATION_SOURCE_BYTES: u64 = 16 * 1024 * 1024;
/// Explicit version of the built-in derived-index projection contract.
const INDEX_DERIVATION_CONTRACT_VERSION: &str = "31";

/// Closed state returned when an index-backed read cannot proceed safely.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum IndexReadStatus {
    /// The selected project has not been initialized.
    InitRequired,
    /// A bare/common Git directory was selected instead of a source worktree.
    WorktreeRequired,
    /// Current saved local source differs from the durable index.
    RefreshRequired,
    /// Current saved local source could not be inspected completely.
    VerificationIncomplete,
    /// The opened index belongs to a different project root.
    ProjectMismatch,
}

/// Closed reason for refusing an index-backed read.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum IndexRefreshReason {
    /// Existing indexed source bytes or structural metadata changed.
    SourceChanged,
    /// Paths were added, removed, renamed, ignored, or unignored.
    PathsChanged,
    /// Parser, source-selection, or indexing policy drifted.
    PolicyDrift,
    /// Dependency-aware incremental refresh exceeded its aggregate safe closure.
    DependencyClosureLimit,
}

/// Scope required to recover a stale index safely.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum IndexRefreshScope {
    /// A bounded affected-path publication can restore current results.
    Incremental,
    /// Current publication safety requires a complete one-shot refresh.
    Full,
}

/// Current local-source delta detected before a normal indexed read.
struct IndexFreshnessDelta {
    /// Typed public report when the delta cannot be reconciled automatically.
    report: IndexRefreshRequired,
    /// Complete native paths when retained within the incremental work bound.
    paths: HashSet<PathBuf>,
    /// Whether every changed path fits the explicit incremental-work bound.
    paths_complete: bool,
    /// Whether structural or policy changes require complete source discovery.
    requires_full_scan: bool,
}

/// Measured work performed by one exact source-freshness verification.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct SourceVerificationWork {
    /// Repository entries inspected by the exact filesystem scan.
    pub(crate) filesystem_entries: u64,
    /// Current source bytes hashed by the exact filesystem scan.
    pub(crate) filesystem_bytes: u64,
    /// `SQLite` read statements owned directly by freshness verification.
    pub(crate) sqlite_read_statements: u64,
    /// Indexed nodes decoded for exact current-versus-durable comparison.
    pub(crate) decoded_nodes: u64,
}

/// Exact freshness assessment plus its measured source/database work.
pub(crate) struct IndexFreshnessAssessment {
    /// Complete source delta, when current source differs from the index.
    delta: Option<IndexFreshnessDelta>,
    /// Work consumed to establish the assessment.
    work: SourceVerificationWork,
    /// Ordered discovery retained for an affected publication in this operation.
    source: CapturedSourceState,
}

/// Exact source records tied to the plan and durable generation used for comparison.
struct CapturedSourceState {
    /// Canonical selected root whose saved source was discovered.
    root: PathBuf,
    /// Durable instance identity of the exact database used for comparison.
    project_instance_id: ProjectInstanceId,
    /// Parser and selection contract governing the discovery.
    contract_fingerprint: String,
    /// Durable generation compared with these records.
    generation: IndexGeneration,
    /// Complete ordered current-source inventory, without authored metadata.
    nodes: Vec<Node>,
    /// A non-indexed document state requires graph publication even with identical nodes.
    document_projection_changed: bool,
    /// Consumed policy retained through this operation's handoff and publication checks.
    policies: Arc<VerifiedPolicyInputs>,
}

/// Policy consumed by exact source and document verification in one operation.
struct VerifiedPolicyInputs {
    /// Selection and rule inputs actually consumed by source discovery.
    source: projectatlas_fs::ScanPolicyEvidence,
    /// Additional inputs consumed while resolving nonindexed document targets.
    documents: Option<projectatlas_fs::ScanPolicyEvidence>,
}

impl VerifiedPolicyInputs {
    /// Compare consumed policy with current state without losing typed inspection failures.
    fn is_current(&self, root: &Path, control: &IndexWorkControl) -> Result<bool, CliError> {
        if !self
            .source
            .is_current(control)
            .map_err(|source| source_inspection_error(root, source))?
        {
            return Ok(false);
        }
        if let Some(documents) = &self.documents
            && !documents
                .is_current(control)
                .map_err(|source| source_inspection_error(root, source))?
        {
            return Ok(false);
        }
        Ok(true)
    }

    /// Refuse a read whose consumed policy no longer matches the admission boundary.
    fn verify(&self, root: &Path, control: &IndexWorkControl) -> Result<(), CliError> {
        if !self.is_current(root, control)? {
            return Err(source_changed_during_derivation(root, "."));
        }
        Ok(())
    }
}

/// Current read snapshot established through exact source verification.
pub(crate) struct ExactFreshIndexRead {
    /// Root-bound complete `SQLite` read snapshot.
    pub(crate) store: AtlasStore,
    /// Work consumed before this snapshot could be called current.
    pub(crate) work: SourceVerificationWork,
    /// Shared only with this operation's source handoff, never a cached observer epoch.
    policies: Arc<VerifiedPolicyInputs>,
}

/// A participant held privately until every federated snapshot reaches admission.
struct FederatedReadAdmission {
    /// Exact snapshot and consumed policy, retained together until final validation.
    exact: ExactFreshIndexRead,
    /// Selected database spelling for the service's later generation checks.
    database: PathBuf,
    /// Canonical source root for the independent admission plan.
    root: PathBuf,
    /// Optional adapter-owned alias for typed participant errors.
    worktree: Option<String>,
    /// Work already spent opening this participant, excluding time holding it idle.
    input_work: FederatedInputWork,
}

/// Closed reason why current local source could not be verified.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum IndexVerificationReason {
    /// Current scan or ignore policy could not be loaded safely.
    PolicyUnavailable,
    /// A root or source path could not be inspected completely.
    SourceInspectionFailed,
    /// The selected source exceeds the bounded navigation-read ceiling.
    SourceTooLarge,
    /// The opened index does not contain a usable project identity.
    ProjectIdentityUnavailable,
    /// A prior multi-projection publication did not complete.
    PublicationIncomplete,
    /// The completed index used a different parser or scan-policy contract.
    PublicationContractMismatch,
}

/// Typed first-use handoff for one selected project root.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct IndexInitRequired {
    /// Canonical selected project root that needs initialization.
    pub(crate) project_root: Option<String>,
    /// Project-local durable index path that initialization will create.
    pub(crate) database: Option<String>,
    /// Registered MCP alias when the selected root came from worktree routing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) worktree: Option<String>,
    /// Stable first-use state for adapters.
    pub(crate) status: IndexReadStatus,
}

/// Typed refusal when a bare/common Git directory is selected as source.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct ProjectWorktreeRequired {
    /// Canonical bare/common Git directory that was selected.
    pub(crate) project_root: Option<String>,
    /// Stable source-selection state for adapters.
    pub(crate) status: IndexReadStatus,
}

/// Bounded typed report returned before a stale indexed read can execute.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct IndexRefreshRequired {
    /// Canonical selected project root for a reusable recovery call.
    pub(crate) project_root: Option<String>,
    /// Registered MCP alias when the selected root came from worktree routing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) worktree: Option<String>,
    /// Stable freshness state for adapters.
    pub(crate) status: IndexReadStatus,
    /// Why current saved source differs from the index.
    pub(crate) reason: IndexRefreshReason,
    /// Safe recovery scope.
    pub(crate) scope: IndexRefreshScope,
    /// Total added, removed, or modified paths for an ordinary source delta.
    ///
    /// A dependency-closure refusal instead counts known affected source paths;
    /// truncated inbound evidence is a lower bound on the complete closure.
    pub(crate) changed: usize,
    /// Newly visible paths; zero/unclassified for a dependency-closure refusal.
    pub(crate) added: usize,
    /// Paths no longer visible; zero/unclassified for a dependency-closure refusal.
    pub(crate) removed: usize,
    /// Existing paths whose source or structural identity changed.
    /// Zero/unclassified for a dependency-closure refusal, which may include
    /// dependents whose source did not change.
    pub(crate) modified: usize,
    /// Deterministic bounded path sample for agent recovery.
    pub(crate) sample_paths: Vec<String>,
}

/// Internal exhausted work owner; automatic fallback must not restart its allowance.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum VerificationWorkLimit {
    /// Native hierarchical ignore contexts or policy input bytes.
    Policy(projectatlas_fs::PolicyMatchResource),
    /// Native document-prefix metadata and canonicalization probes.
    DocumentPrefixes,
    /// Returned unresolved-document rows, including normalization and lookup shortcuts.
    DocumentRows,
}

/// Bounded typed report returned when source verification is incomplete.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct IndexVerificationIncomplete {
    /// Typed operation-local root absence, retained only for continuous-watch recovery.
    #[serde(skip)]
    pub(crate) unavailable_source_root: Option<PathBuf>,
    /// A policy/admission pass exhausted work; fallback must not restart its quota.
    #[serde(skip)]
    pub(crate) policy_work_limit: Option<VerificationWorkLimit>,
    /// Selected project root whose current source could not be verified.
    pub(crate) project_root: Option<String>,
    /// Registered alias when one selected this project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) worktree: Option<String>,
    /// Stable verification state for adapters.
    pub(crate) status: IndexReadStatus,
    /// Why the verification could not complete.
    pub(crate) reason: IndexVerificationReason,
    /// Safe recovery scope once the underlying problem is resolved.
    pub(crate) scope: IndexRefreshScope,
    /// Bounded diagnostic from the failed policy or source inspection.
    pub(crate) message: String,
}

/// Typed refusal when a selected project root and durable index disagree.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct IndexProjectMismatch {
    /// Stable project binding state for adapters.
    pub(crate) status: IndexReadStatus,
    /// Registered alias when one selected this project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) worktree: Option<String>,
    /// Lossless UTF-8 display of the canonical root selected for this read.
    ///
    /// `None` means that the native identity is valid but has no UTF-8 display
    /// projection. Adapters must not use this field as identity authority.
    pub(crate) selected_project_root: Option<String>,
    /// Lossless UTF-8 display of the canonical root recorded by the opened index.
    ///
    /// `None` means that the native identity is valid but has no UTF-8 display
    /// projection. Adapters must not use this field as identity authority.
    pub(crate) indexed_project_root: Option<String>,
    /// Terminal-only diagnostic retained when a lower layer supplied lossy text.
    #[serde(skip)]
    diagnostic: Option<String>,
}

impl IndexProjectMismatch {
    /// Build adapter fields from native identities without lossy conversion.
    pub(crate) fn from_native_roots(
        selected: &CanonicalProjectRoot,
        indexed: &CanonicalProjectRoot,
    ) -> Self {
        Self {
            status: IndexReadStatus::ProjectMismatch,
            worktree: None,
            selected_project_root: selected.display_string().ok(),
            indexed_project_root: indexed.display_string().ok(),
            diagnostic: None,
        }
    }
}

impl IndexRefreshRequired {
    /// Whether ordinary watch-once recovery would repeat the bounded refusal.
    ///
    /// Full scope alone is insufficient: watch-once can reconcile source, path
    /// and policy drift, but an exhausted dependency closure requires a scan.
    pub(crate) const fn requires_explicit_scan(&self) -> bool {
        match self.reason {
            IndexRefreshReason::DependencyClosureLimit => true,
            IndexRefreshReason::SourceChanged
            | IndexRefreshReason::PathsChanged
            | IndexRefreshReason::PolicyDrift => false,
        }
    }
}

impl fmt::Display for IndexRefreshRequired {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let recovery = self.worktree.as_ref().map_or_else(
            || "run `projectatlas watch --once` or `atlas_watch_once` before retrying".to_string(),
            |alias| format!("call `atlas_watch_once` with `worktree: {alias}` before retrying"),
        );
        if self.reason == IndexRefreshReason::PolicyDrift {
            return write!(
                formatter,
                "refresh_required: derived index policy differs from the current project configuration; {recovery}"
            );
        }
        if self.requires_explicit_scan() {
            let recovery = self.worktree.as_ref().map_or_else(
                || "run a complete `projectatlas scan` or `atlas_scan` before retrying".to_string(),
                |alias| format!("call `atlas_scan` with `worktree: {alias}` before retrying"),
            );
            return write!(
                formatter,
                "refresh_required: the dependency-aware incremental closure exceeded its safe limit; {recovery}"
            );
        }
        write!(
            formatter,
            "refresh_required: {} indexed path(s) differ from current local source; {recovery}",
            self.changed,
        )
    }
}

impl fmt::Display for IndexInitRequired {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(alias) = self.worktree.as_ref() {
            return write!(
                formatter,
                "init_required: ProjectAtlas index '{}' is missing for registered worktree '{}'; call `atlas_init` with `worktree: {alias}`",
                self.database
                    .as_deref()
                    .unwrap_or("<native display unavailable>"),
                alias,
            );
        }
        write!(
            formatter,
            "init_required: ProjectAtlas index '{}' is missing for selected project root '{}'; run `projectatlas init` from that exact root or call `atlas_init` with that exact `project_path`",
            self.database
                .as_deref()
                .unwrap_or("<native display unavailable>"),
            self.project_root
                .as_deref()
                .unwrap_or("<native display unavailable>")
        )
    }
}

impl fmt::Display for ProjectWorktreeRequired {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "worktree_required: '{}' is a bare/common Git directory without checked-out source; select a checked-out worktree and initialize that exact root",
            self.project_root
                .as_deref()
                .unwrap_or("<native display unavailable>")
        )
    }
}

impl fmt::Display for IndexVerificationIncomplete {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "verification_incomplete: current local source could not be verified safely: {}",
            self.message
        )
    }
}

impl fmt::Display for IndexProjectMismatch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(diagnostic) = self.diagnostic.as_deref() {
            return formatter.write_str(diagnostic);
        }
        write!(
            formatter,
            "project_mismatch: selected project root '{}' does not match index root '{}'",
            self.selected_project_root
                .as_deref()
                .unwrap_or("<native display unavailable>"),
            self.indexed_project_root
                .as_deref()
                .unwrap_or("<native display unavailable>"),
        )
    }
}

/// Verify current saved local source against the durable index in focused tests.
#[cfg(test)]
fn verify_index_freshness(
    store: &AtlasStore,
    root: &Path,
    config_path: Option<&Path>,
) -> Result<(), CliError> {
    let plan = ScanRuntimePlan::for_path(config_path, root, None).map_err(|source| {
        verification_incomplete(root, IndexVerificationReason::PolicyUnavailable, &source)
    })?;
    match detect_index_freshness(store, &plan)? {
        Some(delta) => Err(CliError::RefreshRequired(Box::new(delta.report))),
        None => Ok(()),
    }
}

/// Open a current read snapshot, reconciling one safe bounded delta when possible.
pub(crate) fn open_fresh_atlas_store_for_project(
    db_path: &Path,
    root: &Path,
    config_path: Option<&Path>,
) -> Result<AtlasStore, CliError> {
    let control = standalone_index_work_control();
    open_fresh_atlas_store_for_project_controlled(db_path, root, config_path, &control)
}

/// Open a current read snapshot under one cooperative freshness boundary.
pub(crate) fn open_fresh_atlas_store_for_project_controlled(
    db_path: &Path,
    root: &Path,
    config_path: Option<&Path>,
    control: &IndexWorkControl,
) -> Result<AtlasStore, CliError> {
    let mut exact =
        open_exact_fresh_atlas_store_for_project_controlled(db_path, root, config_path, control)?;
    #[cfg(test)]
    if let Some(after) = AFTER_EXACT_POLICY_TEST_HOOK.with_borrow_mut(Option::take) {
        after()?;
    }
    if let Err(error) = verify_exact_snapshot_policy(&mut exact, root, config_path, control) {
        drop(exact.store.finish_index_read_snapshot());
        return Err(error);
    }
    Ok(exact.store)
}

/// Admit a pinned snapshot against a fresh plan and its actually consumed policy.
fn verify_exact_snapshot_policy(
    exact: &mut ExactFreshIndexRead,
    root: &Path,
    config_path: Option<&Path>,
    control: &IndexWorkControl,
) -> Result<(), CliError> {
    let plan = ScanRuntimePlan::for_path_controlled(config_path, root, None, control)
        .map_err(|source| publication_input_error(root, source))?;
    exact.work.sqlite_read_statements = exact.work.sqlite_read_statements.saturating_add(1);
    verify_index_project_root(&exact.store, &plan.root)?;
    exact.work.sqlite_read_statements = exact.work.sqlite_read_statements.saturating_add(1);
    match verify_index_publication(&exact.store, &plan) {
        Err(CliError::VerificationIncomplete(report))
            if report.reason == IndexVerificationReason::PublicationContractMismatch =>
        {
            return Err(CliError::RefreshRequired(Box::new(
                index_policy_refresh_required(root),
            )));
        }
        result => {
            result?;
        }
    }
    exact.policies.verify(root, control)
}

/// Open a current snapshot and retain exact freshness work for epoch accounting.
pub(crate) fn open_exact_fresh_atlas_store_for_project_controlled(
    db_path: &Path,
    root: &Path,
    config_path: Option<&Path>,
    control: &IndexWorkControl,
) -> Result<ExactFreshIndexRead, CliError> {
    open_exact_fresh_atlas_store_for_project_with_repair(
        db_path,
        root,
        config_path,
        control,
        RepairAuthority::Navigation,
        ScanLimits::default(),
    )
}

/// Verify exact saved source against the index without publishing a repair.
#[cfg(test)]
pub(crate) fn verify_saved_source_matches_index_controlled(
    db_path: &Path,
    root: &Path,
    config_path: Option<&Path>,
    control: &IndexWorkControl,
) -> Result<(), CliError> {
    verify_saved_source_policy_controlled(db_path, root, config_path, control).map(|_policies| ())
}

/// Retain the policy consumed by a mutation's fresh saved-source verification.
fn verify_saved_source_policy_controlled(
    db_path: &Path,
    root: &Path,
    config_path: Option<&Path>,
    control: &IndexWorkControl,
) -> Result<Arc<VerifiedPolicyInputs>, CliError> {
    let exact =
        open_exact_saved_source_matches_index_controlled(db_path, root, config_path, control)?;
    exact.policies.verify(root, control)?;
    #[cfg(test)]
    if let Some(after) = AFTER_SAVED_SOURCE_TEST_HOOK.with_borrow_mut(Option::take) {
        after()?;
    }
    exact.store.finish_index_read_snapshot()?;
    Ok(exact.policies)
}

/// Open an exact current snapshot without publishing a source repair.
pub(crate) fn open_exact_saved_source_matches_index_controlled(
    db_path: &Path,
    root: &Path,
    config_path: Option<&Path>,
    control: &IndexWorkControl,
) -> Result<ExactFreshIndexRead, CliError> {
    open_exact_fresh_atlas_store_for_project_with_repair(
        db_path,
        root,
        config_path,
        control,
        RepairAuthority::ReadOnly,
        ScanLimits::default(),
    )
}

/// Recover a confirmed queue from the same snapshot used to identify changed files.
/// A policy or identity failure still prevents access to the prior publication.
pub(crate) fn open_pending_index(
    db_path: &Path,
    root: &Path,
    config_path: Option<&Path>,
) -> Result<(AtlasStore, Option<IndexRefreshRequired>), CliError> {
    let (store, _, assessment) = open_exact_index_assessment(
        db_path,
        root,
        config_path,
        ScanLimits::default(),
        &standalone_index_work_control(),
    )?;
    match assessment.delta.map(|delta| delta.report) {
        None => Ok((store, None)),
        Some(report)
            if matches!(
                report.reason,
                IndexRefreshReason::SourceChanged | IndexRefreshReason::PathsChanged
            ) =>
        {
            Ok((store, Some(report)))
        }
        Some(report) => Err(CliError::RefreshRequired(Box::new(report))),
    }
}

/// A prepared publication can be run exactly once inside control-catalog exclusion.
pub(crate) type PreparedCommit<'a> =
    Box<dyn FnOnce() -> Result<IndexPublicationOutcome, CliError> + 'a>;

/// Original object check plus final registration exclusion after source staging.
#[derive(Clone, Copy)]
pub(crate) struct BoundRepair<'a> {
    /// Admit the assessed reader and opened writer.
    pub(crate) verify: &'a dyn Fn(&AtlasStore) -> Result<(), CliError>,
    /// Retain the active registration until the local publication finishes.
    pub(crate) commit: &'a dyn Fn(PreparedCommit<'_>) -> Result<IndexPublicationOutcome, CliError>,
}

/// A long-lived selection must still own both the assessed and writable objects.
#[derive(Clone, Copy)]
enum RepairAuthority<'a> {
    /// Never change a selected database.
    ReadOnly,
    /// Ordinary automatic repair with the current project binding.
    Navigation,
    /// Check the original session identity and route on each open.
    Bound(BoundRepair<'a>),
}

/// Admit only the repairs covered by the caller's authority.
fn open_exact_fresh_atlas_store_for_project_with_repair(
    db_path: &Path,
    root: &Path,
    config_path: Option<&Path>,
    control: &IndexWorkControl,
    authority: RepairAuthority<'_>,
    scan_limits: ScanLimits,
) -> Result<ExactFreshIndexRead, CliError> {
    let bounded_control = bounded_index_work_control(control);
    let control = &bounded_control;
    let (store, plan, assessment) =
        open_exact_index_assessment(db_path, root, config_path, scan_limits, control)?;
    let mut work = assessment.work;
    let Some(delta) = assessment.delta else {
        return Ok(ExactFreshIndexRead {
            store,
            work,
            policies: assessment.source.policies,
        });
    };
    if matches!(authority, RepairAuthority::ReadOnly) {
        return Err(CliError::RefreshRequired(Box::new(delta.report)));
    }
    if delta.report.scope != IndexRefreshScope::Incremental {
        return Err(CliError::RefreshRequired(Box::new(delta.report)));
    }

    let refresh_required = delta.report.clone();
    let policies = Arc::clone(&assessment.source.policies);
    if let RepairAuthority::Bound(bound) = authority {
        (bound.verify)(&store)?;
    }
    drop(store);
    let repair = (|| {
        let mut writer = if let RepairAuthority::Bound(bound) = authority {
            let writer = open_existing_atlas_store_for_project(db_path, &plan.root)?;
            (bound.verify)(&writer)?;
            writer
        } else {
            open_atlas_store_for_project(db_path, &plan.root)?
        };
        let changes = WatchChangeSet {
            requires_full_scan: false,
            document_paths: delta.paths.clone(),
            paths: delta.paths,
        };
        if let RepairAuthority::Bound(bound) = authority {
            return attempt_scoped_incremental_refresh(
                &mut writer,
                &plan,
                &changes,
                &SymbolBuildOptions::new(MAX_SYMBOL_FILE_BYTES, None, None),
                Some(assessment.source),
                control,
                Some(bound),
            )?
            .ok_or_else(|| CliError::RefreshRequired(Box::new(refresh_required.clone())));
        }
        refresh_index_for_changes_from_source_controlled(
            &mut writer,
            &plan,
            &changes,
            &SymbolBuildOptions::new(MAX_SYMBOL_FILE_BYTES, None, None),
            Some(assessment.source),
            control,
        )
    })();
    if let Err(error) = repair {
        if automatic_refresh_write_is_unavailable(&error) {
            return Err(CliError::RefreshRequired(Box::new(refresh_required)));
        }
        return Err(error);
    }

    let store = open_atlas_store_read_only_for_project(db_path, &plan.root)?;
    verify_index_project_root(&store, &plan.root)?;
    work.sqlite_read_statements = work.sqlite_read_statements.saturating_add(1);
    verify_index_publication(&store, &plan)?;
    work.sqlite_read_statements = work.sqlite_read_statements.saturating_add(1);
    Ok(ExactFreshIndexRead {
        store,
        work,
        policies,
    })
}

/// Capture an exact read snapshot and its reusable source assessment without publication.
fn open_exact_index_assessment(
    db_path: &Path,
    root: &Path,
    config_path: Option<&Path>,
    scan_limits: ScanLimits,
    control: &IndexWorkControl,
) -> Result<(AtlasStore, ScanRuntimePlan, IndexFreshnessAssessment), CliError> {
    let store = open_atlas_store_read_only_for_project(db_path, root)?;
    let plan = ScanRuntimePlan::for_path_controlled(config_path, root, None, control)
        .map_err(|source| publication_input_error(root, source))?;
    let assessment = assess_open_index_against_plan(&store, &plan, scan_limits, control)?;
    Ok((store, plan, assessment))
}

/// Compare one validated read snapshot with the caller's operation-owned plan.
fn assess_open_index_against_plan(
    store: &AtlasStore,
    plan: &ScanRuntimePlan,
    scan_limits: ScanLimits,
    control: &IndexWorkControl,
) -> Result<IndexFreshnessAssessment, CliError> {
    match detect_index_freshness_controlled(store, plan, scan_limits, control) {
        Err(CliError::VerificationIncomplete(report))
            if report.reason == IndexVerificationReason::PublicationContractMismatch =>
        {
            Err(CliError::RefreshRequired(Box::new(
                index_policy_refresh_required(&plan.root),
            )))
        }
        result => result,
    }
}

/// Open an explicit ordered set of current project indexes without mutating any root.
pub(crate) fn open_federated_atlas_stores_for_project(
    selected_db: &Path,
    selected_root: &Path,
    selected_config: Option<&Path>,
    roots: &[PathBuf],
    worktrees: Option<&[String]>,
    control: &IndexWorkControl,
) -> Result<Vec<FederatedStore>, CliError> {
    validate_federated_root_count(roots.len()).map_err(CliError::Service)?;
    if worktrees.is_some_and(|worktrees| worktrees.len() != roots.len()) {
        return Err(CliError::Service(
            projectatlas_service::ServiceError::InvalidInput(
                "federated worktree labels must match the ordered root count".to_string(),
            ),
        ));
    }
    let selected_root = fs::canonicalize(selected_root).map_err(|source| CliError::Io {
        path: selected_root.to_path_buf(),
        source,
    })?;
    let mut canonical_roots = Vec::with_capacity(roots.len());
    for root in roots {
        let root = fs::canonicalize(root).map_err(|source| CliError::Io {
            path: root.clone(),
            source,
        })?;
        if canonical_roots.contains(&root) {
            return Err(CliError::Service(
                projectatlas_service::ServiceError::InvalidInput(
                    "federated roots must be unique".to_string(),
                ),
            ));
        }
        canonical_roots.push(root);
    }
    if canonical_roots.first() != Some(&selected_root) {
        return Err(CliError::Service(
            projectatlas_service::ServiceError::InvalidInput(
                "the first federated root must be the selected project root".to_string(),
            ),
        ));
    }

    let databases = canonical_roots
        .iter()
        .enumerate()
        .map(|(order, root)| {
            if order == 0 {
                selected_db.to_path_buf()
            } else {
                root.join(".projectatlas").join("projectatlas.db")
            }
        })
        .collect::<Vec<_>>();
    let mut database_bytes = 0_u64;
    for database in &databases {
        let metadata = fs::metadata(database).map_err(|source| CliError::Io {
            path: database.clone(),
            source,
        })?;
        if !metadata.is_file() {
            return Err(CliError::Service(
                projectatlas_service::ServiceError::InvalidInput(
                    "federated database path is not a regular file".to_string(),
                ),
            ));
        }
        database_bytes = database_bytes.checked_add(metadata.len()).ok_or_else(|| {
            CliError::Service(projectatlas_service::ServiceError::InvalidInput(
                "participating database byte count overflowed".to_string(),
            ))
        })?;
        if database_bytes > MAX_FEDERATED_DATABASE_BYTES {
            return Err(CliError::Service(
                projectatlas_service::ServiceError::InvalidInput(format!(
                    "participating databases exceed {MAX_FEDERATED_DATABASE_BYTES} bytes"
                )),
            ));
        }
    }

    let default_scan_limits = ScanLimits::default();
    let mut remaining_input_bytes = MAX_FEDERATED_INPUT_BYTES;
    let mut admissions: Vec<FederatedReadAdmission> = Vec::with_capacity(canonical_roots.len());
    for (order, (root, database)) in canonical_roots.into_iter().zip(databases).enumerate() {
        let started = Instant::now();
        let config = (order == 0).then_some(selected_config).flatten();
        let exact = match open_exact_fresh_atlas_store_for_project_with_repair(
            &database,
            &root,
            config,
            control,
            RepairAuthority::ReadOnly,
            ScanLimits::new(
                default_scan_limits.max_entries(),
                remaining_input_bytes,
                default_scan_limits.max_workers(),
            ),
        ) {
            Ok(exact) => exact,
            Err(error) => {
                for admission in admissions {
                    drop(admission.exact.store.finish_index_read_snapshot());
                }
                let error =
                    if let Some(worktree) = worktrees.and_then(|worktrees| worktrees.get(order)) {
                        federated_worktree_error(error, worktree)
                    } else {
                        error
                    };
                return Err(error);
            }
        };
        remaining_input_bytes = remaining_input_bytes.saturating_sub(exact.work.filesystem_bytes);
        let input_work = FederatedInputWork {
            filesystem_entries: exact.work.filesystem_entries,
            filesystem_bytes: exact.work.filesystem_bytes,
            sqlite_read_statements: exact.work.sqlite_read_statements,
            decoded_nodes: exact.work.decoded_nodes,
            elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        };
        let worktree = worktrees.map(|worktrees| worktrees[order].clone());
        admissions.push(FederatedReadAdmission {
            exact,
            database,
            root,
            worktree,
            input_work,
        });
    }
    #[cfg(test)]
    if let Some(after) = AFTER_EXACT_POLICY_TEST_HOOK.with_borrow_mut(Option::take) {
        after()?;
    }
    let validation = admissions
        .iter_mut()
        .enumerate()
        .try_for_each(|(order, admission)| {
            let started = Instant::now();
            let config = (order == 0).then_some(selected_config).flatten();
            verify_exact_snapshot_policy(&mut admission.exact, &admission.root, config, control)
                .map_err(|error| match admission.worktree.as_deref() {
                    Some(worktree) => federated_worktree_error(error, worktree),
                    None => error,
                })?;
            admission.input_work.sqlite_read_statements =
                admission.exact.work.sqlite_read_statements;
            admission.input_work.elapsed_ms = admission
                .input_work
                .elapsed_ms
                .saturating_add(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX));
            Ok::<(), CliError>(())
        });
    if let Err(error) = validation {
        for admission in admissions {
            drop(admission.exact.store.finish_index_read_snapshot());
        }
        return Err(error);
    }
    let mut stores: Vec<FederatedStore> = Vec::with_capacity(admissions.len());
    let mut admissions = admissions.into_iter();
    while let Some(admission) = admissions.next() {
        match FederatedStore::new_with_worktree(
            admission.exact.store,
            admission.database,
            admission.root,
            admission.input_work,
            admission.worktree,
        ) {
            Ok(store) => stores.push(store),
            Err(error) => {
                for store in stores {
                    drop(store.finish());
                }
                for admission in admissions {
                    drop(admission.exact.store.finish_index_read_snapshot());
                }
                return Err(CliError::Service(error));
            }
        }
    }
    Ok(stores)
}

/// A live reader can display retained totals with explicit gaps. Batch callers
/// require all bound origins and fail closed when any is unavailable.
pub(crate) struct LiveTokenRead<'a> {
    /// Native control file admitted for this session.
    pub(crate) identity: &'a projectatlas_db::DatabaseFileIdentity,
    /// Shared deadline and cancellation of this request.
    pub(crate) budget: &'a IndexWorkControl,
    /// Aliases only. Never return local paths or storage errors to a window.
    pub(crate) missing: Vec<String>,
}

/// Load one combined repository report while active worktree membership is stable.
pub(crate) fn load_synchronized_repository_token_report(
    control_db: &Path,
    control_root: &Path,
    expected_control_project: Option<ProjectInstanceId>,
    request: TokenReportRequest<'_>,
    live: Option<&mut LiveTokenRead<'_>>,
) -> Result<TokenReport, CliError> {
    let (benchmark_results, trend_window) = match request {
        TokenReportRequest::RepositoryOverview { benchmark_results } => (benchmark_results, None),
        TokenReportRequest::RepositoryTrends { window } => (None, Some(window)),
        TokenReportRequest::Overview { .. } | TokenReportRequest::Trends { .. } => {
            return Err(CliError::InvalidInput(
                "synchronized token reports require repository scope".to_string(),
            ));
        }
    };
    let mut report = synchronize_registered_worktree_usage_with_catalog_validation(
        control_db,
        control_root,
        expected_control_project,
        live,
        |_, _| Ok(()),
        || Ok(()),
        |control| match trend_window {
            None => Ok(TokenReport::Overview(Box::new(
                control.repository_token_overview()?,
            ))),
            Some(window) => Ok(TokenReport::Trends(
                control.repository_token_trends(window)?,
            )),
        },
    )?;
    if let (Some(benchmark_results), TokenReport::Overview(overview)) =
        (benchmark_results, &mut report)
    {
        let control = open_atlas_store_read_only_for_project(control_db, control_root)?;
        overview.set_agent_efficiency(load_agent_efficiency_comparison(
            &control,
            Some(benchmark_results),
        )?);
    }
    Ok(report)
}

/// Synchronize active registrations without a following repository aggregate read.
#[cfg(test)]
pub(crate) fn synchronize_registered_worktree_usage(
    control_db: &Path,
    control_root: &Path,
    expected_control_project: Option<ProjectInstanceId>,
) -> Result<(), CliError> {
    synchronize_registered_worktree_usage_with_catalog_validation(
        control_db,
        control_root,
        expected_control_project,
        None,
        |_, _| Ok(()),
        || Ok(()),
        |_| Ok(()),
    )
}

/// Synchronize active registrations with one injectable final catalog boundary.
fn synchronize_registered_worktree_usage_with_catalog_validation<T>(
    control_db: &Path,
    control_root: &Path,
    expected_control_project: Option<ProjectInstanceId>,
    mut live: Option<&mut LiveTokenRead<'_>>,
    mut before_snapshot_revalidation: impl FnMut(&WorktreeRegistration, &Path) -> Result<(), CliError>,
    before_catalog_validation: impl FnOnce() -> Result<(), CliError>,
    read: impl FnOnce(&AtlasStore) -> DbResult<T>,
) -> Result<T, CliError> {
    let control = open_existing_atlas_store_for_project(control_db, control_root)?;
    require_synchronization_control_identity(&control, expected_control_project)?;
    let verify = |session: &LiveTokenRead<'_>| -> Result<(), CliError> {
        session.budget.check(IndexWorkStage::Publication)?;
        if !session.identity.matches_path(control_db) || !session.identity.matches_store(&control) {
            return Err(CliError::InvalidInput(
                "control atlas changed during token synchronization".into(),
            ));
        }
        Ok(())
    };
    let mut registrations = control.worktree_registrations(false)?;
    if !registrations.is_empty() {
        let repository = match projectatlas_fs::worktree::discover_repository_structure(
            control_root,
        )? {
            RepositoryStructure::Git(repository) => repository,
            RepositoryStructure::NonGit { selected_root } => {
                return Err(CliError::InvalidInput(format!(
                    "registered worktree synchronization requires Git control evidence at '{}'",
                    normalize_native_path_display(selected_root)
                )));
            }
            RepositoryStructure::InvalidGit {
                selected_root,
                issue,
            } => {
                return Err(CliError::InvalidInput(format!(
                    "registered worktree synchronization found invalid Git evidence for '{}': {:?} at '{}'",
                    normalize_native_path_display(selected_root),
                    issue.kind,
                    normalize_native_path_display(issue.path)
                )));
            }
        };
        let common = CanonicalProjectRoot::from_path(&repository.common_directory)
            .map_err(|source| CliError::InvalidInput(source.to_string()))?;
        let active_roots = repository
            .worktrees
            .iter()
            .filter_map(|entry| match &entry.state {
                GitWorktreeState::Active { root, .. } => {
                    CanonicalProjectRoot::from_path(&entry.administrative_directory)
                        .ok()
                        .map(|administrative_directory| (administrative_directory, root.as_path()))
                }
                GitWorktreeState::Missing { .. } | GitWorktreeState::Invalid { .. } => None,
            })
            .collect::<HashMap<_, _>>();
        for registration in &mut registrations {
            if let Some(session) = &live {
                verify(session)?;
            }
            let synchronization_incomplete = || {
                CliError::InvalidInput(format!(
                    "registered worktree '{}': its bound local atlas is unavailable, so aggregate token totals cannot be synchronized",
                    registration.alias
                ))
            };
            let root = active_roots
                .get(&registration.git_administrative_directory_identity)
                .copied()
                .filter(|_| {
                    registration.git_common_directory_identity == common
                        && git_administrative_identity(
                            registration.git_administrative_directory_identity.as_path(),
                        )
                        .is_ok_and(|identity| identity == registration.git_administrative_identity)
                });
            let Some(root) = root else {
                if let Some(session) = &mut live {
                    session.missing.push(registration.alias.to_string());
                } else if registration.project_instance_id.is_some() {
                    return Err(synchronization_incomplete());
                }
                continue;
            };
            let synchronized_project = control.with_active_worktree_registration(
                registration.registration_id,
                &registration.alias,
                |guard| {
                    if let Err(error) =
                        require_registered_worktree_lifecycle(guard.registration(), root)
                    {
                        return Ok(Err(error));
                    }
                    let database = root.join(".projectatlas").join("projectatlas.db");
                    match fs::symlink_metadata(&database) {
                        Ok(_) => {}
                        Err(error) if error.kind() == io::ErrorKind::NotFound => {
                            return Ok(if guard.registration().project_instance_id.is_some() {
                                Err(synchronization_incomplete())
                            } else {
                                Ok(None)
                            });
                        }
                        Err(error) => return Ok(Err(error.into())),
                    }
                    let target = match open_atlas_store_read_only_for_project(&database, root) {
                        Ok(target) => target,
                        Err(error) => return Ok(Err(error)),
                    };
                    let (project, revision) = match target.worktree_usage_version() {
                        Ok(version) => version,
                        Err(error) => return Ok(Err(error.into())),
                    };
                    let current = guard.registration();
                    if let Some(bound) = current.project_instance_id {
                        if bound != project {
                            return Ok(Err(
                                projectatlas_db::DbError::WorktreeTelemetryProjectMismatch {
                                    registration_id: current.registration_id,
                                }
                                .into(),
                            ));
                        }
                        if revision < current.accepted_telemetry_revision {
                            return Ok(Err(synchronization_incomplete()));
                        }
                        // Compare under catalog exclusion so another tab or process that
                        // already synchronized this origin saves us both aggregate reads.
                        if revision == current.accepted_telemetry_revision {
                            return Ok(Ok(Some(bound)));
                        }
                    }
                    let snapshot = match target.export_worktree_usage_snapshot() {
                        Ok(snapshot) => snapshot,
                        Err(error) => return Ok(Err(error.into())),
                    };
                    drop(target);
                    if let Err(error) = before_snapshot_revalidation(guard.registration(), root) {
                        return Ok(Err(error));
                    }
                    if let Err(error) =
                        require_registered_worktree_lifecycle(guard.registration(), root)
                    {
                        return Ok(Err(error));
                    }
                    if let Err(error) =
                        require_current_worktree_usage_snapshot(&database, root, &snapshot)
                    {
                        return Ok(Err(error));
                    }
                    if let Some(session) = &live
                        && let Err(error) = verify(session)
                    {
                        return Ok(Err(error));
                    }
                    let project = snapshot.project_instance_id();
                    if guard.registration().project_instance_id.is_none() {
                        guard.bind_project_with_usage_snapshot(root, project, &snapshot)?;
                    } else {
                        guard.synchronize_usage_snapshot(&snapshot)?;
                    }
                    Ok(Ok(Some(project)))
                },
            )?;
            match synchronized_project {
                Ok(Some(project)) => registration.project_instance_id = Some(project),
                Ok(None) if live.is_none() => {}
                Err(error) if live.is_none() => return Err(error),
                _ => {
                    if let Some(session) = &mut live {
                        session.missing.push(registration.alias.to_string());
                    }
                }
            }
        }
    }
    before_catalog_validation()?;
    if let Some(session) = &live {
        verify(session)?;
    }
    let report =
        || control.with_matching_active_worktree_catalog(&registrations, || read(&control));
    let result = if let Some(session) = &live {
        let result = control.with_navigation_read_control(session.budget, report)?;
        verify(session)?;
        result
    } else {
        report()?
    };
    result.ok_or_else(|| CliError::InvalidInput(
        "registered worktree catalog changed during aggregate synchronization; retry the token report".into()
    ))
}

/// Require the atlas currently published at this path to match a captured snapshot exactly.
pub(crate) fn require_current_worktree_usage_snapshot(
    database: &Path,
    root: &Path,
    expected: &WorktreeUsageSnapshot,
) -> Result<(), CliError> {
    let current = open_atlas_store_read_only_for_project(database, root)?;
    if current.export_worktree_usage_snapshot()? != *expected {
        return Err(CliError::InvalidInput(
            "worktree atlas changed after its usage snapshot was captured; retry the operation"
                .to_string(),
        ));
    }
    Ok(())
}

/// Rediscover one registration immediately before a lifecycle-sensitive catalog write.
pub(crate) fn require_registered_worktree_lifecycle(
    registration: &WorktreeRegistration,
    expected_root: &Path,
) -> Result<(), CliError> {
    let lifecycle_changed = || {
        CliError::InvalidInput(format!(
            "registered worktree '{}': its Git administrative lifecycle changed before aggregate token synchronization",
            registration.alias
        ))
    };
    if !git_worktree_lifecycle_matches(
        expected_root,
        registration.git_common_directory_identity.as_path(),
        registration.git_administrative_directory_identity.as_path(),
        &registration.git_administrative_identity,
    )? {
        return Err(lifecycle_changed());
    }
    Ok(())
}

/// Keep synchronization on the control atlas captured by an alias-routed request.
fn require_synchronization_control_identity(
    control: &AtlasStore,
    expected: Option<ProjectInstanceId>,
) -> Result<ProjectInstanceId, CliError> {
    let observed = control.project_instance_id()?.ok_or_else(|| {
        CliError::InvalidInput(
            "control atlas has no project identity for registered worktree synchronization"
                .to_string(),
        )
    })?;
    if expected.is_some_and(|expected| expected != observed) {
        return Err(CliError::InvalidInput(
            "control atlas identity changed before registered worktree synchronization".to_string(),
        ));
    }
    Ok(observed)
}

/// Attach the exact alias to every typed or generic federated participant failure.
pub(crate) fn federated_worktree_error(mut error: CliError, worktree: &str) -> CliError {
    match &mut error {
        CliError::InitRequired(report) => report.worktree = Some(worktree.to_string()),
        CliError::RefreshRequired(report) => report.worktree = Some(worktree.to_string()),
        CliError::VerificationIncomplete(report) => report.worktree = Some(worktree.to_string()),
        CliError::ProjectMismatch(report) => report.worktree = Some(worktree.to_string()),
        _ => {
            return CliError::InvalidInput(format!(
                "federated worktree {worktree:?} failed: {error}"
            ));
        }
    }
    error
}

/// Distinguish optional repair contention from database-integrity failures.
fn automatic_refresh_write_is_unavailable(error: &CliError) -> bool {
    matches!(error, CliError::Db(source) if source.is_write_unavailable())
}

/// Return the typed full-refresh state for a changed derivation contract.
fn index_policy_refresh_required(root: &Path) -> IndexRefreshRequired {
    IndexRefreshRequired {
        project_root: lossless_project_root_display(root),
        worktree: None,
        status: IndexReadStatus::RefreshRequired,
        reason: IndexRefreshReason::PolicyDrift,
        scope: IndexRefreshScope::Full,
        changed: 0,
        added: 0,
        removed: 0,
        modified: 0,
        sample_paths: Vec::new(),
    }
}

/// Detect the complete current local-source delta for one selected index.
#[cfg(test)]
fn detect_index_freshness(
    store: &AtlasStore,
    plan: &ScanRuntimePlan,
) -> Result<Option<IndexFreshnessDelta>, CliError> {
    let control = standalone_index_work_control();
    Ok(detect_index_freshness_controlled(store, plan, ScanLimits::default(), &control)?.delta)
}

/// Detect the complete local-source delta under one cooperative work boundary.
fn detect_index_freshness_controlled(
    store: &AtlasStore,
    plan: &ScanRuntimePlan,
    scan_limits: ScanLimits,
    control: &IndexWorkControl,
) -> Result<IndexFreshnessAssessment, CliError> {
    let mut work = SourceVerificationWork::default();
    verify_index_project_root(store, &plan.root)?;
    work.sqlite_read_statements = work.sqlite_read_statements.saturating_add(1);
    let generation = verify_index_publication(store, plan)?;
    work.sqlite_read_statements = work.sqlite_read_statements.saturating_add(1);
    assess_source_against_publication(store, plan, scan_limits, control, generation, work)
}

/// One owning-test transition around real source discovery.
#[cfg(test)]
type PolicyTransitionTestHook = Box<dyn FnOnce() -> Result<(), CliError>>;

#[cfg(test)]
thread_local! {
    /// Isolate policy transitions around the real source walk on the owning test thread.
    static SOURCE_WALK_TEST_HOOKS: std::cell::RefCell<Option<(PolicyTransitionTestHook, PolicyTransitionTestHook)>> =
        const { std::cell::RefCell::new(None) };
    /// Isolate a policy transition around the actual nonindexed document verifier.
    static DOCUMENT_POLICY_TEST_HOOKS: std::cell::RefCell<Option<(PolicyTransitionTestHook, PolicyTransitionTestHook)>> =
        const { std::cell::RefCell::new(None) };
    /// Restore policy after inner evidence validation, before outer admission checks.
    static AFTER_EXACT_POLICY_TEST_HOOK: std::cell::RefCell<Option<PolicyTransitionTestHook>> =
        const { std::cell::RefCell::new(None) };
    /// Restore policy after a mutation's exact saved-source check, before its final fence.
    static AFTER_SAVED_SOURCE_TEST_HOOK: std::cell::RefCell<Option<PolicyTransitionTestHook>> =
        const { std::cell::RefCell::new(None) };
}

/// Compare source with the generation whose complete publication contract was verified.
fn assess_source_against_publication(
    store: &AtlasStore,
    plan: &ScanRuntimePlan,
    scan_limits: ScanLimits,
    control: &IndexWorkControl,
    generation: IndexGeneration,
    mut work: SourceVerificationWork,
) -> Result<IndexFreshnessAssessment, CliError> {
    #[cfg(test)]
    let walk_timing = ReadStage::SourceWalk.start();
    #[cfg(test)]
    let after_walk = SOURCE_WALK_TEST_HOOKS.with_borrow_mut(|hooks| {
        hooks
            .take()
            .map(|(before, after)| before().map(|()| after))
            .transpose()
    })?;
    let scan = scan_repo_controlled_with_policy_evidence(
        &plan.root,
        &plan.scan_options,
        scan_limits,
        control,
    );
    #[cfg(test)]
    if let Some(after) = after_walk {
        after()?;
    }
    let (scan, policy) = scan.map_err(|source| source_inspection_error(&plan.root, source))?;
    if !policy
        .is_current(control)
        .map_err(|source| source_inspection_error(&plan.root, source))?
    {
        return Err(source_changed_during_derivation(&plan.root, "."));
    }
    #[cfg(test)]
    drop(walk_timing);
    #[cfg(test)]
    let _comparison_timing = ReadStage::SQLiteCompare.start();
    work.filesystem_entries = scan.work.entries;
    work.filesystem_bytes = scan.work.source_bytes;
    let current_nodes = scan.nodes;
    let mut delta = SourceDelta::default();
    let decoded = store.visit_source_comparison(&current_nodes, control, |current, indexed| {
        delta.record(current, indexed);
        Ok(())
    })?;
    work.decoded_nodes = work.decoded_nodes.saturating_add(decoded);
    work.sqlite_read_statements = work.sqlite_read_statements.saturating_add(1);
    #[cfg(test)]
    let after_documents = DOCUMENT_POLICY_TEST_HOOKS.with_borrow_mut(|hooks| {
        hooks
            .take()
            .map(|(before, after)| before().map(|()| after))
            .transpose()
    })?;
    let documents = graph_projection::nonindexed_document_projection_changed_recorded(
        store,
        &plan.root,
        &current_nodes,
        &plan.scan_options,
        control,
    );
    #[cfg(test)]
    if let Some(after) = after_documents {
        after()?;
    }
    let (document_projection_changed, document_statements, document_policy) = documents?;
    if let Some(policy) = &document_policy
        && !policy
            .is_current(control)
            .map_err(|source| source_inspection_error(&plan.root, source))?
    {
        return Err(source_changed_during_derivation(&plan.root, "."));
    }
    work.sqlite_read_statements = work
        .sqlite_read_statements
        .saturating_add(document_statements);
    let current_generation = publication_base_generation(store)?;
    work.sqlite_read_statements = work.sqlite_read_statements.saturating_add(1);
    if current_generation != generation {
        return Err(projectatlas_db::DbError::PublicationBaseGenerationChanged {
            expected: generation,
            found: current_generation,
        }
        .into());
    }
    let project_instance_id = store.captured_project_binding()?.project_instance_id;
    work.sqlite_read_statements = work.sqlite_read_statements.saturating_add(1);
    Ok(IndexFreshnessAssessment {
        delta: if document_projection_changed {
            Some(IndexFreshnessDelta {
                report: index_policy_refresh_required(&plan.root),
                paths: HashSet::new(),
                paths_complete: false,
                requires_full_scan: true,
            })
        } else {
            delta.finish(&plan.root)
        },
        work,
        source: CapturedSourceState {
            root: plan.root.clone(),
            project_instance_id,
            contract_fingerprint: plan.publication_contract_fingerprint(),
            generation,
            nodes: current_nodes,
            document_projection_changed,
            policies: Arc::new(VerifiedPolicyInputs {
                source: policy,
                documents: document_policy,
            }),
        },
    })
}

/// Compare a current exact scan with the source-derived nodes being validated.
fn verify_source_nodes_match(
    root: &Path,
    current_nodes: &[Node],
    indexed_nodes: &[Node],
) -> Result<(), CliError> {
    match source_node_delta(root, current_nodes, indexed_nodes) {
        Some(delta) => Err(CliError::RefreshRequired(Box::new(delta.report))),
        None => Ok(()),
    }
}

/// Build one affected-path plan from source nodes, independent of input order.
fn source_node_delta(
    root: &Path,
    current_nodes: &[Node],
    indexed_nodes: &[Node],
) -> Option<IndexFreshnessDelta> {
    let mut current = current_nodes.iter().collect::<Vec<_>>();
    let mut indexed = indexed_nodes.iter().collect::<Vec<_>>();
    current.sort_unstable_by(|left, right| left.path.cmp(&right.path));
    indexed.sort_unstable_by(|left, right| left.path.cmp(&right.path));
    let mut current = current.into_iter().peekable();
    let mut delta = SourceDelta::default();
    for node in indexed {
        node.compare_source_row(&mut current, |live, stored| {
            delta.record(live, stored);
            Ok::<_, std::convert::Infallible>(())
        })
        .unwrap_or_else(|never| match never {});
    }
    for node in current {
        delta.record(Some(node), None);
    }
    delta.finish(root)
}

/// Changed source paths retained by an ordered comparison; unchanged rows are discarded.
#[derive(Default)]
struct SourceDelta {
    /// Added live paths.
    added: usize,
    /// Removed or excluded paths.
    removed: usize,
    /// Paths whose source-derived fields changed.
    modified: usize,
    /// Current bytes belonging to added or modified files.
    changed_bytes: u64,
    /// A changed folder requires complete discovery, even after it was deleted.
    folder_changed: bool,
    /// Exact changed keys, kept sorted for diagnostics and refresh admission.
    paths: Vec<String>,
}

impl SourceDelta {
    /// Accumulate only a real addition, deletion, or source-field modification.
    fn record(&mut self, current: Option<&Node>, indexed: Option<&Node>) {
        let path = match (current, indexed) {
            (Some(current), Some(indexed)) => {
                if current.same_indexed_source(indexed) {
                    return;
                }
                self.modified += 1;
                &current.path
            }
            (Some(current), None) => {
                self.added += 1;
                &current.path
            }
            (None, Some(indexed)) => {
                self.removed += 1;
                &indexed.path
            }
            (None, None) => return,
        };
        self.changed_bytes = self
            .changed_bytes
            .saturating_add(current.and_then(|node| node.size_bytes).unwrap_or_default());
        self.folder_changed |= current.is_some_and(|node| node.kind == NodeKind::Folder)
            || indexed.is_some_and(|node| node.kind == NodeKind::Folder);
        if self.paths.len() < MAX_INCREMENTAL_CHANGED_PATHS {
            self.paths.push(path.clone());
        }
    }

    /// Apply the existing normal-read limits to the complete compared change set.
    fn finish(self, root: &Path) -> Option<IndexFreshnessDelta> {
        let changed = self
            .added
            .saturating_add(self.removed)
            .saturating_add(self.modified);
        if changed == 0 {
            return None;
        }
        let paths_complete = self.paths.len() == changed;
        let requires_full_scan = !paths_complete
            || self.folder_changed
            || self.paths.iter().any(|path| {
                watch_path_requires_full_scan(root, &root.join(repo_path_to_native(path)))
            });
        let exceeds_normal_read = changed > NORMAL_READ_REFRESH_MAX_PATHS
            || self.changed_bytes > NORMAL_READ_REFRESH_MAX_BYTES;
        let sample_paths = self
            .paths
            .iter()
            .take(INDEX_FRESHNESS_SAMPLE_LIMIT)
            .cloned()
            .collect();
        Some(IndexFreshnessDelta {
            paths_complete,
            requires_full_scan,
            report: IndexRefreshRequired {
                project_root: lossless_project_root_display(root),
                worktree: None,
                status: IndexReadStatus::RefreshRequired,
                reason: if self.added == 0 && self.removed == 0 {
                    IndexRefreshReason::SourceChanged
                } else {
                    IndexRefreshReason::PathsChanged
                },
                scope: if requires_full_scan || exceeds_normal_read {
                    IndexRefreshScope::Full
                } else {
                    IndexRefreshScope::Incremental
                },
                changed,
                added: self.added,
                removed: self.removed,
                modified: self.modified,
                sample_paths,
            },
            paths: if paths_complete {
                self.paths
                    .into_iter()
                    .map(|path| root.join(repo_path_to_native(&path)))
                    .collect()
            } else {
                HashSet::new()
            },
        })
    }
}

/// Verify that the opened database belongs to the selected canonical root.
fn verify_index_project_root(store: &AtlasStore, selected_root: &Path) -> Result<(), CliError> {
    let Some(indexed_root) = store.project_root_identity()? else {
        return Err(verification_incomplete(
            selected_root,
            IndexVerificationReason::ProjectIdentityUnavailable,
            &CliError::InvalidInput("index project root metadata is missing".to_string()),
        ));
    };
    let selected_root = CanonicalProjectRoot::from_path(selected_root).map_err(|source| {
        let unavailable = match &source {
            projectatlas_core::CoreError::CanonicalProjectRootIo { path, source } => {
                path == selected_root && root_absence_kind(source.kind())
            }
            // Every caller supplies a previously accepted absolute plan root.
            // The other InvalidCanonicalProjectRoot case rejects relative paths;
            // native codec failures have their own distinct error variant.
            projectatlas_core::CoreError::InvalidCanonicalProjectRoot { path, .. } => {
                path == selected_root && path.is_absolute()
            }
            _ => false,
        };
        let mut error = verification_incomplete(
            selected_root,
            IndexVerificationReason::SourceInspectionFailed,
            &CliError::InvalidInput(source.to_string()),
        );
        if let CliError::VerificationIncomplete(report) = &mut error {
            report.unavailable_source_root = unavailable.then(|| selected_root.to_path_buf());
        }
        error
    })?;
    if !store.project_root_identity_matches(&selected_root) {
        return Err(CliError::ProjectMismatch(Box::new(
            IndexProjectMismatch::from_native_roots(&selected_root, &indexed_root),
        )));
    }
    Ok(())
}

/// Reject mixed or runtime-incompatible derived projections before source reads.
fn verify_index_publication(
    store: &AtlasStore,
    plan: &ScanRuntimePlan,
) -> Result<IndexGeneration, CliError> {
    let expected_fingerprint = plan.publication_contract_fingerprint();
    let Some(publication) = store.index_publication()? else {
        return Err(verification_incomplete(
            &plan.root,
            IndexVerificationReason::PublicationIncomplete,
            &CliError::InvalidInput(
                "derived index publication state is missing; run one refresh".to_string(),
            ),
        ));
    };
    if publication.state == IndexPublicationState::Updating {
        return Err(verification_incomplete(
            &plan.root,
            IndexVerificationReason::PublicationIncomplete,
            &CliError::InvalidInput(
                "a prior derived index publication did not complete; run one refresh".to_string(),
            ),
        ));
    }
    if publication.generation == projectatlas_core::IndexGeneration::ZERO {
        return Err(verification_incomplete(
            &plan.root,
            IndexVerificationReason::PublicationIncomplete,
            &CliError::InvalidInput(
                "derived index has no complete publication generation; run one refresh".to_string(),
            ),
        ));
    }
    if publication.contract_fingerprint.as_deref() != Some(expected_fingerprint.as_str()) {
        return Err(verification_incomplete(
            &plan.root,
            IndexVerificationReason::PublicationContractMismatch,
            &CliError::InvalidInput(
                "derived index parser or scan-policy contract changed; run one refresh".to_string(),
            ),
        ));
    }
    Ok(publication.generation)
}

/// Return whether symbol reuse and incremental publication share the current derivation contract.
pub(crate) fn publication_contract_matches(
    store: &AtlasStore,
    plan: &ScanRuntimePlan,
) -> Result<bool, CliError> {
    let Some(publication) = store.index_publication()? else {
        return Ok(false);
    };
    Ok(publication.state == IndexPublicationState::Complete
        && publication.generation != IndexGeneration::ZERO
        && publication.contract_fingerprint.as_deref()
            == Some(plan.publication_contract_fingerprint().as_str()))
}

/// Hash the parser registry and source-selection policy that own derived rows.
fn index_derivation_fingerprint(
    scan_options: &ScanOptions,
    text_options: TextIndexOptions,
    #[cfg(feature = "optional-parser-supervisor")]
    optional_parser_selection: &OptionalParserPackProjectSelection,
) -> String {
    index_derivation_fingerprint_for_contract(
        scan_options,
        text_options,
        #[cfg(feature = "optional-parser-supervisor")]
        optional_parser_selection,
        INDEX_DERIVATION_CONTRACT_VERSION,
        &semantic_resolution_contract_digest(),
    )
}

/// Hash one exact parser, semantic, and source-selection contract.
fn index_derivation_fingerprint_for_contract(
    scan_options: &ScanOptions,
    text_options: TextIndexOptions,
    #[cfg(feature = "optional-parser-supervisor")]
    optional_parser_selection: &OptionalParserPackProjectSelection,
    contract_version: &str,
    semantic_resolution_digest: &str,
) -> String {
    let mut hasher = Hasher::new();
    hash_index_contract_value(&mut hasher, "contract_version", contract_version);
    hash_index_contract_value(
        &mut hasher,
        "language_registry_version",
        &LANGUAGE_CAPABILITY_REGISTRY_VERSION.to_string(),
    );
    hash_index_contract_value(
        &mut hasher,
        "accepted_language_set_version",
        &ACCEPTED_LANGUAGE_CAPABILITY_SET_VERSION.to_string(),
    );
    hash_index_contract_value(
        &mut hasher,
        "language_registry_digest",
        &language_registry_digest(),
    );
    hash_index_contract_value(
        &mut hasher,
        "accepted_language_set_digest",
        &accepted_language_capability_digest(),
    );
    hash_index_contract_value(
        &mut hasher,
        "semantic_resolution_contract_digest",
        semantic_resolution_digest,
    );
    for value in &scan_options.exclude_dir_names {
        hash_index_contract_value(&mut hasher, "exclude_dir_name", value);
    }
    for value in &scan_options.exclude_dir_suffixes {
        hash_index_contract_value(&mut hasher, "exclude_dir_suffix", value);
    }
    for value in &scan_options.exclude_path_prefixes {
        hash_index_contract_value(&mut hasher, "exclude_path_prefix", value);
    }
    for (selector, language) in &scan_options.language_overrides {
        hash_index_contract_value(&mut hasher, "language_override_selector", selector);
        hash_index_contract_value(&mut hasher, "language_override_target", language);
    }
    hash_index_contract_value(
        &mut hasher,
        "text_index_max_bytes",
        &text_options.max_bytes.to_string(),
    );
    #[cfg(feature = "optional-parser-supervisor")]
    hash_index_contract_value(
        &mut hasher,
        "optional_parser_selection",
        optional_parser_selection
            .selection_key()
            .map_or("inactive", |selection| selection.as_str()),
    );
    hasher.finalize().to_hex().to_string()
}

/// Recheck current policy and source before making staged rows visible.
#[cfg(test)]
fn revalidate_index_publication_inputs_controlled(
    store: &AtlasStore,
    plan: &ScanRuntimePlan,
    expected_purpose_import_fingerprint: Option<&str>,
    control: &IndexWorkControl,
) -> Result<(), CliError> {
    revalidate_index_publication_inputs_controlled_with_limits(
        store,
        plan,
        expected_purpose_import_fingerprint,
        control,
        PurposeImportLimits::default(),
    )
}

/// Recheck publication inputs under explicit purpose limits used by focused tests.
#[cfg(test)]
fn revalidate_index_publication_inputs_controlled_with_limits(
    store: &AtlasStore,
    plan: &ScanRuntimePlan,
    expected_purpose_import_fingerprint: Option<&str>,
    control: &IndexWorkControl,
    purpose_limits: PurposeImportLimits,
) -> Result<(), CliError> {
    let staged_nodes = store
        .load_nodes()?
        .into_iter()
        .map(|indexed| indexed.node)
        .collect::<Vec<_>>();
    revalidate_staged_publication_inputs_controlled_with_limits(
        plan,
        &staged_nodes,
        expected_purpose_import_fingerprint,
        None,
        control,
        purpose_limits,
    )
}

/// Recheck policy and exact source against one off-writer publication batch.
fn revalidate_staged_publication_inputs_controlled(
    plan: &ScanRuntimePlan,
    staged_nodes: &[Node],
    expected_purpose_import_fingerprint: Option<&str>,
    control: &IndexWorkControl,
) -> Result<(), CliError> {
    revalidate_staged_publication_inputs_controlled_with_limits(
        plan,
        staged_nodes,
        expected_purpose_import_fingerprint,
        None,
        control,
        PurposeImportLimits::default(),
    )
}

/// Recheck a full scan while reusing purpose rows from exact unchanged source nodes.
fn revalidate_staged_publication_inputs_with_purpose_snapshot(
    plan: &ScanRuntimePlan,
    staged_nodes: &[Node],
    purpose_import: Option<&PurposeImportSnapshot>,
    control: &IndexWorkControl,
) -> Result<(), CliError> {
    revalidate_staged_publication_inputs_controlled_with_limits(
        plan,
        staged_nodes,
        purpose_import.map(|snapshot| snapshot.fingerprint.as_str()),
        purpose_import.map(|snapshot| snapshot.records.as_slice()),
        control,
        PurposeImportLimits::default(),
    )
}

/// Recheck a staged batch under explicit purpose-input limits used by tests.
fn revalidate_staged_publication_inputs_controlled_with_limits(
    plan: &ScanRuntimePlan,
    staged_nodes: &[Node],
    expected_purpose_import_fingerprint: Option<&str>,
    reusable_purpose_records: Option<&[atlas_map::ImportedPurposeRecord]>,
    control: &IndexWorkControl,
    purpose_limits: PurposeImportLimits,
) -> Result<(), CliError> {
    control.check(IndexWorkStage::Publication)?;
    let current_plan = plan
        .reload_controlled_with_limits(control, purpose_limits)
        .map_err(|source| publication_input_error(&plan.root, source))?;
    control.check(IndexWorkStage::Publication)?;
    let staged_fingerprint = plan.publication_contract_fingerprint();
    let current_fingerprint = current_plan.publication_contract_fingerprint();
    if staged_fingerprint != current_fingerprint {
        return Err(verification_incomplete(
            &plan.root,
            IndexVerificationReason::PublicationContractMismatch,
            &CliError::InvalidInput(
                "derived index policy changed while publication was being built; retry the refresh"
                    .to_string(),
            ),
        ));
    }
    let current_nodes = scan_repo_controlled(
        &current_plan.root,
        &current_plan.scan_options,
        ScanLimits::default(),
        control,
    )
    .map_err(|source| source_inspection_error(&current_plan.root, source))?;
    verify_source_nodes_match(&current_plan.root, &current_nodes, staged_nodes)?;
    if let Some(expected_fingerprint) = expected_purpose_import_fingerprint {
        let current_fingerprint = if let Some(records) = reusable_purpose_records {
            current_plan
                .purpose_import_fingerprint_for_records_controlled_with_limits(
                    records,
                    control,
                    purpose_limits,
                )
                .map_err(|source| publication_input_error(&plan.root, source))?
        } else {
            current_plan
                .purpose_import_snapshot_controlled_with_limits(
                    &current_nodes,
                    control,
                    purpose_limits,
                )
                .map_err(|source| publication_input_error(&plan.root, source))?
                .fingerprint
        };
        if current_fingerprint != expected_fingerprint {
            return Err(verification_incomplete(
                &plan.root,
                IndexVerificationReason::PublicationContractMismatch,
                &CliError::InvalidInput(
                    "purpose-import inputs changed while publication was being built; retry the refresh"
                        .to_string(),
                ),
            ));
        }
    }
    control.check(IndexWorkStage::Publication)?;
    Ok(())
}

/// Preserve typed work failures while adapting authored-input uncertainty.
fn publication_input_error(root: &Path, source: CliError) -> CliError {
    match source {
        source @ CliError::IndexWork(_) => source,
        other => verification_incomplete(root, IndexVerificationReason::PolicyUnavailable, &other),
    }
}

/// Preserve typed work failures while adapting ordinary scan uncertainty.
fn source_inspection_error(root: &Path, source: FsError) -> CliError {
    let unavailable_source_root =
        fs_error_is_root_unavailable(&source, root).then(|| root.to_path_buf());
    match source {
        FsError::IndexWork(failure) => failure.into(),
        FsError::RepositoryBoundary { .. } => {
            CliError::VerificationIncomplete(Box::new(IndexVerificationIncomplete {
                unavailable_source_root,
                policy_work_limit: None,
                project_root: lossless_project_root_display(root),
                worktree: None,
                status: IndexReadStatus::VerificationIncomplete,
                reason: IndexVerificationReason::PolicyUnavailable,
                scope: IndexRefreshScope::Full,
                message: source.to_string(),
            }))
        }
        other => CliError::VerificationIncomplete(Box::new(IndexVerificationIncomplete {
            unavailable_source_root,
            policy_work_limit: None,
            project_root: lossless_project_root_display(root),
            worktree: None,
            status: IndexReadStatus::VerificationIncomplete,
            reason: IndexVerificationReason::SourceInspectionFailed,
            scope: IndexRefreshScope::Full,
            message: other.to_string(),
        })),
    }
}

/// Commit only after the shared work boundary still permits publication.
fn complete_index_publication(
    publication: IndexPublicationGuard<'_>,
    control: &IndexWorkControl,
) -> Result<(), CliError> {
    control.check(IndexWorkStage::Publication)?;
    publication.complete_controlled(Some(control))?;
    Ok(())
}

/// Add one unambiguous field/value pair to a derived-index fingerprint.
fn hash_index_contract_value(hasher: &mut Hasher, field: &str, value: &str) {
    hasher.update(field.as_bytes());
    hasher.update(&[0]);
    hasher.update(value.as_bytes());
    hasher.update(&[0xff]);
}

/// Add one native path to a fingerprint without a lossy text projection.
fn hash_index_contract_native_path(hasher: &mut Hasher, field: &str, path: &Path) {
    hasher.update(field.as_bytes());
    hasher.update(&[0]);
    hasher.update(path.as_os_str().as_encoded_bytes());
    hasher.update(&[0xff]);
}

/// Convert a policy/root preflight failure into a non-destructive read refusal.
fn verification_incomplete(
    root: &Path,
    reason: IndexVerificationReason,
    source: &CliError,
) -> CliError {
    CliError::VerificationIncomplete(Box::new(IndexVerificationIncomplete {
        unavailable_source_root: error_is_root_unavailable(source, root)
            .then(|| root.to_path_buf()),
        policy_work_limit: None,
        project_root: lossless_project_root_display(root),
        worktree: None,
        status: IndexReadStatus::VerificationIncomplete,
        reason,
        scope: IndexRefreshScope::Full,
        message: source.to_string(),
    }))
}

/// Refuse publication when source bytes no longer match their staged node.
fn source_changed_during_derivation(root: &Path, path: &str) -> CliError {
    CliError::RefreshRequired(Box::new(IndexRefreshRequired {
        project_root: lossless_project_root_display(root),
        worktree: None,
        status: IndexReadStatus::RefreshRequired,
        reason: IndexRefreshReason::SourceChanged,
        scope: IndexRefreshScope::Full,
        changed: 1,
        added: 0,
        removed: 0,
        modified: 1,
        sample_paths: vec![path.to_string()],
    }))
}

impl<'a> PurposeInputReader<'a> {
    /// Create one reader whose cancellation and limits belong to the scan operation.
    fn new(
        plan: &ScanRuntimePlan,
        control: &'a IndexWorkControl,
        limits: PurposeImportLimits,
    ) -> Self {
        let mut complete_paths = BTreeSet::new();
        if let Some(path) = &plan.selected_config_path {
            complete_paths.insert(path.clone());
        }
        if let Some(config) = &plan.config {
            complete_paths.insert(config.map_path.clone());
            complete_paths.insert(config.nonsource_files_path.clone());
        }
        Self::for_complete_paths(
            control,
            limits,
            complete_paths,
            plan.config.as_ref().map_or_else(
                || ".purpose".to_string(),
                |config| config.purpose_filename().to_string(),
            ),
        )
    }

    /// Create a bounded reader before a complete runtime plan is available.
    fn for_complete_paths(
        control: &'a IndexWorkControl,
        limits: PurposeImportLimits,
        complete_paths: BTreeSet<PathBuf>,
        purpose_filename: String,
    ) -> Self {
        Self {
            control,
            limits,
            complete_paths,
            purpose_filename,
            complete_digests: BTreeMap::new(),
        }
    }

    /// Read one UTF-8 input, treating non-UTF-8 source headers as purpose-free.
    fn read_text(&mut self, path: &Path) -> Result<String, CliError> {
        self.control.check(IndexWorkStage::Publication)?;
        let is_complete = self.complete_paths.contains(path)
            || path
                .file_name()
                .is_some_and(|name| name == self.purpose_filename.as_str());
        let file_limit = if is_complete {
            self.limits.complete_file_bytes
        } else {
            self.limits.header_bytes
        };
        let mut file = fs::File::open(path).map_err(|source| CliError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let bytes = self.read_bytes(path, &mut file, file_limit, is_complete)?;
        if is_complete {
            self.complete_digests.insert(
                path.to_path_buf(),
                blake3::hash(&bytes).to_hex().to_string(),
            );
        }
        match String::from_utf8(bytes) {
            Ok(content) => Ok(content),
            Err(source) if !is_complete && source.utf8_error().error_len().is_some() => {
                Ok(String::new())
            }
            Err(source) if !is_complete && source.utf8_error().error_len().is_none() => {
                let valid_up_to = source.utf8_error().valid_up_to();
                String::from_utf8(source.into_bytes()[..valid_up_to].to_vec()).map_err(|source| {
                    CliError::InvalidInput(format!(
                        "purpose header input is not valid UTF-8 for {}: {source}",
                        normalize_native_path_display(path)
                    ))
                })
            }
            Err(source) => Err(CliError::InvalidInput(format!(
                "purpose input is not valid UTF-8 for {}: {source}",
                normalize_native_path_display(path)
            ))),
        }
    }

    /// Read bytes with inter-chunk cancellation and aggregate accounting.
    fn read_bytes<R: Read>(
        &mut self,
        path: &Path,
        reader: &mut R,
        file_limit: u64,
        require_complete: bool,
    ) -> Result<Vec<u8>, CliError> {
        let initial_capacity = usize::try_from(file_limit)
            .unwrap_or(usize::MAX)
            .min(CONTROLLED_SOURCE_READ_BUFFER_BYTES);
        let mut bytes = Vec::with_capacity(initial_capacity);
        let mut buffer = [0_u8; CONTROLLED_SOURCE_READ_BUFFER_BYTES];
        loop {
            self.control.check(IndexWorkStage::Publication)?;
            let file_bytes = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
            let remaining = file_limit.saturating_sub(file_bytes);
            if remaining == 0 {
                if !require_complete {
                    break;
                }
                let read = reader
                    .read(&mut buffer[..1])
                    .map_err(|source| CliError::Io {
                        path: path.to_path_buf(),
                        source,
                    })?;
                if read == 0 {
                    break;
                }
                return Err(IndexWorkFailure::resource_limit(
                    IndexWorkStage::Publication,
                    IndexWorkResource::PurposeBytes,
                    file_limit,
                    file_limit.saturating_add(1),
                )
                .into());
            }
            let read_limit = usize::try_from(remaining)
                .unwrap_or(usize::MAX)
                .min(buffer.len());
            let read = reader
                .read(&mut buffer[..read_limit])
                .map_err(|source| CliError::Io {
                    path: path.to_path_buf(),
                    source,
                })?;
            if read == 0 {
                break;
            }
            self.control.consume_purpose_bytes(
                self.limits.total_bytes,
                u64::try_from(read).unwrap_or(u64::MAX),
            )?;
            bytes.extend_from_slice(&buffer[..read]);
        }
        self.control.check(IndexWorkStage::Publication)?;
        Ok(bytes)
    }

    /// Return the digest of one complete input already read through this boundary.
    fn complete_digest(&self, path: &Path) -> Option<&str> {
        self.complete_digests.get(path).map(String::as_str)
    }
}

impl ScanRuntimePlan {
    /// Resolve scan policy for one project path.
    pub(crate) fn for_path(
        config_path: Option<&Path>,
        path: &Path,
        text_index_max_bytes: Option<u64>,
    ) -> Result<Self, CliError> {
        let control = standalone_index_work_control();
        Self::for_path_controlled(config_path, path, text_index_max_bytes, &control)
    }

    /// Resolve scan policy through the operation-owned bounded config reader.
    pub(crate) fn for_path_controlled(
        config_path: Option<&Path>,
        path: &Path,
        text_index_max_bytes: Option<u64>,
        control: &IndexWorkControl,
    ) -> Result<Self, CliError> {
        Self::for_path_controlled_with_limits(
            config_path,
            path,
            text_index_max_bytes,
            control,
            PurposeImportLimits::default(),
        )
    }

    /// Resolve scan policy under explicit authored-input limits used by focused tests.
    fn for_path_controlled_with_limits(
        config_path: Option<&Path>,
        path: &Path,
        text_index_max_bytes: Option<u64>,
        control: &IndexWorkControl,
        purpose_limits: PurposeImportLimits,
    ) -> Result<Self, CliError> {
        control.check(IndexWorkStage::Publication)?;
        let root = canonical_source_project_root(path)?;
        let selected_config_path = selected_scan_import_config_path(config_path, &root)?;
        let config = if let Some(path) = selected_config_path.as_deref() {
            let mut complete_paths = BTreeSet::new();
            complete_paths.insert(path.to_path_buf());
            let mut reader = PurposeInputReader::for_complete_paths(
                control,
                purpose_limits,
                complete_paths,
                ".purpose".to_string(),
            );
            let text = reader.read_text(path)?;
            let config = load_atlas_config_from_text(path, &text)?;
            let config_root = canonical_project_root(&config.root)?;
            if config_root != root {
                return Err(config_root_mismatch_error(path, &config_root, &root));
            }
            Some(config)
        } else {
            None
        };
        control.check(IndexWorkStage::Publication)?;
        let scan_options = config.as_ref().map_or_else(
            ScanOptions::default,
            atlas_map::AtlasMapConfig::scan_options,
        );
        let text_options = text_index_options(config.as_ref(), text_index_max_bytes);
        #[cfg(feature = "optional-parser-supervisor")]
        let optional_parser_selection =
            OptionalParserPackLifecycle::new(&root, None)?.derive_project_selection()?;
        #[cfg(feature = "optional-parser-supervisor")]
        let scan_options = {
            let mut scan_options = scan_options;
            scan_options.admit_optional_languages =
                optional_parser_selection.selection_key().is_some();
            scan_options
        };
        Ok(Self {
            root,
            config,
            selected_config_path,
            config_path_override: config_path.map(Path::to_path_buf),
            scan_options,
            text_options,
            text_index_max_bytes_override: text_index_max_bytes,
            #[cfg(feature = "optional-parser-supervisor")]
            optional_parser_selection,
        })
    }

    /// Reload the effective filesystem and text policy from current local state.
    #[cfg(test)]
    fn reload(&self) -> Result<Self, CliError> {
        Self::for_path(
            self.config_path_override.as_deref(),
            &self.root,
            self.text_index_max_bytes_override,
        )
    }

    /// Reload effective policy through the operation-owned bounded input reader.
    fn reload_controlled(&self, control: &IndexWorkControl) -> Result<Self, CliError> {
        self.reload_controlled_with_limits(control, PurposeImportLimits::default())
    }

    /// Reload effective policy under explicit authored-input limits used by focused tests.
    fn reload_controlled_with_limits(
        &self,
        control: &IndexWorkControl,
        purpose_limits: PurposeImportLimits,
    ) -> Result<Self, CliError> {
        Self::for_path_controlled_with_limits(
            self.config_path_override.as_deref(),
            &self.root,
            self.text_index_max_bytes_override,
            control,
            purpose_limits,
        )
    }

    /// Hash the durable parser and configured source/index policy contract.
    ///
    /// Request-scoped text limits control one scan or watcher operation but do
    /// not become project compatibility state that later reads must repeat.
    fn publication_contract_fingerprint(&self) -> String {
        let configured_text_options = text_index_options(self.config.as_ref(), None);
        index_derivation_fingerprint(
            &self.scan_options,
            configured_text_options,
            #[cfg(feature = "optional-parser-supervisor")]
            &self.optional_parser_selection,
        )
    }

    /// Capture every purpose input from one existing controlled repository scan.
    fn purpose_import_snapshot_controlled(
        &self,
        nodes: &[Node],
        control: &IndexWorkControl,
    ) -> Result<PurposeImportSnapshot, CliError> {
        self.purpose_import_snapshot_controlled_with_limits(
            nodes,
            control,
            PurposeImportLimits::default(),
        )
    }

    /// Capture purpose inputs under explicit limits used by focused tests.
    fn purpose_import_snapshot_controlled_with_limits(
        &self,
        nodes: &[Node],
        control: &IndexWorkControl,
        limits: PurposeImportLimits,
    ) -> Result<PurposeImportSnapshot, CliError> {
        control.check(IndexWorkStage::Publication)?;
        let mut hasher = Hasher::new();
        hash_index_contract_value(&mut hasher, "purpose_import_version", "2");
        let Some(config) = self.config.as_ref() else {
            hash_index_contract_value(&mut hasher, "selected_config", "absent");
            return Ok(PurposeImportSnapshot {
                records: Vec::new(),
                fingerprint: hasher.finalize().to_hex().to_string(),
            });
        };
        let selected_config_path = self.selected_config_path.as_deref().ok_or_else(|| {
            CliError::InvalidInput(
                "purpose import has normalized configuration without a selected config path"
                    .to_string(),
            )
        })?;
        if u64::try_from(nodes.len()).unwrap_or(u64::MAX) > limits.records {
            return Err(IndexWorkFailure::resource_limit(
                IndexWorkStage::Publication,
                IndexWorkResource::PurposeRecords,
                limits.records,
                u64::try_from(nodes.len()).unwrap_or(u64::MAX),
            )
            .into());
        }
        let mut reader = PurposeInputReader::new(self, control, limits);
        hash_publication_input_file_controlled(
            &mut hasher,
            "selected_config",
            selected_config_path,
            &mut reader,
        )?;
        let records = atlas_map::imported_purpose_records_from_nodes(config, nodes, &mut |path| {
            reader.read_text(path)
        })?;
        let fingerprint = finish_purpose_import_fingerprint_controlled(
            &mut hasher,
            config,
            &records,
            &mut reader,
            control,
            limits,
        )?;
        Ok(PurposeImportSnapshot {
            records,
            fingerprint,
        })
    }

    /// Recheck external purpose inputs while reusing records from exact unchanged source nodes.
    fn purpose_import_fingerprint_for_records_controlled_with_limits(
        &self,
        records: &[atlas_map::ImportedPurposeRecord],
        control: &IndexWorkControl,
        limits: PurposeImportLimits,
    ) -> Result<String, CliError> {
        control.check(IndexWorkStage::Publication)?;
        let mut hasher = Hasher::new();
        hash_index_contract_value(&mut hasher, "purpose_import_version", "2");
        let Some(config) = self.config.as_ref() else {
            hash_index_contract_value(&mut hasher, "selected_config", "absent");
            return Ok(hasher.finalize().to_hex().to_string());
        };
        let selected_config_path = self.selected_config_path.as_deref().ok_or_else(|| {
            CliError::InvalidInput(
                "purpose import has normalized configuration without a selected config path"
                    .to_string(),
            )
        })?;
        let mut reader = PurposeInputReader::new(self, control, limits);
        hash_publication_input_file_controlled(
            &mut hasher,
            "selected_config",
            selected_config_path,
            &mut reader,
        )?;
        finish_purpose_import_fingerprint_controlled(
            &mut hasher,
            config,
            records,
            &mut reader,
            control,
            limits,
        )
    }
}

/// Finish one purpose-import fingerprint from already normalized source records.
fn finish_purpose_import_fingerprint_controlled(
    hasher: &mut Hasher,
    config: &atlas_map::AtlasMapConfig,
    records: &[atlas_map::ImportedPurposeRecord],
    reader: &mut PurposeInputReader<'_>,
    control: &IndexWorkControl,
    limits: PurposeImportLimits,
) -> Result<String, CliError> {
    let record_count = u64::try_from(records.len()).unwrap_or(u64::MAX);
    if record_count > limits.records {
        return Err(IndexWorkFailure::resource_limit(
            IndexWorkStage::Publication,
            IndexWorkResource::PurposeRecords,
            limits.records,
            record_count,
        )
        .into());
    }
    hash_publication_input_file_controlled(hasher, "legacy_map", &config.map_path, reader)?;
    hash_publication_input_file_controlled(
        hasher,
        "nonsource_purposes",
        &config.nonsource_files_path,
        reader,
    )?;
    for record in records {
        control.check(IndexWorkStage::Publication)?;
        hash_index_contract_value(hasher, "purpose_path", &record.path);
        hash_index_contract_value(hasher, "purpose_summary", &record.summary);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

/// Resolve the exact config file selected for a scan plan without loading it.
fn selected_scan_import_config_path(
    config_path: Option<&Path>,
    root: &Path,
) -> Result<Option<PathBuf>, CliError> {
    if let Some(config_path) = config_path {
        return absolute_path(config_path).map(Some);
    }
    Ok(config_candidates_for_root(root)
        .into_iter()
        .find(|candidate| candidate.exists()))
}

/// Bind one optional file's identity and exact bytes to publication input state.
fn hash_publication_input_file_controlled(
    hasher: &mut Hasher,
    role: &str,
    path: &Path,
    reader: &mut PurposeInputReader<'_>,
) -> Result<(), CliError> {
    hash_index_contract_native_path(hasher, role, path);
    if !path.exists() {
        hash_index_contract_value(hasher, "input_state", "missing");
        return Ok(());
    }
    if reader.complete_digest(path).is_none() {
        let _ = reader.read_text(path)?;
    }
    let digest = reader.complete_digest(path).ok_or_else(|| {
        CliError::InvalidInput(format!(
            "purpose publication input was not read completely: {}",
            normalize_native_path_display(path)
        ))
    })?;
    hash_index_contract_value(hasher, "input_state", "present");
    hash_index_contract_value(hasher, "input_digest", digest);
    Ok(())
}

/// Scan command report shared by CLI and MCP adapters.
#[derive(Debug, Serialize)]
pub(crate) struct ScanReport {
    /// Repository overview after scan.
    pub(crate) overview: Overview,
    /// Legacy purpose records imported into the current index.
    pub(crate) purpose_import: PurposeImportReport,
    /// Persisted text search index report.
    pub(crate) text_index: TextIndexReport,
    /// Structural summaries refreshed for declaration-light files.
    pub(crate) structural_summaries: StructuralSummaryReport,
    /// Symbol graph build report.
    pub(crate) symbols: SymbolBuildReport,
}

/// Legacy purpose import counts from a scan.
#[derive(Debug, Default, Serialize)]
pub(crate) struct PurposeImportReport {
    /// Purpose records imported into indexed nodes.
    pub(crate) imported: usize,
    /// Legacy purpose records skipped because the path is no longer indexed.
    pub(crate) skipped_stale: usize,
    /// Legacy purpose records skipped because a curated purpose already exists.
    pub(crate) skipped_existing: usize,
}

/// Options for the first-run initialization bootstrap.
pub(crate) struct InitBootstrapOptions {
    /// Skip the scan/index phase.
    pub(crate) no_scan: bool,
    /// Force a scan even when future freshness checks would skip it.
    pub(crate) force_rescan: bool,
    /// Optional text index byte limit override.
    pub(crate) text_index_max_bytes: Option<u64>,
}

/// Project initialization phase status.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum InitPhaseStatus {
    /// Resource was created during this run.
    Created,
    /// Resource already existed before this run.
    Exists,
    /// Resource was verified or phase completed.
    Verified,
    /// Phase was explicitly skipped.
    Skipped,
    /// Phase failed before the report could finish.
    Failed,
}

/// First-run init report shared by CLI and MCP adapters.
#[derive(Debug, Serialize)]
pub(crate) struct InitSetupReport {
    /// Whether every init phase completed successfully.
    pub(crate) ok: bool,
    /// Canonical project root initialized by this command.
    pub(crate) root: Option<String>,
    /// Project-local directory status.
    pub(crate) project_dir: InitPathStatus,
    /// Project-local config status.
    pub(crate) config: InitPathStatus,
    /// Project-local non-source registry status.
    pub(crate) nonsource_files: InitPathStatus,
    /// Durable `SQLite` DB status.
    pub(crate) db: InitPathStatus,
    /// Generated host MCP config files.
    pub(crate) host_configs: Vec<InitHostConfigStatus>,
    /// Scan/index phase result.
    pub(crate) scan: InitScanPhase,
    /// Registered-worktree hydration result when alias init selected one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) hydration: Option<InitHydrationPhase>,
    /// Agent harness purpose curation handoff.
    pub(crate) purpose_handoff: PurposeCuratorHandoff,
    /// Human/agent next steps.
    pub(crate) next_steps: Vec<String>,
}

/// Status for one path managed by init.
#[derive(Debug, Serialize)]
pub(crate) struct InitPathStatus {
    /// Path status.
    pub(crate) status: InitPhaseStatus,
    /// Lossless UTF-8 path, when one is available.
    pub(crate) path: Option<String>,
}

/// Status for one generated host integration config.
#[derive(Debug, Serialize)]
pub(crate) struct InitHostConfigStatus {
    /// Harness/config shape name.
    pub(crate) harness: &'static str,
    /// File status.
    pub(crate) status: InitPhaseStatus,
    /// Lossless UTF-8 path, when one is available.
    pub(crate) path: Option<String>,
    /// Error text when this host config could not be generated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) error: Option<String>,
}

/// Scan/index phase result for init.
#[derive(Debug, Serialize)]
pub(crate) struct InitScanPhase {
    /// Scan phase status.
    pub(crate) status: InitPhaseStatus,
    /// Whether scan was requested by this run.
    pub(crate) requested: bool,
    /// Whether force-rescan was requested.
    pub(crate) force_rescan: bool,
    /// Scan report when the scan ran.
    pub(crate) report: Option<ScanReport>,
    /// Error text when the scan/index phase failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) error: Option<String>,
    /// Exact document error details when extraction blocked publication.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) document_failure: Option<crate::document_failure::DocumentFailureDetail>,
}

/// Registered-worktree initialization source state.
#[derive(Debug, Serialize)]
pub(crate) struct InitHydrationPhase {
    /// Whether a reusable control baseline was activated, skipped, or rejected.
    pub(crate) status: InitHydrationStatus,
    /// Canonical control root evaluated as the optional source.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) source_root: Option<String>,
    /// Source control-atlas identity when hydration succeeded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) source_project_instance_id: Option<String>,
    /// New independently writable target-atlas identity when hydration succeeded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) target_project_instance_id: Option<String>,
    /// Detached baseline generation when hydration succeeded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) baseline_generation: Option<u64>,
    /// Complete target generation activated after reconciliation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reconciled_generation: Option<u64>,
    /// Visible reason ordinary initialization was used instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) fallback_reason: Option<String>,
}

/// Stable worktree hydration outcomes exposed by init.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum InitHydrationStatus {
    /// The existing valid worktree atlas was preserved.
    Existing,
    /// A control-atlas baseline was reconciled and activated.
    Hydrated,
    /// Ordinary init completed after hydration was unavailable or unsafe.
    Fallback,
}

/// Purpose curation handoff for agent/plugin harnesses.
#[derive(Debug, Serialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "serialized host policy exposes independent capabilities and guarantees"
)]
pub(crate) struct PurposeCuratorHandoff {
    /// Whether this report is intended for an agent harness.
    pub(crate) agent_harness_expected: bool,
    /// Curator execution is owned by the agent host, never the Rust server.
    pub(crate) execution_owner: &'static str,
    /// Recommended host-relative reliable subagent tier selection.
    pub(crate) recommended_subagent_reasoning: &'static str,
    /// Whether the current main agent may process the same bounded batch.
    pub(crate) main_agent_fallback: bool,
    /// Explicitly records that `ProjectAtlas` did not spawn a host agent.
    pub(crate) server_started_curator: bool,
    /// Successful maintenance should not add ordinary conversation output.
    pub(crate) silent_on_success: bool,
    /// Purpose queue page for initial curation.
    pub(crate) queue: PurposeCurationPage,
    /// Handoff instructions for plugin/agent harnesses.
    pub(crate) instructions: Vec<String>,
}

/// Return a canonical absolute project root.
pub(crate) fn canonical_project_root(root: &Path) -> Result<PathBuf, CliError> {
    root.canonicalize().map_err(|source| CliError::Io {
        path: root.to_path_buf(),
        source,
    })
}

/// Return a lossless UTF-8 display for one existing canonical project root.
pub(crate) fn lossless_project_root_display(root: &Path) -> Option<String> {
    CanonicalProjectRoot::from_path(root)
        .ok()
        .and_then(|root| root.display_string().ok())
}

/// Return a lossless UTF-8 display for one native path.
pub(crate) fn lossless_native_path_display(path: &Path) -> Option<String> {
    projectatlas_core::lossless_native_path_display(path).ok()
}

/// Return one exact source root from structural Git or non-Git evidence.
pub(crate) fn canonical_source_project_root(root: &Path) -> Result<PathBuf, CliError> {
    match projectatlas_fs::worktree::discover_repository_structure(root)? {
        RepositoryStructure::NonGit { selected_root } => Ok(selected_root),
        RepositoryStructure::Git(repository) => match repository.selection {
            GitRepositorySelection::Worktree { root, .. }
            | GitRepositorySelection::CommonManager {
                source_selection: GitManagerSourceSelection::Unambiguous { root },
            } => Ok(root),
            GitRepositorySelection::CommonManager { .. } => Err(CliError::WorktreeRequired(
                Box::new(ProjectWorktreeRequired {
                    project_root: lossless_project_root_display(&repository.common_directory),
                    status: IndexReadStatus::WorktreeRequired,
                }),
            )),
        },
        RepositoryStructure::InvalidGit {
            selected_root,
            issue,
        } => Err(CliError::InvalidInput(format!(
            "invalid structural Git evidence for '{}': {:?} at '{}'",
            normalize_native_path_display(selected_root),
            issue.kind,
            normalize_native_path_display(issue.path)
        ))),
    }
}

/// Return a typed, non-mutating first-use handoff for one selected root.
pub(crate) fn index_init_required(root: &Path, database: &Path) -> CliError {
    CliError::InitRequired(Box::new(IndexInitRequired {
        project_root: lossless_project_root_display(root),
        database: lossless_native_path_display(database),
        worktree: None,
        status: IndexReadStatus::InitRequired,
    }))
}

/// Load map configuration for purpose import during scan.
pub(crate) fn load_scan_import_config(
    config_path: Option<&Path>,
    scan_path: &Path,
) -> Result<Option<atlas_map::AtlasMapConfig>, CliError> {
    if let Some(config_path) = config_path {
        return Ok(Some(load_atlas_config(Some(config_path))?));
    }
    let project_config = scan_path.join(".projectatlas").join("config.toml");
    if project_config.exists() {
        return Ok(Some(load_atlas_config(Some(&project_config))?));
    }
    let flat_config = scan_path.join("projectatlas.toml");
    if flat_config.exists() {
        return Ok(Some(load_atlas_config(Some(&flat_config))?));
    }
    Ok(None)
}

/// Admit automatic database files before any SQLite access.
///
/// SQLite read-only opens can initialize SHM, so admission precedes every open.
pub(crate) fn preflight_managed_database(
    path: &Path,
    root: &Path,
) -> Result<Option<crate::project_state::ProjectStateGuard>, CliError> {
    crate::project_state::ProjectStateGuard::preflight_database_path(path, root).map_err(|source| {
        CliError::Io {
            path: path.to_path_buf(),
            source,
        }
    })
}

/// Use the admitted SQLite cohort while preserving unrelated explicit bindings.
pub(crate) fn admitted_database_path<'a>(
    path: &'a Path,
    admission: Option<&'a crate::project_state::ProjectStateGuard>,
) -> &'a Path {
    admission
        .and_then(crate::project_state::ProjectStateGuard::sqlite_path)
        .unwrap_or(path)
}

/// Admit reset's namespace without opening a possibly corrupt database.
pub(crate) fn preflight_managed_reset(
    path: &Path,
    root: &Path,
) -> Result<Option<crate::project_state::ProjectStateGuard>, CliError> {
    crate::project_state::ProjectStateGuard::preflight_database_reset_path(path, root).map_err(
        |source| CliError::Io {
            path: path.to_path_buf(),
            source,
        },
    )
}

/// Open or create a durable index bound to one selected project root.
pub(crate) fn open_atlas_store_for_project(
    path: &Path,
    root: &Path,
) -> Result<AtlasStore, CliError> {
    open_atlas_store_for_project_with_location_validator(path, root, validate_database_location)
}

/// Open the exact current checkout for authored writes, without creating or migrating it.
pub(crate) fn open_current_store(path: &Path, root: &Path) -> Result<AtlasStore, CliError> {
    let admission = preflight_managed_database(path, root)?;
    let path = admitted_database_path(path, admission.as_ref());
    AtlasStore::open_current_for_project(path, root).map_err(project_store_error)
}

/// Open initialized storage without permitting absent or empty schema creation.
pub(crate) fn open_existing_atlas_store_for_project(
    path: &Path,
    root: &Path,
) -> Result<AtlasStore, CliError> {
    let admission = preflight_managed_database(path, root)?;
    let path = admitted_database_path(path, admission.as_ref());
    AtlasStore::open_existing_for_project(path, root).map_err(|source| {
        if matches!(source, projectatlas_db::DbError::InitializationRequired) {
            index_init_required(root, path)
        } else {
            project_store_error(source)
        }
    })
}

/// Validate storage before creating the database parent and opening the store.
fn open_atlas_store_for_project_with_location_validator<F>(
    path: &Path,
    root: &Path,
    validate_location: F,
) -> Result<AtlasStore, CliError>
where
    F: FnOnce(&Path) -> projectatlas_db::DbResult<()>,
{
    let admission = preflight_managed_database(path, root)?;
    let path = admitted_database_path(path, admission.as_ref());
    validate_location(path).map_err(project_store_error)?;
    ensure_parent_dir(path)?;
    AtlasStore::open_for_project(path, root).map_err(project_store_error)
}

/// Open a current durable index read snapshot bound to one selected root.
pub(crate) fn open_atlas_store_read_only_for_project(
    path: &Path,
    root: &Path,
) -> Result<AtlasStore, CliError> {
    let admission = preflight_managed_database(path, root)?;
    let path = admitted_database_path(path, admission.as_ref());
    AtlasStore::open_read_only_for_project(path, root).map_err(|source| {
        if matches!(source, projectatlas_db::DbError::InitializationRequired) {
            index_init_required(root, path)
        } else {
            project_store_error(source)
        }
    })
}

/// Preserve typed selected-root mismatch diagnostics across store adapters.
pub(crate) fn project_store_error(source: projectatlas_db::DbError) -> CliError {
    match source {
        projectatlas_db::DbError::ProjectRootMismatch {
            expected,
            found,
            identities,
        } => CliError::ProjectMismatch(Box::new(IndexProjectMismatch {
            status: IndexReadStatus::ProjectMismatch,
            worktree: None,
            selected_project_root: identities
                .as_ref()
                .and_then(|identities| identities.expected.display_string().ok()),
            indexed_project_root: identities
                .as_ref()
                .and_then(|identities| identities.found.display_string().ok()),
            diagnostic: Some(format!(
                "database project root {found:?} does not match selected root {expected:?}"
            )),
        })),
        other => CliError::Db(other),
    }
}

/// Return the config path init should preserve or create for a project root.
pub(crate) fn init_config_path(root: &Path, explicit: Option<&Path>) -> PathBuf {
    if let Some(config_path) = explicit {
        return if config_path.is_absolute() {
            config_path.to_path_buf()
        } else {
            root.join(config_path)
        };
    }
    let nested_config = root.join(".projectatlas").join("config.toml");
    if nested_config.exists() {
        return nested_config;
    }
    let flat_config = root.join("projectatlas.toml");
    if flat_config.exists() {
        return flat_config;
    }
    nested_config
}

/// Admit automatic initialization outputs before any database mutation.
pub(crate) fn preflight_generated_state(
    root: &Path,
    db_path: &Path,
    config_path: &Path,
) -> Result<crate::project_state::ProjectStateGuard, CliError> {
    crate::project_state::ProjectStateGuard::preflight(root, Some(db_path), Some(config_path))
        .map_err(|source| CliError::Io {
            path: root.join(".projectatlas"),
            source,
        })
}

/// Run the one-call first-run init bootstrap.
///
/// Automatic destinations are admitted before legacy identity repair can write.
pub(crate) fn run_init_bootstrap(
    root: &Path,
    db_path: &Path,
    config_path: Option<&Path>,
    options: &InitBootstrapOptions,
) -> Result<InitSetupReport, CliError> {
    let root = canonical_source_project_root(root)?;
    let config_file = init_config_path(&root, config_path);
    let state_guard = preflight_generated_state(&root, db_path, &config_file)?;
    let db_path = state_guard.sqlite_path().unwrap_or(db_path);
    if db_path.is_file() {
        AtlasStore::repair_missing_project_root_identity(db_path, &root)
            .map_err(project_store_error)?;
    }
    preflight_existing_project_binding(db_path, &root)?;
    let project_dir = root.join(".projectatlas");
    let nonsource_file = project_dir.join("projectatlas-nonsource-files.toon");
    let project_dir_existed = project_dir.exists();
    let config_existed = config_file.exists();
    let nonsource_existed = nonsource_file.exists();
    let db_existed = db_path.exists();

    init_project_with_config(&root, Some(&config_file))?;
    state_guard.verify().map_err(|source| CliError::Io {
        path: root.join(".projectatlas"),
        source,
    })?;
    let mut store = open_atlas_store_for_project(db_path, &root)?;

    let mut ok = true;
    let (scan_status, scan_report, scan_error, document_failure) = if options.no_scan {
        (InitPhaseStatus::Skipped, None, None, None)
    } else {
        let symbol_options = SymbolBuildOptions::new(MAX_SYMBOL_FILE_BYTES, None, None);
        let control = index_work_control(&symbol_options);
        match ScanRuntimePlan::for_path_controlled(
            config_path,
            &root,
            options.text_index_max_bytes,
            &control,
        )
        .and_then(|plan| run_scan_pipeline_controlled(&mut store, &plan, &symbol_options, &control))
        {
            Ok(report) => (InitPhaseStatus::Verified, Some(report), None, None),
            Err(error) => {
                ok = false;
                let detail = match &error {
                    CliError::Document(failure) => Some(failure.detail()),
                    _ => None,
                };
                (
                    InitPhaseStatus::Failed,
                    None,
                    Some(error.to_string()),
                    detail,
                )
            }
        }
    };

    let purpose_query = HealthQuery {
        start_index: 0,
        limit: DEFAULT_HEALTH_LIMIT,
        category: None,
        severity: None,
        path_prefix: None,
        summary_only: false,
        scope: HealthScope::purpose_default(),
    };
    let purpose_queue = purpose_curation_page(&store, &purpose_query, "project-init")?;
    let next_steps = init_next_steps(options.no_scan, scan_error.is_some(), purpose_queue.total);

    Ok(InitSetupReport {
        ok,
        root: lossless_project_root_display(&root),
        project_dir: InitPathStatus {
            status: init_path_status(project_dir_existed),
            path: lossless_native_path_display(&project_dir),
        },
        config: InitPathStatus {
            status: init_path_status(config_existed),
            path: lossless_native_path_display(&config_file),
        },
        nonsource_files: InitPathStatus {
            status: init_path_status(nonsource_existed),
            path: lossless_native_path_display(&nonsource_file),
        },
        db: InitPathStatus {
            status: init_path_status(db_existed),
            path: lossless_native_path_display(db_path),
        },
        host_configs: Vec::new(),
        scan: InitScanPhase {
            status: scan_status,
            requested: !options.no_scan,
            force_rescan: options.force_rescan,
            report: scan_report,
            error: scan_error,
            document_failure,
        },
        hydration: None,
        purpose_handoff: purpose_curator_handoff(purpose_queue),
        next_steps,
    })
}

/// Refuse an existing database binding before init writes.
///
/// The storage owner performs one read-only admission for both current native
/// identities and supported predecessor metadata. Fresh databases remain
/// available to the initializer, while the later writer still revalidates under
/// its transaction for races.
pub(crate) fn preflight_existing_project_binding(
    db_path: &Path,
    root: &Path,
) -> Result<(), CliError> {
    let admission = preflight_managed_database(db_path, root)?;
    let db_path = admitted_database_path(db_path, admission.as_ref());
    preflight_project_binding_read_only(db_path, root).map_err(project_store_error)
}

/// Return created/existing status for a path.
pub(crate) fn init_path_status(existed: bool) -> InitPhaseStatus {
    if existed {
        InitPhaseStatus::Exists
    } else {
        InitPhaseStatus::Created
    }
}

/// Return stable purpose handoff instructions for agent harnesses.
fn purpose_handoff_instructions() -> Vec<String> {
    vec![
        "If the host supports isolated subagents, delegate this actionable low-scope batch at the lowest reliable reasoning and cost tier the host supports; otherwise let the main agent process the same bounded rows without blocking navigation.".to_string(),
        "Inspect only bounded current summary, graph, outline, or exact-slice context, then copy task, work_key, and state_token into atlas_purpose_review or projectatlas purpose review --apply; never edit SQLite directly.".to_string(),
        "Skip accepted purposes unless an agent or user explicitly assigns a correction; use atlas_purpose_set or projectatlas purpose set for that deliberate correction path.".to_string(),
        "Keep successful curator maintenance out of normal conversation; ProjectAtlas reports a handoff and never claims that the Rust server spawned an agent.".to_string(),
    ]
}

/// Build one host-owned purpose-curator handoff shared by init and session brief.
pub(crate) fn purpose_curator_handoff(queue: PurposeCurationPage) -> PurposeCuratorHandoff {
    PurposeCuratorHandoff {
        agent_harness_expected: true,
        execution_owner: "agent_host",
        recommended_subagent_reasoning: PURPOSE_CURATOR_RECOMMENDED_REASONING,
        main_agent_fallback: true,
        server_started_curator: false,
        silent_on_success: true,
        queue,
        instructions: purpose_handoff_instructions(),
    }
}

/// Return concise next steps for humans and agents.
pub(crate) fn init_next_steps(
    scan_skipped: bool,
    scan_failed: bool,
    purpose_queue_total: usize,
) -> Vec<String> {
    let mut steps = Vec::new();
    if scan_skipped {
        steps.push("Run projectatlas scan when you are ready to build the deep index.".to_string());
    } else if scan_failed {
        steps.push(
            "Fix the scan/index error and rerun projectatlas init or projectatlas scan."
                .to_string(),
        );
    }
    if purpose_queue_total > 0 {
        steps.push(
            "Use the purpose_handoff queue to delegate purpose creation/correction at the lowest reliable reasoning and cost tier the host supports."
                .to_string(),
        );
    } else {
        steps.push("Purpose queue is empty for the default high-impact scope.".to_string());
    }
    steps.push("Run projectatlas overview to confirm repository orientation.".to_string());
    steps
}

/// Create the parent directory for a path when it has one.
pub(crate) fn ensure_parent_dir(path: &Path) -> Result<(), CliError> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    if parent.as_os_str().is_empty() {
        return Ok(());
    }
    fs::create_dir_all(parent).map_err(|source| CliError::Io {
        path: parent.to_path_buf(),
        source,
    })
}

/// Build the standard config/root mismatch error.
pub(crate) fn config_root_mismatch_error(
    config_path: &Path,
    config_root: &Path,
    selected_root: &Path,
) -> CliError {
    CliError::InvalidInput(format!(
        "ProjectAtlas config '{}' resolves project root '{}' outside selected project root '{}'",
        config_path.display(),
        config_root.display(),
        selected_root.display()
    ))
}

#[cfg(test)]
thread_local! {
    /// Actual legacy-candidate reads performed by this synchronous test thread.
    static LEGACY_ROOT_CANDIDATE_READS: std::cell::Cell<usize> = const {
        std::cell::Cell::new(0)
    };
}

/// Resolve a predecessor root only as a read-only discovery candidate.
///
/// Legacy metadata is a display-only recovery hint. The database-owned
/// candidate reader rejects projections without native authority before this
/// function constructs a path or probes any candidate configuration location.
fn legacy_project_root_candidate(
    db: &Path,
    _admission: Option<&crate::project_state::ProjectStateGuard>,
) -> Result<Option<PathBuf>, CliError> {
    if !db.exists() {
        return Ok(None);
    }
    #[cfg(test)]
    LEGACY_ROOT_CANDIDATE_READS.with(|count| count.set(count.get().saturating_add(1)));
    let Some(project_root) = read_legacy_project_root_candidate_read_only(db)? else {
        return Ok(None);
    };
    Ok(Some(canonical_source_project_root(Path::new(
        &project_root,
    ))?))
}

/// Resolve the default MCP project root without trusting the process cwd.
pub(crate) fn default_mcp_project_root(
    db: &Path,
    config_path: Option<&Path>,
) -> Result<PathBuf, CliError> {
    resolve_database_project_root(db, config_path, true)
}

/// Admit root discovery using selection available before SQLite metadata reads.
///
/// Explicit startup storage outside a known selected namespace is an isolated
/// operator binding. Its basename alone does not grant automatic ownership.
pub(crate) fn preflight_database_discovery(
    db: &Path,
    config_path: Option<&Path>,
    isolated_binding: bool,
) -> Result<Option<crate::project_state::ProjectStateGuard>, CliError> {
    let root = selected_database_admission_root(db, config_path, isolated_binding)?;
    preflight_managed_database(db, &root)
}

/// Select known authority from configuration/layout/cwd without SQLite metadata.
pub(crate) fn selected_database_admission_root(
    db: &Path,
    config_path: Option<&Path>,
    isolated_binding: bool,
) -> Result<PathBuf, CliError> {
    let root = if let Some(config_path) = config_path {
        load_atlas_config(Some(config_path))?.root
    } else if !isolated_binding && let Some(root) = project_root_from_db_path(db) {
        root
    } else {
        std::env::current_dir().map_err(|source| CliError::Io {
            path: PathBuf::from("."),
            source,
        })?
    };
    Ok(root)
}

/// Resolve metadata only after the implicit or explicit binding has been admitted.
fn resolve_database_project_root(
    db: &Path,
    config_path: Option<&Path>,
    isolated_binding: bool,
) -> Result<PathBuf, CliError> {
    let admission = preflight_database_discovery(db, config_path, isolated_binding)?;
    let db = admitted_database_path(db, admission.as_ref());
    if let Some(config_path) = config_path {
        // Preserve predecessor-authority refusal before configuration discovery.
        legacy_project_root_candidate(db, admission.as_ref())?;
        let config = load_atlas_config(Some(config_path))?;
        let config_root = canonical_source_project_root(&config.root)?;
        if let Some(db_root) = project_root_from_db_path(db) {
            let db_root = canonical_source_project_root(&db_root)?;
            if config_root != db_root {
                return Err(config_root_mismatch_error(
                    config_path,
                    &config_root,
                    &db_root,
                ));
            }
        }
        return Ok(config_root);
    }
    if db.exists()
        && let Some(project_root) = read_project_root_identity_read_only(db)?
    {
        return canonical_source_project_root(project_root.as_path());
    }
    if let Some(project_root) = legacy_project_root_candidate(db, admission.as_ref())? {
        return Ok(project_root);
    }
    if let Some(project_root) = project_root_from_db_path(db) {
        return canonical_source_project_root(&project_root);
    }
    let current_dir = std::env::current_dir().map_err(|source| CliError::Io {
        path: PathBuf::from("."),
        source,
    })?;
    canonical_source_project_root(&current_dir)
}

/// Resolve the default CLI project root before opening an implicit database.
pub(crate) fn default_cli_project_root(
    db: &Path,
    config_path: Option<&Path>,
    database_path_is_explicit: bool,
) -> Result<PathBuf, CliError> {
    if !database_path_is_explicit
        && config_path.is_none()
        && !db.exists()
        && let Some(project_root) = project_root_from_db_path(db)
    {
        return canonical_source_project_root(&project_root);
    }
    resolve_database_project_root(db, config_path, database_path_is_explicit)
}

/// Resolve a CLI repository-root argument, using indexed state for the default `.`.
pub(crate) fn defaultable_cli_project_root(
    path: &Path,
    db: &Path,
    config_path: Option<&Path>,
    database_path_is_explicit: bool,
) -> Result<PathBuf, CliError> {
    if path == Path::new(".") {
        return default_cli_project_root(db, config_path, database_path_is_explicit);
    }
    Ok(path.to_path_buf())
}

/// Infer a project root from a default `.projectatlas/projectatlas.db` path.
fn project_root_from_db_path(db: &Path) -> Option<PathBuf> {
    let parent = db.parent()?;
    let cache_dir_name = parent.file_name()?;
    if cache_dir_name != ".projectatlas" {
        return None;
    }
    parent
        .parent()
        .filter(|root| !root.as_os_str().is_empty())
        .map_or_else(|| Some(PathBuf::from(".")), |root| Some(root.to_path_buf()))
}

/// Load scan options for a project root from `ProjectAtlas` config when present.
pub(crate) fn scan_options_for_root(
    config_path: Option<&Path>,
    root: &Path,
) -> Result<ScanOptions, CliError> {
    Ok(load_scan_import_config(config_path, root)?
        .as_ref()
        .map_or_else(
            ScanOptions::default,
            atlas_map::AtlasMapConfig::scan_options,
        ))
}

/// Resolve text-index persistence options from command override and config.
pub(crate) fn text_index_options(
    config: Option<&atlas_map::AtlasMapConfig>,
    max_bytes_override: Option<u64>,
) -> TextIndexOptions {
    let max_bytes = max_bytes_override
        .filter(|value| *value > 0)
        .or_else(|| config.map(atlas_map::AtlasMapConfig::text_index_max_bytes))
        .unwrap_or(atlas_map::DEFAULT_TEXT_INDEX_MAX_BYTES);
    TextIndexOptions::new(max_bytes)
}

/// Capture the last complete generation used as a publication compare-and-swap anchor.
fn publication_base_generation(store: &AtlasStore) -> Result<IndexGeneration, CliError> {
    Ok(store
        .index_publication()?
        .map_or(IndexGeneration::ZERO, |publication| publication.generation))
}

/// Prepare a complete source/index batch without acquiring the `SQLite` writer.
fn stage_full_index_publication(
    store: &AtlasStore,
    plan: &ScanRuntimePlan,
    symbol_options: &SymbolBuildOptions,
    reuse_unchanged_symbols: bool,
    import_legacy_purposes: bool,
    control: &IndexWorkControl,
) -> Result<IndexPublicationBatch, CliError> {
    stage_full_index_publication_from_source(
        store,
        plan,
        symbol_options,
        reuse_unchanged_symbols,
        import_legacy_purposes,
        None,
        control,
    )
}

/// Consume operation-owned discovery when full reconciliation follows an exact assessment.
fn stage_full_index_publication_from_source(
    store: &AtlasStore,
    plan: &ScanRuntimePlan,
    symbol_options: &SymbolBuildOptions,
    reuse_unchanged_symbols: bool,
    import_legacy_purposes: bool,
    captured: Option<CapturedSourceState>,
    control: &IndexWorkControl,
) -> Result<IndexPublicationBatch, CliError> {
    if let Some(source) = &captured {
        verify_captured_source_identity(store, plan, source)?;
    }
    let base_generation = publication_base_generation(store)?;
    if let Some(source) = &captured
        && source.generation != base_generation
    {
        return Err(projectatlas_db::DbError::PublicationBaseGenerationChanged {
            expected: source.generation,
            found: base_generation,
        }
        .into());
    }
    let contract_fingerprint = plan.publication_contract_fingerprint();
    // Policy changes invalidate captured selection, not the supported full
    // reconciliation operation. Keep the original identity/generation fence,
    // then discover current nodes through the ordinary full owner.
    let captured = match captured {
        Some(source) if source.policies.is_current(&plan.root, control)? => Some(source),
        _ => None,
    };
    let (previous_hashes, previous_work) = if reuse_unchanged_symbols {
        let (hashes, work) = indexed_file_hashes(store, control)?;
        (Some(hashes), work)
    } else {
        (None, None)
    };
    let nodes = match captured {
        Some(source) => source.nodes,
        None => scan_repo_controlled(
            &plan.root,
            &plan.scan_options,
            ScanLimits::default(),
            control,
        )
        .map_err(|source| source_inspection_error(&plan.root, source))?,
    };
    let automatic_timeout = if base_generation == IndexGeneration::ZERO {
        MAX_INDEX_WORK_TIMEOUT
    } else {
        index_budget::replacement_timeout(symbol_options, &nodes, previous_work)
    };
    let stage_control = control.with_timeout_ceiling(automatic_timeout);
    let control = &stage_control;
    control.check(IndexWorkStage::Publication)?;
    let purpose_import = import_legacy_purposes
        .then(|| plan.purpose_import_snapshot_controlled(&nodes, control))
        .transpose()?;
    let protected_purpose_paths = protected_purpose_paths(&nodes, purpose_import.as_ref());
    let text_paths = nodes
        .iter()
        .filter(|node| node.kind == NodeKind::File)
        .map(|node| node.path.clone())
        .collect::<Vec<_>>();
    let mut text = stage_text_index_for_changed_paths_controlled(
        &plan.root,
        &nodes,
        plan.text_options,
        control,
    )?;
    let content_classifications = stage_file_content_classifications(&nodes, &text.rows);
    let retained_before_symbols =
        staged_publication_identity_bytes(&plan.root, &contract_fingerprint)
            .saturating_add(staged_string_bytes(&text_paths))
            .saturating_add(staged_node_bytes(&nodes))
            .saturating_add(staged_text_bytes(&text))
            .saturating_add(staged_file_content_classification_bytes(
                &content_classifications,
            ))
            .saturating_add(staged_purpose_bytes(purpose_import.as_ref()));
    let symbol_limits = document_symbol_limits(&mut text.rows, retained_before_symbols)?;
    let mut symbols = stage_symbols_for_nodes_with_limits(
        store,
        &plan.root,
        #[cfg(feature = "optional-parser-supervisor")]
        &plan.optional_parser_selection,
        &nodes,
        symbol_options,
        previous_hashes.as_ref(),
        None,
        &text.rows,
        &protected_purpose_paths,
        control,
        symbol_limits,
    )?;
    release_document_facts(&mut text.rows);
    let scan_policy = RootScanPolicy::discover(&plan.root, &plan.scan_options, control)
        .map_err(|source| source_inspection_error(&plan.root, source))?;
    let graph = graph_projection::stage_full_repository_graph_with_limit(
        store,
        &plan.root,
        base_generation,
        &nodes,
        &scan_policy,
        &symbols,
        control,
        MAX_PUBLICATION_STAGING_BYTES.saturating_sub(retained_before_symbols),
    )?;
    graph.account_source_recovery(&mut symbols.report)?;
    let structural_summaries = stage_structural_summaries_for_nodes_controlled(
        store,
        &nodes,
        &text.rows,
        Some(&symbols),
        &protected_purpose_paths,
        symbol_options.effective_workers(),
        control,
    )?;
    enforce_publication_staging_budget(
        retained_before_symbols
            .saturating_add(symbols.retained_bytes)
            .saturating_add(graph.retained_bytes())
            .saturating_add(structural_summaries.retained_bytes),
    )?;
    Ok(IndexPublicationBatch {
        automatic_timeout,
        base_generation,
        contract_fingerprint,
        root: plan.root.clone(),
        nodes: NodePublicationBatch::Full { nodes },
        purpose_import,
        text_paths,
        text,
        content_classifications,
        symbols,
        graph,
        structural_summaries,
    })
}

/// Return paths whose reviewed or built-in purpose must suppress generated suggestions.
fn protected_purpose_paths(
    nodes: &[Node],
    purpose_import: Option<&PurposeImportSnapshot>,
) -> HashSet<String> {
    let indexed_paths = nodes
        .iter()
        .map(|node| node.path.as_str())
        .collect::<HashSet<_>>();
    let mut protected = BUILTIN_PROJECTATLAS_PURPOSES
        .iter()
        .filter(|(path, _purpose)| indexed_paths.contains(*path))
        .map(|(path, _purpose)| (*path).to_string())
        .collect::<HashSet<_>>();
    if let Some(snapshot) = purpose_import {
        protected.extend(
            snapshot
                .records
                .iter()
                .filter(|record| indexed_paths.contains(record.path.as_str()))
                .map(|record| record.path.clone()),
        );
    }
    protected
}

/// Count retained node string bytes for one bounded in-memory publication batch.
fn staged_node_bytes(nodes: &[Node]) -> u64 {
    nodes.iter().fold(0_u64, |bytes, node| {
        bytes
            .saturating_add(node.path.len() as u64)
            .saturating_add(
                node.parent_path
                    .as_ref()
                    .map_or(0, |value| value.len() as u64),
            )
            .saturating_add(
                node.extension
                    .as_ref()
                    .map_or(0, |value| value.len() as u64),
            )
            .saturating_add(node.language.as_ref().map_or(0, |value| value.len() as u64))
            .saturating_add(
                node.content_hash
                    .as_ref()
                    .map_or(0, |value| value.len() as u64),
            )
    })
}

/// Count retained persisted-text strings for one staged batch.
fn staged_text_bytes(text: &TextIndexRefresh) -> u64 {
    text.rows.iter().fold(0_u64, |bytes, row| {
        let bytes = bytes.saturating_add(row.path.len() as u64);
        row.text.as_ref().map_or(bytes, |text| {
            bytes
                .saturating_add(text.path.len() as u64)
                .saturating_add(
                    text.content_hash
                        .as_ref()
                        .map_or(0, |value| value.len() as u64),
                )
                .saturating_add(text.content.len() as u64)
        })
    })
}

/// Derive one registry-owned or bounded-text fallback role per staged file.
fn stage_file_content_classifications(
    nodes: &[Node],
    text_rows: &[TextIndexRow],
) -> Vec<FileContentClassification> {
    let languages = nodes
        .iter()
        .filter(|node| node.kind == NodeKind::File)
        .map(|node| (node.path.as_str(), node.language.as_deref()))
        .collect::<HashMap<_, _>>();
    text_rows
        .iter()
        .map(|row| FileContentClassification {
            path: row.path.clone(),
            classification: content_classification(
                languages.get(row.path.as_str()).copied().flatten(),
                row.reason == TextIndexSkipReason::Indexed,
            ),
        })
        .collect()
}

/// Count retained classification paths and stable enum spellings.
fn staged_file_content_classification_bytes(rows: &[FileContentClassification]) -> u64 {
    rows.iter().fold(0_u64, |bytes, row| {
        bytes
            .saturating_add(row.path.len() as u64)
            .saturating_add(row.classification.as_str().len() as u64)
    })
}

/// Count retained legacy-purpose strings for one staged batch.
fn staged_purpose_bytes(purpose_import: Option<&PurposeImportSnapshot>) -> u64 {
    purpose_import.map_or(0, |snapshot| {
        snapshot
            .records
            .iter()
            .fold(snapshot.fingerprint.len() as u64, |bytes, record| {
                bytes
                    .saturating_add(record.path.len() as u64)
                    .saturating_add(record.summary.len() as u64)
            })
    })
}

/// Count retained strings duplicated into one publication batch.
fn staged_string_bytes(values: &[String]) -> u64 {
    values.iter().fold(0_u64, |bytes, value| {
        bytes.saturating_add(value.len() as u64)
    })
}

/// Count the selected root and derivation identity retained by one batch.
fn staged_publication_identity_bytes(root: &Path, contract_fingerprint: &str) -> u64 {
    (root.as_os_str().as_encoded_bytes().len() as u64)
        .saturating_add(contract_fingerprint.len() as u64)
}

/// Charge temporary facts while they coexist with staged symbol output. When
/// nearly full, prefer the existing source reader to retaining another copy.
fn document_symbol_limits(
    rows: &mut [TextIndexRow],
    retained: u64,
) -> Result<SymbolPublicationLimits, CliError> {
    let mut limits = symbol_limits_with_remaining_staging_bytes(retained)?;
    if limits.output_bytes <= DOCUMENT_REUSE_BYTES as u64 {
        release_document_facts(rows);
    } else {
        for facts in rows.iter().filter_map(|row| row.document.as_ref()) {
            limits.output_bytes = limits
                .output_bytes
                .saturating_sub(facts.retained_bytes() as u64);
        }
    }
    Ok(limits)
}

/// Drop scratch before the graph and publication phases use their own allowance.
fn release_document_facts(rows: &mut [TextIndexRow]) {
    for row in rows {
        row.document = None;
    }
}

/// Restrict parser output to the remaining aggregate publication-staging budget.
fn symbol_limits_with_remaining_staging_bytes(
    retained_bytes: u64,
) -> Result<SymbolPublicationLimits, CliError> {
    enforce_publication_staging_budget(retained_bytes)?;
    Ok(SymbolPublicationLimits {
        output_bytes: SymbolPublicationLimits::STANDARD
            .output_bytes
            .min(MAX_PUBLICATION_STAGING_BYTES.saturating_sub(retained_bytes)),
        ..SymbolPublicationLimits::STANDARD
    })
}

/// Fail before writer acquisition when retained publication state exceeds its budget.
fn enforce_publication_staging_budget(retained_bytes: u64) -> Result<(), CliError> {
    if retained_bytes > MAX_PUBLICATION_STAGING_BYTES {
        return Err(IndexWorkFailure::resource_limit(
            IndexWorkStage::Publication,
            IndexWorkResource::OutputBytes,
            MAX_PUBLICATION_STAGING_BYTES,
            retained_bytes,
        )
        .into());
    }
    Ok(())
}

/// Build the complete expected source state after one normalized incremental delta.
fn expected_nodes_after_incremental(
    baseline_nodes: Vec<Node>,
    changed_nodes: &[Node],
    absent_paths: &[String],
) -> Vec<Node> {
    let absent_paths = absent_paths
        .iter()
        .map(String::as_str)
        .filter(|path| !matches!(*path, "" | "."))
        .collect::<HashSet<_>>();
    let mut expected = baseline_nodes
        .into_iter()
        .filter(|node| !repository_path_is_absent(&node.path, &absent_paths))
        .map(|node| (node.path.clone(), node))
        .collect::<BTreeMap<_, _>>();
    for node in changed_nodes {
        expected.insert(node.path.clone(), node.clone());
    }
    expected.into_values().collect()
}

/// Match an exact absent repository key or one of its slash-delimited ancestors.
fn repository_path_is_absent(path: &str, absent_paths: &HashSet<&str>) -> bool {
    absent_paths.contains(path)
        || path
            .match_indices('/')
            .any(|(separator, _)| absent_paths.contains(&path[..separator]))
}

/// Apply one fully prepared index batch in a short generation-checked transaction.
fn publish_index_batch(
    store: &mut AtlasStore,
    batch: IndexPublicationBatch,
    scan_options: &ScanOptions,
    control: &IndexWorkControl,
) -> Result<IndexPublicationOutcome, CliError> {
    let publication_control = control.with_timeout_ceiling(batch.automatic_timeout);
    let control = &publication_control;
    control.check(IndexWorkStage::Publication)?;
    let IndexPublicationBatch {
        automatic_timeout: _,
        base_generation,
        contract_fingerprint,
        root,
        nodes,
        purpose_import,
        text_paths,
        text,
        content_classifications,
        mut symbols,
        graph,
        structural_summaries,
    } = batch;
    graph.revalidate_document_targets(&root, scan_options, control)?;
    let progress = if let NodePublicationBatch::Incremental {
        nodes,
        absent_paths,
        ..
    } = &nodes
        && absent_paths.is_empty()
        && let [row] = text.rows.as_slice()
        && let Some(file) = &row.text
        && nodes
            .iter()
            .filter(|n| n.kind == NodeKind::File)
            .map(|n| &n.path)
            .eq([&file.path])
        && graph.is_single_update(&file.path)
        && projectatlas_service::tasks::isolated_progress_edit(store, file)?
    {
        Some(file.path.as_str())
    } else {
        None
    };
    let mut publication =
        store.begin_index_publication_from(&contract_fingerprint, base_generation)?;
    publication.set_project_root(&root)?;
    let indexed_nodes = match nodes {
        NodePublicationBatch::Full { nodes } => {
            publication.stage_full_review_impact(&nodes, control)?;
            publication.begin_scan_replacement()?;
            for batch in nodes.chunks(PUBLICATION_NODE_BATCH_SIZE) {
                control.check(IndexWorkStage::Publication)?;
                publication.upsert_scan_node_batch(batch)?;
            }
            apply_file_content_classification_stage(
                &mut publication,
                &content_classifications,
                control,
            )?;
            control.check(IndexWorkStage::Publication)?;
            publication.finish_scan_replacement()?;
            nodes
        }
        NodePublicationBatch::Incremental {
            nodes,
            absent_paths,
            expected_nodes: _,
        } => {
            if progress.is_none() {
                publication.stage_review_impact(
                    nodes
                        .iter()
                        .filter(|node| node.kind == NodeKind::File)
                        .map(|node| node.path.as_str())
                        .chain(absent_paths.iter().map(String::as_str)),
                    Some(control),
                )?;
            }
            for batch in nodes.chunks(PUBLICATION_NODE_BATCH_SIZE) {
                control.check(IndexWorkStage::Publication)?;
                publication.upsert_scan_node_batch(batch)?;
            }
            for batch in absent_paths.chunks(PUBLICATION_PATH_BATCH_SIZE) {
                control.check(IndexWorkStage::Publication)?;
                publication.mark_paths_absent(batch)?;
            }
            apply_file_content_classification_stage(
                &mut publication,
                &content_classifications,
                control,
            )?;
            nodes
        }
    };
    seed_builtin_projectatlas_purposes(&publication, &indexed_nodes)?;
    apply_text_index_stage(&mut publication, &text_paths, &text, control)?;
    let purpose_import = purpose_import.map_or_else(
        || Ok(PurposeImportReport::default()),
        |snapshot| apply_purpose_import_snapshot(&publication, &indexed_nodes, &snapshot, control),
    )?;
    apply_symbol_build_stage(&mut publication, &mut symbols, control)?;
    let mut publication = graph.apply(publication, control)?;
    // An intervening proposal or newly resolved edge makes even this file evidence.
    if let Some(path) = progress {
        if publication.has_review_connections(path)? {
            publication.stage_review_impact([path], Some(control))?;
        } else {
            publication.record_task_progress(path)?;
        }
    }
    apply_structural_summary_stage(&mut publication, &structural_summaries, control)?;
    complete_index_publication(publication, control)?;
    Ok(IndexPublicationOutcome {
        purpose_import,
        text_index: text.report,
        structural_summaries: structural_summaries.report,
        symbols: symbols.report,
    })
}

/// Apply staged file roles inside the parent generation transaction.
fn apply_file_content_classification_stage(
    publication: &mut IndexPublicationGuard<'_>,
    rows: &[FileContentClassification],
    control: &IndexWorkControl,
) -> Result<(), CliError> {
    for batch in rows.chunks(MAX_FILE_CONTENT_CLASSIFICATION_PATHS) {
        control.check(IndexWorkStage::Publication)?;
        publication.upsert_file_content_classification_batch(batch)?;
    }
    Ok(())
}

/// Apply staged legacy-purpose rows without overwriting current reviewed intent.
fn apply_purpose_import_snapshot(
    store: &AtlasStore,
    nodes: &[Node],
    snapshot: &PurposeImportSnapshot,
    control: &IndexWorkControl,
) -> Result<PurposeImportReport, CliError> {
    let indexed_paths = nodes
        .iter()
        .map(|node| node.path.as_str())
        .collect::<HashSet<_>>();
    let mut report = PurposeImportReport::default();
    for record in &snapshot.records {
        control.check(IndexWorkStage::Publication)?;
        if !indexed_paths.contains(record.path.as_str()) {
            report.skipped_stale += 1;
            continue;
        }
        let Some(indexed) = store.load_node_by_path(&record.path)? else {
            report.skipped_stale += 1;
            continue;
        };
        if matches!(
            indexed.purpose.status,
            PurposeStatus::Approved | PurposeStatus::Stale
        ) {
            report.skipped_existing += 1;
            continue;
        }
        store.set_purpose(&record.path, &record.summary, PurposeSource::Imported)?;
        report.imported += 1;
    }
    Ok(report)
}

/// Execute the full scan/index/symbol pipeline for a resolved project plan.
#[cfg(test)]
pub(crate) fn run_scan_pipeline(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    symbol_options: &SymbolBuildOptions,
) -> Result<ScanReport, CliError> {
    let control = index_work_control(symbol_options);
    run_scan_pipeline_controlled(store, plan, symbol_options, &control)
}

/// Execute the full pipeline under one cancellation and resource boundary.
pub(crate) fn run_scan_pipeline_controlled(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    symbol_options: &SymbolBuildOptions,
    control: &IndexWorkControl,
) -> Result<ScanReport, CliError> {
    let bounded_control = bounded_index_work_control(control);
    let control = &bounded_control;
    control.check(IndexWorkStage::Publication)?;
    store.probe_index_publication_writer()?;
    let batch = stage_full_index_publication(store, plan, symbol_options, false, true, control)?;
    let publication_control = control.with_timeout_ceiling(batch.automatic_timeout);
    let control = &publication_control;
    revalidate_staged_publication_inputs_with_purpose_snapshot(
        plan,
        batch.nodes.expected_nodes(),
        batch.purpose_import.as_ref(),
        control,
    )?;
    let outcome = publish_index_batch(store, batch, &plan.scan_options, control)?;
    let overview = store.overview()?;
    Ok(ScanReport {
        overview,
        purpose_import: outcome.purpose_import,
        text_index: outcome.text_index,
        structural_summaries: outcome.structural_summaries,
        symbols: outcome.symbols,
    })
}

/// Reconcile a copied worktree baseline through exact no-op, incremental, or full refresh.
pub(crate) fn reconcile_hydrated_index_controlled(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    symbol_options: &SymbolBuildOptions,
    control: &IndexWorkControl,
) -> Result<(ScanReport, bool), CliError> {
    if !publication_contract_matches(store, plan)? {
        return run_scan_pipeline_controlled(store, plan, symbol_options, control)
            .map(|report| (report, false));
    }
    let assessment =
        detect_index_freshness_controlled(store, plan, ScanLimits::default(), control)?;
    let (refresh, source_unchanged) = match assessment.delta {
        None => {
            check_unchanged_index_budget(
                symbol_options,
                control,
                assessment.work.filesystem_entries,
                assessment.work.filesystem_bytes,
            )?;
            (empty_index_refresh_report(plan.text_options), true)
        }
        Some(delta) if delta.report.scope == IndexRefreshScope::Incremental => {
            let changes = WatchChangeSet {
                requires_full_scan: false,
                document_paths: delta.paths.clone(),
                paths: delta.paths,
            };
            let refresh = match attempt_incremental_refresh_controlled(
                store,
                plan,
                &changes,
                symbol_options,
                Some(assessment.source),
                control,
            ) {
                Ok(Some(refresh)) => refresh,
                Ok(None) => refresh_index_controlled(store, plan, symbol_options, control)?,
                Err(CliError::RefreshRequired(report))
                    if report.reason == IndexRefreshReason::DependencyClosureLimit =>
                {
                    refresh_index_controlled(store, plan, symbol_options, control)?
                }
                Err(error) => return Err(error),
            };
            (refresh, false)
        }
        Some(_delta) => (
            refresh_index_controlled(store, plan, symbol_options, control)?,
            false,
        ),
    };
    Ok((
        ScanReport {
            overview: store.overview()?,
            purpose_import: PurposeImportReport::default(),
            text_index: refresh.text_index,
            structural_summaries: refresh.structural_summaries,
            symbols: refresh.symbols,
        },
        source_unchanged,
    ))
}

/// Rebuild symbol projections while keeping incomplete work non-queryable.
#[cfg(test)]
pub(crate) fn run_symbol_build_pipeline(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    symbol_options: &SymbolBuildOptions,
    previous_hashes: Option<&HashMap<String, String>>,
) -> Result<SymbolBuildReport, CliError> {
    let control = index_work_control(symbol_options);
    run_symbol_build_pipeline_controlled(store, plan, symbol_options, previous_hashes, &control)
}

/// Rebuild symbol projections under one cancellation and publication boundary.
pub(crate) fn run_symbol_build_pipeline_controlled(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    symbol_options: &SymbolBuildOptions,
    previous_hashes: Option<&HashMap<String, String>>,
    control: &IndexWorkControl,
) -> Result<SymbolBuildReport, CliError> {
    let bounded_control = bounded_index_work_control(control);
    let control = &bounded_control;
    control.check(IndexWorkStage::SymbolParsing)?;
    verify_index_project_root(store, &plan.root)?;
    verify_index_publication(store, plan)?;
    control.check(IndexWorkStage::Publication)?;
    store.probe_index_publication_writer()?;
    let base_generation = publication_base_generation(store)?;
    let mut nodes = Vec::new();
    store.visit_source_nodes_controlled(control, |node| {
        nodes.push(node);
        Ok(())
    })?;
    let work_control = control.with_timeout_ceiling(index_budget::planned_timeout(
        symbol_options,
        &nodes,
        &nodes,
        false,
    ));
    let control = &work_control;
    control.check(IndexWorkStage::SymbolParsing)?;
    let contract_fingerprint = plan.publication_contract_fingerprint();
    let retained_before_symbols =
        staged_publication_identity_bytes(&plan.root, &contract_fingerprint)
            .saturating_add(staged_node_bytes(&nodes));
    let symbol_limits = symbol_limits_with_remaining_staging_bytes(retained_before_symbols)?;
    let mut staged = stage_symbols_for_nodes_with_limits(
        store,
        &plan.root,
        #[cfg(feature = "optional-parser-supervisor")]
        &plan.optional_parser_selection,
        &nodes,
        symbol_options,
        previous_hashes,
        None,
        &[],
        &HashSet::new(),
        control,
        symbol_limits,
    )?;
    let scan_policy = RootScanPolicy::discover(&plan.root, &plan.scan_options, control)
        .map_err(|source| source_inspection_error(&plan.root, source))?;
    let graph = graph_projection::stage_full_repository_graph_with_limit(
        store,
        &plan.root,
        base_generation,
        &nodes,
        &scan_policy,
        &staged,
        control,
        MAX_PUBLICATION_STAGING_BYTES.saturating_sub(retained_before_symbols),
    )?;
    graph.account_source_recovery(&mut staged.report)?;
    enforce_publication_staging_budget(
        retained_before_symbols
            .saturating_add(staged.retained_bytes)
            .saturating_add(graph.retained_bytes()),
    )?;
    revalidate_staged_publication_inputs_controlled(plan, &nodes, None, control)?;
    control.check(IndexWorkStage::Publication)?;
    let mut publication =
        store.begin_index_projection_refresh_from(&contract_fingerprint, base_generation)?;
    apply_symbol_build_stage(&mut publication, &mut staged, control)?;
    let publication = graph.apply(publication, control)?;
    complete_index_publication(publication, control)?;
    Ok(staged.report)
}

/// One optional telemetry identity owned by a CLI invocation or MCP process.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct UsageRuntimeInstance {
    /// Opaque runtime-owned identity persisted with usage events.
    id: UsageInstanceId,
    /// Adapter lifecycle that owns sealing this identity.
    owner: UsageInstanceOwner,
}

impl UsageRuntimeInstance {
    /// Create an opaque runtime identity when operating-system entropy is available.
    #[must_use]
    pub(crate) fn new(owner: UsageInstanceOwner) -> Option<Self> {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).ok()?;
        UsageInstanceId::from_bytes(bytes)
            .ok()
            .map(|id| Self { id, owner })
    }

    /// Record one event using the lifecycle implied by this runtime owner.
    fn record(
        self,
        store: &AtlasStore,
        event: &projectatlas_core::telemetry::UsageEvent,
    ) -> Result<(), CliError> {
        store.record_usage_for_instance(
            self.id,
            self.owner,
            event,
            matches!(self.owner, UsageInstanceOwner::CliInvocation),
        )?;
        Ok(())
    }

    /// Record one event under an exact worktree origin.
    pub(crate) fn record_for_worktree(
        self,
        store: &AtlasStore,
        registration_id: i64,
        event: &projectatlas_core::telemetry::UsageEvent,
    ) -> Result<(), CliError> {
        store.record_usage_for_worktree_instance(
            self.id,
            self.owner,
            registration_id,
            event,
            false,
        )?;
        Ok(())
    }

    /// Seal this runtime instance in one selected project database.
    pub(crate) fn seal(self, store: &AtlasStore) -> Result<(), CliError> {
        store.seal_usage_instance(self.id)?;
        Ok(())
    }
}

/// Record a usage event from a fast baseline estimate and actual atlas payload.
pub(crate) fn record_usage_estimate(
    store: &AtlasStore,
    usage_instance: Option<UsageRuntimeInstance>,
    session: &str,
    command: &str,
    path: Option<String>,
    query: Option<String>,
    estimated_without_projectatlas: usize,
    projectatlas_text: &str,
) -> Result<(), CliError> {
    record_usage_estimate_with_context(
        store,
        usage_instance,
        session,
        command,
        path,
        query,
        estimated_without_projectatlas,
        projectatlas_text,
        TOKEN_BUCKET_NAVIGATION_AVOIDANCE,
        TOKEN_BASELINE_SELECTED_CANDIDATES,
        TOKEN_CONFIDENCE_INFERRED,
    )
}

/// Record a usage event from a fast baseline estimate and explicit baseline semantics.
#[allow(clippy::too_many_arguments)]
pub(crate) fn record_usage_estimate_with_context(
    store: &AtlasStore,
    usage_instance: Option<UsageRuntimeInstance>,
    session: &str,
    command: &str,
    path: Option<String>,
    query: Option<String>,
    estimated_without_projectatlas: usize,
    projectatlas_text: &str,
    token_savings_bucket: &str,
    baseline_kind: &str,
    confidence: &str,
) -> Result<(), CliError> {
    let Some(usage_instance) = usage_instance.filter(|_| !telemetry_disabled()) else {
        return Ok(());
    };
    store.finish_index_read_snapshot()?;
    usage_instance.record(
        store,
        &usage_from_estimates_with_context(
            session,
            command,
            path,
            query,
            estimated_without_projectatlas,
            estimate_tokens(projectatlas_text),
            token_savings_bucket,
            baseline_kind,
            confidence,
        ),
    )?;
    Ok(())
}

/// Record a broad directory-walk avoidance estimate.
pub(crate) fn record_directory_walk_usage_estimate(
    store: &AtlasStore,
    usage_instance: Option<UsageRuntimeInstance>,
    session: &str,
    command: &str,
    path: Option<String>,
    query: Option<String>,
    estimated_without_projectatlas: usize,
    projectatlas_text: &str,
) -> Result<(), CliError> {
    record_usage_estimate_with_context(
        store,
        usage_instance,
        session,
        command,
        path,
        query,
        estimated_without_projectatlas,
        projectatlas_text,
        TOKEN_BUCKET_NAVIGATION_AVOIDANCE,
        TOKEN_BASELINE_DIRECTORY_WALK,
        TOKEN_CONFIDENCE_POLICY_ESTIMATE,
    )
}

/// Record a usage event from baseline and emitted text unless telemetry is disabled.
pub(crate) fn record_usage_text(
    store: &AtlasStore,
    usage_instance: Option<UsageRuntimeInstance>,
    session: &str,
    command: &str,
    path: Option<String>,
    query: Option<String>,
    baseline_text: &str,
    projectatlas_text: &str,
) -> Result<(), CliError> {
    let Some(usage_instance) = usage_instance.filter(|_| !telemetry_disabled()) else {
        return Ok(());
    };
    store.finish_index_read_snapshot()?;
    usage_instance.record(
        store,
        &usage_from_text(
            session,
            command,
            path,
            query,
            baseline_text,
            projectatlas_text,
        ),
    )?;
    Ok(())
}

/// Return whether telemetry writes are disabled for read-only review contexts.
pub(crate) fn telemetry_disabled() -> bool {
    truthy_env("PROJECTATLAS_NO_TELEMETRY")
}

/// Estimate broad source tokens represented by indexed files with SQL aggregates.
pub(crate) fn estimated_source_tokens_for_indexed_files(
    store: &AtlasStore,
    folder: Option<&str>,
    file_pattern: Option<&str>,
) -> Result<usize, CliError> {
    let matcher = FilePathMatcher::new(file_pattern)?;
    let mut total = 0usize;
    store.visit_file_token_estimates(folder, |path, size_bytes| {
        if matcher.is_match(&path) {
            total =
                total.saturating_add(estimated_source_tokens_for_file_metadata(&path, size_bytes));
        }
        Ok(true)
    })?;
    Ok(total)
}

/// Estimate source tokens for one indexed file without reading it.
pub(crate) fn estimated_source_tokens_for_file_node(node: &Node) -> usize {
    estimated_source_tokens_for_file_metadata(&node.path, node.size_bytes)
}

/// Estimate source tokens for persisted file metadata.
pub(crate) fn estimated_source_tokens_for_file_metadata(
    path: &str,
    size_bytes: Option<u64>,
) -> usize {
    size_bytes.map_or_else(|| estimate_tokens(path), byte_size_to_tokens)
}

/// Estimate source tokens from a byte count with the shared token heuristic.
pub(crate) fn byte_size_to_tokens(bytes: u64) -> usize {
    let token_estimate = bytes.div_ceil(4);
    usize::try_from(token_estimate).unwrap_or(usize::MAX)
}

/// Estimate source tokens from a searched byte count.
pub(crate) fn byte_count_to_tokens(bytes: usize) -> usize {
    if bytes == 0 { 0 } else { bytes.div_ceil(4) }
}

/// Load ranked folder nodes with concise reasons.
pub(crate) fn ranked_folder_nodes_with_reasons(
    store: &AtlasStore,
    query: &str,
    limit: usize,
) -> Result<Vec<projectatlas_core::RankedNode>, CliError> {
    Ok(load_ranked_folder_nodes_with_reasons(store, query, limit)?)
}

/// Load ranked file nodes with concise reasons.
pub(crate) fn ranked_file_nodes_with_reasons(
    store: &AtlasStore,
    query: &str,
    folder: Option<&str>,
    file_pattern: Option<&str>,
    limit: usize,
    include_content: bool,
) -> Result<Vec<projectatlas_core::RankedNode>, CliError> {
    Ok(load_ranked_file_nodes_with_reasons(
        store,
        query,
        folder,
        file_pattern,
        limit,
        include_content,
    )?)
}

/// Load ranked files with persisted classification and optional explicit selection.
pub(crate) fn classified_ranked_file_nodes_with_reasons(
    store: &AtlasStore,
    query: &str,
    folder: Option<&str>,
    file_pattern: Option<&str>,
    limit: usize,
    include_content: bool,
    content_selection: ContentSelection,
) -> Result<Vec<ClassifiedRankedNode>, CliError> {
    Ok(load_classified_ranked_file_nodes_with_reasons_service(
        store,
        query,
        folder,
        file_pattern,
        limit,
        include_content,
        content_selection,
    )?)
}

/// Build a next-step report under one optional classified-content selection.
pub(crate) fn next_step_report_with_selection(
    store: &AtlasStore,
    query: &str,
    limit: Option<usize>,
    content_selection: ContentSelection,
) -> Result<NextStepReport, CliError> {
    Ok(build_next_report_with_selection_service(
        store,
        query,
        limit,
        content_selection,
    )?)
}

/// Build the flattened agent-facing next-step payload.
pub(crate) fn next_step_report_payload(report: &NextStepReport) -> Value {
    json!({
        "query": &report.query,
        "folders": render_ranked_node_rows("folders", &report.folders),
        "files": render_classified_ranked_file_rows(&report.files),
        "suggestions": &report.suggestions,
    })
}

/// Preserve existing ranked file rows while adding their persisted classification.
pub(crate) fn render_classified_ranked_file_rows(files: &[ClassifiedRankedNode]) -> Vec<Value> {
    files
        .iter()
        .map(|file| {
            let mut row = render_ranked_node_rows("files", std::slice::from_ref(&file.ranked))
                .into_iter()
                .next()
                .unwrap_or_else(|| json!({}));
            if let Some(object) = row.as_object_mut() {
                object.insert("classification".to_string(), json!(file.classification));
            }
            row
        })
        .collect()
}

/// Preserve existing symbol rows while adding their owning file classification.
pub(crate) fn render_classified_symbol_rows(symbols: &[ClassifiedSymbol]) -> Vec<Value> {
    symbols
        .iter()
        .map(|classified| {
            let mut row = render_symbol_rows(std::slice::from_ref(&classified.symbol))
                .into_iter()
                .next()
                .unwrap_or_else(|| json!({}));
            if let Some(object) = row.as_object_mut() {
                object.insert(
                    "classification".to_string(),
                    json!(classified.classification),
                );
            }
            row
        })
        .collect()
}

/// Agent-facing purpose curation queue with bounded health metadata.
#[derive(Debug, Serialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "serialized queue paging and scope fields are independent wire facts"
)]
pub(crate) struct PurposeCurationPage {
    /// Selected project identity bound into every work key.
    pub(crate) project_instance_id: String,
    /// Active generation bound into every work key and state token.
    pub(crate) active_generation: u64,
    /// Host-owned task label for this bounded batch.
    pub(crate) task: String,
    /// Deterministic identity for the complete returned batch.
    pub(crate) work_key: String,
    /// Whether this page contains work a host or main agent can process.
    pub(crate) actionable: bool,
    /// Purpose policy scope; automatic handoffs are always low scope.
    pub(crate) curation_scope: &'static str,
    /// Findings after filters are applied.
    pub(crate) total: usize,
    /// Findings before filters are applied, after resolved findings are removed.
    pub(crate) unfiltered_total: usize,
    /// Findings returned in this page.
    pub(crate) returned: usize,
    /// Pagination start index used for this page.
    pub(crate) start_index: usize,
    /// Maximum findings requested for this page.
    pub(crate) limit: usize,
    /// Maximum allowed page size.
    pub(crate) max_limit: usize,
    /// Next start index when more rows are available.
    pub(crate) next_start_index: Option<usize>,
    /// Whether more rows are available.
    pub(crate) truncated: bool,
    /// Whether the queue is restricted to source-relevant paths.
    pub(crate) source_only: bool,
    /// Folder scope included in the queue.
    pub(crate) folder_scope: String,
    /// File scope included in the queue.
    pub(crate) file_scope: String,
    /// Applied category filter.
    pub(crate) category: String,
    /// Applied severity filter.
    pub(crate) severity: String,
    /// Applied path-prefix filter.
    pub(crate) path_prefix: String,
    /// Whether rows were intentionally omitted.
    pub(crate) summary_only: bool,
    /// Queue items that need agent inspection or approval.
    pub(crate) items: Vec<PurposeCurationItem>,
}

/// One path that needs purpose curation.
#[derive(Debug, Serialize)]
pub(crate) struct PurposeCurationItem {
    /// Deterministic project/generation/task/path identity for duplicate coalescing.
    pub(crate) work_key: String,
    /// Opaque current-row token required for stale-safe conditional review.
    pub(crate) state_token: String,
    /// Finding severity.
    pub(crate) severity: String,
    /// Stable health finding id.
    pub(crate) id: String,
    /// Health finding category.
    pub(crate) category: String,
    /// Indexed repository-relative path.
    pub(crate) path: String,
    /// Related path for structural findings.
    pub(crate) related_path: String,
    /// Node kind when the path is still indexed.
    pub(crate) kind: String,
    /// Detected language for source files.
    pub(crate) language: String,
    /// Registry-owned content role when this item is a file; folders serialize `null` so TOON rows stay tabular.
    pub(crate) classification: Option<ContentClassification>,
    /// Current approved or suggested purpose text.
    pub(crate) purpose: String,
    /// Purpose lifecycle status.
    pub(crate) purpose_status: String,
    /// Purpose source.
    pub(crate) purpose_source: String,
    /// Whether an agent explicitly reviewed or set this purpose.
    pub(crate) purpose_agent_reviewed: bool,
    /// Priority for agent curation.
    pub(crate) review_priority: String,
    /// Stable reason explaining the priority.
    pub(crate) review_reason: String,
    /// Current deterministic content summary.
    pub(crate) content_summary: String,
    /// Recommended agent action.
    pub(crate) recommendation: String,
}

/// One agent-reviewed purpose update requested by a batch review.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct PurposeReviewRequest {
    /// Indexed repository-relative path.
    pub(crate) path: String,
    /// Agent-reviewed purpose one-liner. Required for generated suggestions.
    #[serde(default)]
    pub(crate) purpose: Option<String>,
    /// Confirm the currently stored non-generated purpose after inspection.
    #[serde(default)]
    pub(crate) confirm_existing: bool,
    /// Queue task copied from the selected purpose-curation batch.
    #[serde(default)]
    pub(crate) task: Option<String>,
    /// Queue item work key copied without modification.
    #[serde(default)]
    pub(crate) work_key: Option<String>,
    /// Queue item state token copied without modification.
    #[serde(default)]
    pub(crate) state_token: Option<String>,
}

/// Batch purpose review result.
#[derive(Debug, Serialize)]
pub(crate) struct PurposeReviewReport {
    /// Whether the review changed the database.
    pub(crate) applied: bool,
    /// Number of requested review rows.
    pub(crate) total: usize,
    /// Number of rows changed when applied or that would change in dry-run.
    pub(crate) changed: usize,
    /// Number of rows skipped because they were already agent-reviewed with the same purpose.
    pub(crate) skipped: usize,
    /// Number of accepted, stale, or unavailable rows left unchanged.
    pub(crate) conflicts: usize,
    /// Number of rows that could not be reviewed.
    pub(crate) failed: usize,
    /// Per-path review details.
    pub(crate) items: Vec<PurposeReviewItem>,
}

/// Per-path batch review result.
#[derive(Debug, Serialize)]
pub(crate) struct PurposeReviewItem {
    /// Indexed repository-relative path.
    pub(crate) path: String,
    /// Registry-owned content role when this item is a file; folders serialize `null` so TOON rows stay tabular.
    pub(crate) classification: Option<ContentClassification>,
    /// Action selected for this path.
    pub(crate) action: PurposeReviewAction,
    /// Current purpose lifecycle status.
    pub(crate) current_status: String,
    /// Current purpose source.
    pub(crate) current_source: String,
    /// Purpose that will be or was written.
    pub(crate) purpose: String,
    /// Validation or persistence error.
    pub(crate) error: String,
}

/// Stable purpose-review action values.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum PurposeReviewAction {
    /// The item failed validation.
    Error,
    /// The existing reviewed purpose already matches.
    Skip,
    /// The reviewed purpose was applied.
    Review,
    /// The reviewed purpose would be applied in preview mode.
    WouldReview,
    /// Project, generation, task, path, or row state changed after queue selection.
    Stale,
    /// The path now carries accepted authored intent and was not overwritten.
    Accepted,
    /// The selected path is no longer active in the index.
    Unavailable,
}

/// Validate and optionally apply a batch of agent-reviewed purpose records.
pub(crate) fn review_purposes(
    store: &AtlasStore,
    requests: &[PurposeReviewRequest],
    apply: bool,
) -> Result<PurposeReviewReport, CliError> {
    validate_purpose_review_admission(requests)?;
    let has_conditional_fields = requests.iter().any(has_conditional_purpose_review_field);
    if apply
        && has_conditional_fields
        && !requests.iter().all(is_complete_conditional_purpose_review)
    {
        return Err(CliError::InvalidInput(
            "an applied purpose review batch must be entirely conditional or entirely explicit correction; conditional rows require task, work_key, state_token, and a reviewed purpose"
                .to_string(),
        ));
    }

    // Explicit correction remains item-oriented. Preflight every row and the
    // complete report before the first write so an admission failure cannot
    // partially apply an otherwise valid batch.
    if apply && !has_conditional_fields {
        let mut preview = collect_purpose_reviews(store, requests, false)?;
        hydrate_purpose_review_classifications(store, &mut preview)?;
        validate_purpose_review_report(&preview)?;
    }

    let mut report = if apply && has_conditional_fields {
        apply_conditional_purpose_reviews(store, requests)?
    } else {
        collect_purpose_reviews(store, requests, apply)?
    };
    hydrate_purpose_review_classifications(store, &mut report)?;
    validate_purpose_review_report(&report)?;
    Ok(report)
}

/// Add registry-owned file roles without allowing purpose writes to alter them.
fn hydrate_purpose_review_classifications(
    store: &AtlasStore,
    report: &mut PurposeReviewReport,
) -> Result<(), CliError> {
    let paths = report
        .items
        .iter()
        .map(|item| item.path.clone())
        .collect::<Vec<_>>();
    let file_paths = store
        .load_nodes_by_paths(&paths)?
        .into_iter()
        .filter(|node| node.node.kind == NodeKind::File)
        .map(|node| node.node.path)
        .collect::<Vec<_>>();
    let classifications = store
        .file_content_classifications_for_paths(&file_paths)?
        .into_iter()
        .map(|row| (row.path, row.classification))
        .collect::<HashMap<_, _>>();
    for item in &mut report.items {
        item.classification = classifications.get(&item.path).copied();
    }
    Ok(())
}

/// Enforce shared CLI/MCP purpose-review request limits before database work.
pub(crate) fn validate_purpose_review_admission(
    requests: &[PurposeReviewRequest],
) -> Result<(), CliError> {
    if requests.is_empty() {
        return Err(CliError::InvalidInput(
            "purpose review input must contain at least one item".to_string(),
        ));
    }
    if requests.len() > MAX_PURPOSE_CURATION_BATCH_ROWS {
        return Err(CliError::InvalidInput(format!(
            "purpose review input contains {} items; maximum is {}",
            requests.len(),
            MAX_PURPOSE_CURATION_BATCH_ROWS
        )));
    }

    let mut aggregate_bytes = 0usize;
    for (index, request) in requests.iter().enumerate() {
        validate_purpose_review_field(index, "path", &request.path, MAX_PURPOSE_REVIEW_PATH_BYTES)?;
        aggregate_bytes = aggregate_bytes
            .checked_add(request.path.len())
            .ok_or_else(|| purpose_review_input_too_large(usize::MAX))?;
        for (name, value) in [
            ("purpose", request.purpose.as_deref()),
            ("task", request.task.as_deref()),
            ("work_key", request.work_key.as_deref()),
            ("state_token", request.state_token.as_deref()),
        ] {
            if let Some(value) = value {
                validate_purpose_review_field(index, name, value, MAX_PURPOSE_REVIEW_FIELD_BYTES)?;
                aggregate_bytes = aggregate_bytes
                    .checked_add(value.len())
                    .ok_or_else(|| purpose_review_input_too_large(usize::MAX))?;
            }
        }
        if aggregate_bytes > MAX_PURPOSE_REVIEW_INPUT_BYTES {
            return Err(purpose_review_input_too_large(aggregate_bytes));
        }
    }
    Ok(())
}

/// Validate one caller-controlled purpose-review string before retaining output.
fn validate_purpose_review_field(
    index: usize,
    name: &str,
    value: &str,
    maximum: usize,
) -> Result<(), CliError> {
    if value.len() > maximum {
        return Err(CliError::InvalidInput(format!(
            "purpose review item {index} field {name} contains {} bytes; maximum is {maximum}",
            value.len()
        )));
    }
    Ok(())
}

/// Build the stable aggregate-byte admission failure.
fn purpose_review_input_too_large(actual: usize) -> CliError {
    CliError::InvalidInput(format!(
        "purpose review input contains {actual} aggregate string bytes; maximum is {MAX_PURPOSE_REVIEW_INPUT_BYTES}"
    ))
}

/// Review one admitted item-oriented batch while bounding retained report data.
fn collect_purpose_reviews(
    store: &AtlasStore,
    requests: &[PurposeReviewRequest],
    apply: bool,
) -> Result<PurposeReviewReport, CliError> {
    let mut items = Vec::with_capacity(requests.len());
    let mut retained_bytes = 0usize;
    for request in requests {
        let item = review_purpose_request(store, request, apply)?;
        retained_bytes = retained_bytes
            .checked_add(purpose_review_item_bytes(&item)?)
            .ok_or_else(|| purpose_review_report_too_large(usize::MAX))?;
        if retained_bytes > MAX_PURPOSE_REVIEW_REPORT_BYTES {
            return Err(purpose_review_report_too_large(retained_bytes));
        }
        items.push(item);
    }
    Ok(summarize_purpose_review(requests.len(), apply, items))
}

/// Return retained string bytes for one report row after per-field admission.
fn purpose_review_item_bytes(item: &PurposeReviewItem) -> Result<usize, CliError> {
    let mut total = 0usize;
    for (name, value, maximum) in [
        ("path", item.path.as_str(), MAX_PURPOSE_REVIEW_PATH_BYTES),
        (
            "current_status",
            item.current_status.as_str(),
            MAX_PURPOSE_REVIEW_FIELD_BYTES,
        ),
        (
            "current_source",
            item.current_source.as_str(),
            MAX_PURPOSE_REVIEW_FIELD_BYTES,
        ),
        (
            "purpose",
            item.purpose.as_str(),
            MAX_PURPOSE_REVIEW_FIELD_BYTES,
        ),
        (
            PURPOSE_REVIEW_REPORT_ERROR_FIELD,
            item.error.as_str(),
            MAX_PURPOSE_REVIEW_FIELD_BYTES,
        ),
    ] {
        if value.len() > maximum {
            return Err(CliError::InvalidInput(format!(
                "purpose review report field {name} contains {} bytes; maximum is {maximum}",
                value.len()
            )));
        }
        total = total
            .checked_add(value.len())
            .ok_or_else(|| purpose_review_report_too_large(usize::MAX))?;
    }
    total = total
        .checked_add(item.classification.map_or(0, |value| value.as_str().len()))
        .ok_or_else(|| purpose_review_report_too_large(usize::MAX))?;
    Ok(total)
}

/// Enforce exact supported adapter output caps for one completed report.
fn validate_purpose_review_report(report: &PurposeReviewReport) -> Result<(), CliError> {
    let json_bytes = serde_json::to_string_pretty(report)?
        .len()
        .checked_add(1)
        .ok_or_else(|| purpose_review_report_too_large(usize::MAX))?;
    if json_bytes > MAX_PURPOSE_REVIEW_REPORT_BYTES {
        return Err(purpose_review_report_too_large(json_bytes));
    }
    let toon_bytes = render_purpose_review_report(report).len();
    if toon_bytes > MAX_PURPOSE_REVIEW_REPORT_BYTES {
        return Err(purpose_review_report_too_large(toon_bytes));
    }
    Ok(())
}

/// Build the stable purpose-review report/output limit failure.
fn purpose_review_report_too_large(actual: usize) -> CliError {
    CliError::InvalidInput(format!(
        "purpose review report contains {actual} bytes; maximum is {MAX_PURPOSE_REVIEW_REPORT_BYTES}"
    ))
}

/// Apply one host-selected conditional batch with one database writer transaction.
fn apply_conditional_purpose_reviews(
    store: &AtlasStore,
    requests: &[PurposeReviewRequest],
) -> Result<PurposeReviewReport, CliError> {
    let prepared = requests
        .iter()
        .map(|request| {
            let path = validated_repo_node_key(Path::new(&request.path)).map_err(|source| {
                CliError::InvalidInput(format!(
                    "invalid purpose review path {:?}: {source}",
                    request.path
                ))
            })?;
            let purpose = request
                .purpose
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| {
                    CliError::InvalidInput(
                        "conditional purpose review requires an explicit reviewed purpose"
                            .to_string(),
                    )
                })?
                .to_string();
            let task = request.task.clone().ok_or_else(|| {
                CliError::InvalidInput(
                    "conditional purpose review requires task, work_key, and state_token together"
                        .to_string(),
                )
            })?;
            let work_key = request.work_key.clone().ok_or_else(|| {
                CliError::InvalidInput(
                    "conditional purpose review requires task, work_key, and state_token together"
                        .to_string(),
                )
            })?;
            let state_token = request.state_token.clone().ok_or_else(|| {
                CliError::InvalidInput(
                    "conditional purpose review requires task, work_key, and state_token together"
                        .to_string(),
                )
            })?;
            Ok((
                path.clone(),
                purpose.clone(),
                PurposeConditionalApplyRequest {
                    task,
                    path,
                    work_key,
                    state_token,
                    purpose,
                },
            ))
        })
        .collect::<Result<Vec<_>, CliError>>()?;
    let database_requests = prepared
        .iter()
        .map(|(_, _, request)| request.clone())
        .collect::<Vec<_>>();
    let results = store.conditionally_set_purposes(&database_requests)?;
    let items = prepared
        .into_iter()
        .zip(results)
        .map(|((path, purpose, _), result)| {
            debug_assert_eq!(path, result.path);
            PurposeReviewItem {
                path,
                classification: None,
                action: conditional_purpose_review_action(result.state, true),
                current_status: result
                    .current_purpose
                    .as_ref()
                    .map(|purpose| purpose.status.to_string())
                    .unwrap_or_default(),
                current_source: result
                    .current_purpose
                    .as_ref()
                    .map(|purpose| purpose.source.to_string())
                    .unwrap_or_default(),
                purpose,
                error: String::new(),
            }
        })
        .collect::<Vec<_>>();
    Ok(summarize_purpose_review(requests.len(), true, items))
}

/// Return whether a row carries one complete queue-bound conditional review.
fn is_complete_conditional_purpose_review(request: &PurposeReviewRequest) -> bool {
    request.task.is_some()
        && request.work_key.is_some()
        && request.state_token.is_some()
        && request
            .purpose
            .as_deref()
            .is_some_and(|purpose| !purpose.trim().is_empty())
}

/// Return whether a row attempts to use queue-bound conditional review.
fn has_conditional_purpose_review_field(request: &PurposeReviewRequest) -> bool {
    request.task.is_some() || request.work_key.is_some() || request.state_token.is_some()
}

/// Aggregate stable batch counters from per-path review outcomes.
fn summarize_purpose_review(
    total: usize,
    applied: bool,
    items: Vec<PurposeReviewItem>,
) -> PurposeReviewReport {
    let changed = items
        .iter()
        .filter(|item| {
            matches!(
                item.action,
                PurposeReviewAction::Review | PurposeReviewAction::WouldReview
            )
        })
        .count();
    let skipped = items
        .iter()
        .filter(|item| {
            matches!(
                item.action,
                PurposeReviewAction::Skip | PurposeReviewAction::Accepted
            )
        })
        .count();
    let conflicts = items
        .iter()
        .filter(|item| {
            matches!(
                item.action,
                PurposeReviewAction::Stale
                    | PurposeReviewAction::Accepted
                    | PurposeReviewAction::Unavailable
            )
        })
        .count();
    let failed = items.iter().filter(|item| !item.error.is_empty()).count();
    PurposeReviewReport {
        applied,
        total,
        changed,
        skipped,
        conflicts,
        failed,
        items,
    }
}

/// Validate and optionally apply one agent-reviewed purpose record.
fn review_purpose_request(
    store: &AtlasStore,
    request: &PurposeReviewRequest,
    apply: bool,
) -> Result<PurposeReviewItem, CliError> {
    let path = validated_repo_node_key(Path::new(&request.path)).map_err(|source| {
        CliError::InvalidInput(format!(
            "invalid purpose review path {:?}: {source}",
            request.path
        ))
    })?;
    let conditional = match (
        request.task.as_deref(),
        request.work_key.as_deref(),
        request.state_token.as_deref(),
    ) {
        (Some(task), Some(work_key), Some(state_token)) => Some((task, work_key, state_token)),
        (None, None, None) => None,
        _ => {
            return Ok(PurposeReviewItem {
                path,
                classification: None,
                action: PurposeReviewAction::Error,
                current_status: String::new(),
                current_source: String::new(),
                purpose: request.purpose.clone().unwrap_or_default(),
                error:
                    "conditional purpose review requires task, work_key, and state_token together"
                        .to_string(),
            });
        }
    };
    if let Some((task, work_key, state_token)) = conditional {
        let reviewed_purpose = request
            .purpose
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let Some(reviewed_purpose) = reviewed_purpose else {
            return Ok(PurposeReviewItem {
                path,
                classification: None,
                action: PurposeReviewAction::Error,
                current_status: String::new(),
                current_source: String::new(),
                purpose: String::new(),
                error: "conditional purpose review requires an explicit reviewed purpose"
                    .to_string(),
            });
        };
        let state = if apply {
            store.conditionally_set_purpose(task, &path, work_key, state_token, reviewed_purpose)?
        } else {
            preview_conditional_purpose_review(store, task, &path, work_key, state_token)?
        };
        let current = store.load_node_by_path(&path)?;
        return Ok(PurposeReviewItem {
            path,
            classification: None,
            action: conditional_purpose_review_action(state, apply),
            current_status: current
                .as_ref()
                .map(|node| node.purpose.status.to_string())
                .unwrap_or_default(),
            current_source: current
                .as_ref()
                .map(|node| node.purpose.source.to_string())
                .unwrap_or_default(),
            purpose: reviewed_purpose.to_string(),
            error: String::new(),
        });
    }
    let Some(indexed) = store.load_node_by_path(&path)? else {
        return Ok(PurposeReviewItem {
            path,
            classification: None,
            action: PurposeReviewAction::Error,
            current_status: String::new(),
            current_source: String::new(),
            purpose: request.purpose.clone().unwrap_or_default(),
            error: "path is not indexed".to_string(),
        });
    };
    let current_status = indexed.purpose.status.to_string();
    let current_source = indexed.purpose.source.to_string();
    let current_purpose = indexed.purpose.purpose.clone().unwrap_or_default();
    let explicit_purpose = request
        .purpose
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let Some(reviewed_purpose) = explicit_purpose.or_else(|| {
        request
            .confirm_existing
            .then_some(current_purpose.as_str())
            .filter(|value| !value.trim().is_empty())
    }) else {
        return Ok(PurposeReviewItem {
            path,
            classification: None,
            action: PurposeReviewAction::Error,
            current_status,
            current_source,
            purpose: String::new(),
            error: "provide a reviewed purpose or set confirm_existing=true".to_string(),
        });
    };

    if request.confirm_existing
        && explicit_purpose.is_none()
        && (indexed.purpose.status == PurposeStatus::Suggested
            || indexed.purpose.source == PurposeSource::Generated)
    {
        return Ok(PurposeReviewItem {
            path,
            classification: None,
            action: PurposeReviewAction::Error,
            current_status,
            current_source,
            purpose: current_purpose,
            error: "generated suggestions require an explicit reviewed purpose".to_string(),
        });
    }

    let reviewed_purpose = reviewed_purpose.trim().to_string();
    let action = if indexed.purpose.agent_reviewed() && current_purpose == reviewed_purpose {
        PurposeReviewAction::Skip
    } else if apply {
        store.set_purpose(&path, &reviewed_purpose, PurposeSource::Agent)?;
        PurposeReviewAction::Review
    } else {
        PurposeReviewAction::WouldReview
    };
    Ok(PurposeReviewItem {
        path,
        classification: None,
        action,
        current_status,
        current_source,
        purpose: reviewed_purpose,
        error: String::new(),
    })
}

/// Preview one conditional review against the current queue state without writing.
fn preview_conditional_purpose_review(
    store: &AtlasStore,
    task: &str,
    path: &str,
    work_key: &str,
    state_token: &str,
) -> Result<PurposeConditionalApplyState, CliError> {
    let batch = store.load_purpose_curation_batch(task, &[path.to_string()])?;
    if let Some(candidate) = batch.items.first() {
        return Ok(
            if candidate.work_key == work_key && candidate.state_token == state_token {
                PurposeConditionalApplyState::Applied
            } else {
                PurposeConditionalApplyState::Stale
            },
        );
    }
    Ok(store
        .load_node_by_path(path)?
        .map_or(PurposeConditionalApplyState::PathUnavailable, |_node| {
            PurposeConditionalApplyState::Accepted
        }))
}

/// Map database conditional-apply state into the stable review action contract.
const fn conditional_purpose_review_action(
    state: PurposeConditionalApplyState,
    apply: bool,
) -> PurposeReviewAction {
    match state {
        PurposeConditionalApplyState::Applied if apply => PurposeReviewAction::Review,
        PurposeConditionalApplyState::Applied => PurposeReviewAction::WouldReview,
        PurposeConditionalApplyState::Stale => PurposeReviewAction::Stale,
        PurposeConditionalApplyState::Accepted => PurposeReviewAction::Accepted,
        PurposeConditionalApplyState::PathUnavailable => PurposeReviewAction::Unavailable,
    }
}

/// Build a purpose curation queue from the bounded health page.
pub(crate) fn purpose_curation_page(
    store: &AtlasStore,
    query: &HealthQuery,
    task: &str,
) -> Result<PurposeCurationPage, CliError> {
    let page = store.purpose_curation_findings_page_current(query)?;
    let paths = page
        .findings
        .iter()
        .map(|finding| finding.path.clone())
        .collect::<Vec<_>>();
    let batch = store.load_purpose_curation_batch(task, &paths)?;
    let file_paths = batch
        .items
        .iter()
        .filter(|candidate| candidate.node.node.kind == NodeKind::File)
        .map(|candidate| candidate.node.node.path.clone())
        .collect::<Vec<_>>();
    let classifications = store
        .file_content_classifications_for_paths(&file_paths)?
        .into_iter()
        .map(|row| (row.path, row.classification))
        .collect::<HashMap<_, _>>();
    let project_instance_id = batch.project_instance_id.to_string();
    let active_generation = batch.active_generation.get();
    let task = batch.task.clone();
    let work_key = batch.work_key.clone();
    let candidates = batch
        .items
        .into_iter()
        .map(|candidate| (candidate.node.node.path.clone(), candidate))
        .collect::<HashMap<_, _>>();
    let items = page
        .findings
        .iter()
        .filter_map(|finding| {
            let candidate = candidates.get(&finding.path)?;
            let node = &candidate.node;
            let review_signal = purpose_review_signal(&node.node, &node.purpose);
            Some(PurposeCurationItem {
                work_key: candidate.work_key.clone(),
                state_token: candidate.state_token.clone(),
                severity: health_severity_name(finding.severity).to_string(),
                id: finding.id.clone(),
                category: finding.category.clone(),
                path: finding.path.clone(),
                related_path: finding.related_path.clone().unwrap_or_default(),
                kind: node.node.kind.to_string(),
                language: node.node.language.clone().unwrap_or_default(),
                classification: classifications.get(&finding.path).copied(),
                purpose: node.purpose.purpose.clone().unwrap_or_default(),
                purpose_status: node.purpose.status.to_string(),
                purpose_source: node.purpose.source.to_string(),
                purpose_agent_reviewed: node.purpose.agent_reviewed(),
                review_priority: review_signal.priority.to_string(),
                review_reason: review_signal.reason.to_string(),
                content_summary: node.summary.clone().unwrap_or_default(),
                recommendation: "Inspect bounded context, then use conditional purpose review with this task, work_key, and state_token."
                    .to_string(),
            })
        })
        .collect::<Vec<_>>();
    let returned = items.len();
    Ok(PurposeCurationPage {
        project_instance_id,
        active_generation,
        task,
        work_key,
        actionable: returned > 0,
        curation_scope: purpose_queue_curation_scope(query),
        total: page.total,
        unfiltered_total: page.unfiltered_total,
        returned,
        start_index: page.start_index,
        limit: page.limit,
        max_limit: MAX_HEALTH_LIMIT,
        next_start_index: health_next_start_index(&page),
        truncated: health_next_start_index(&page).is_some(),
        source_only: query.scope.is_source_focused(),
        folder_scope: purpose_queue_folder_scope(query).to_string(),
        file_scope: purpose_queue_file_scope(query).to_string(),
        category: query.category.clone().unwrap_or_default(),
        severity: query.severity.map_or("", health_severity_name).to_string(),
        path_prefix: query.path_prefix.clone().unwrap_or_default(),
        summary_only: query.summary_only,
        items,
    })
}

/// Render a bounded health page as compact TOON.
pub(crate) fn render_health_page(page: &HealthFindingsPage, query: &HealthQuery) -> String {
    let rows = page
        .findings
        .iter()
        .map(|finding| {
            json!({
                "severity": health_severity_name(finding.severity),
                "id": finding.id,
                "category": finding.category,
                "path": finding.path,
                "related_path": finding.related_path.as_deref().unwrap_or(""),
                "message": finding.message,
                "recommendation": finding.recommendation,
            })
        })
        .collect::<Vec<_>>();
    encode_agent_payload(&json!({
        "health": {
            "total": page.total,
            "unfiltered_total": page.unfiltered_total,
            "returned": page.returned,
            "start_index": page.start_index,
            "limit": page.limit,
            "max_limit": MAX_HEALTH_LIMIT,
            "next_start_index": health_next_start_index(page),
            "truncated": health_next_start_index(page).is_some(),
            "summary_only": query.summary_only,
            "source_only": query.scope.is_source_focused(),
            "category": query.category.as_deref().unwrap_or(""),
            "severity": query.severity.map_or("", health_severity_name),
            "path_prefix": query.path_prefix.as_deref().unwrap_or(""),
        },
        "health_findings": rows,
    }))
}

/// Render one bounded current coverage page as compact TOON.
pub(crate) fn render_coverage_report(report: &CoverageDiscoveryReport) -> String {
    encode_agent_payload(&json!({ "coverage": report }))
}

/// Render a purpose curation queue as compact TOON.
pub(crate) fn render_purpose_curation_page(page: &PurposeCurationPage) -> String {
    encode_agent_payload(&json!({
        "purpose_curation": {
            "project_instance_id": page.project_instance_id,
            "active_generation": page.active_generation,
            "task": page.task,
            "work_key": page.work_key,
            "actionable": page.actionable,
            "curation_scope": page.curation_scope,
            "total": page.total,
            "unfiltered_total": page.unfiltered_total,
            "returned": page.returned,
            "start_index": page.start_index,
            "limit": page.limit,
            "max_limit": page.max_limit,
            "next_start_index": page.next_start_index,
            "truncated": page.truncated,
            "source_only": page.source_only,
            "folder_scope": page.folder_scope,
            "file_scope": page.file_scope,
            "category": page.category,
            "severity": page.severity,
            "path_prefix": page.path_prefix,
            "summary_only": page.summary_only,
        },
        "purpose_curation_items": page.items,
    }))
}

/// Render a batch purpose review report as compact TOON.
pub(crate) fn render_purpose_review_report(report: &PurposeReviewReport) -> String {
    encode_agent_payload(&json!({
        "purpose_review": {
            "applied": report.applied,
            "total": report.total,
            "changed": report.changed,
            "skipped": report.skipped,
            "conflicts": report.conflicts,
            "failed": report.failed,
        },
        "purpose_review_items": report.items,
    }))
}

/// Return the folder inclusion scope for purpose curation metadata.
fn purpose_queue_folder_scope(query: &HealthQuery) -> &'static str {
    match query.scope {
        HealthScope::SourceOnly | HealthScope::PurposeWithSourceFiles => "source_relevant",
        _ => "all",
    }
}

/// Return the file inclusion scope for purpose curation metadata.
fn purpose_queue_file_scope(query: &HealthQuery) -> &'static str {
    match query.scope {
        HealthScope::PurposeDefault => "high_impact",
        HealthScope::PurposeWithAssets => "high_impact_and_assets",
        HealthScope::SourceOnly | HealthScope::PurposeWithSourceFiles => "all_source",
        HealthScope::All | HealthScope::PurposeStrict => "all",
    }
}

/// Return the truthful curation tier selected by explicit queue scope flags.
fn purpose_queue_curation_scope(query: &HealthQuery) -> &'static str {
    match query.scope {
        HealthScope::PurposeDefault => "low",
        HealthScope::PurposeWithAssets => "low_with_assets",
        HealthScope::SourceOnly | HealthScope::PurposeWithSourceFiles => "medium",
        HealthScope::All | HealthScope::PurposeStrict => "strict",
    }
}

/// Return a stable lowercase severity name.
pub(crate) fn health_severity_name(severity: Severity) -> &'static str {
    severity.as_str()
}

/// Return the next start index for a bounded health page.
fn health_next_start_index(page: &HealthFindingsPage) -> Option<usize> {
    let page_width = page.limit.min(page.total.saturating_sub(page.start_index));
    let page_end = page.start_index.saturating_add(page_width);
    if page_width == 0 || page_end >= page.total {
        None
    } else {
        Some(page_end)
    }
}

/// Estimate source tokens for repository paths referenced by symbols/relations.
pub(crate) fn estimated_source_tokens_for_paths<'a>(
    store: &AtlasStore,
    paths: impl Iterator<Item = &'a str>,
) -> Result<usize, CliError> {
    let mut seen = HashSet::new();
    let mut total = 0usize;
    for path in paths {
        if seen.insert(path.to_string()) {
            total = total.saturating_add(estimated_source_tokens_for_path(store, path)?);
        }
    }
    Ok(total)
}

/// Estimate source tokens for one indexed path, falling back safely for stale rows.
pub(crate) fn estimated_source_tokens_for_path(
    store: &AtlasStore,
    path: &str,
) -> Result<usize, CliError> {
    if let Some(indexed) = store.load_node_by_path(path)?
        && indexed.node.kind == NodeKind::File
    {
        return Ok(estimated_source_tokens_for_file_node(&indexed.node));
    }
    Ok(read_indexed_file_content(store, path).map_or_else(
        |_| estimate_tokens(path),
        |content| estimate_tokens(&content),
    ))
}

/// Persisted file-text index report.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct TextIndexReport {
    /// File nodes considered for indexed text.
    pub(crate) candidates: usize,
    /// UTF-8 files persisted for `SQLite`-backed search.
    pub(crate) indexed: usize,
    /// Files skipped because text could not be decoded as UTF-8.
    pub(crate) binary_or_non_utf8: usize,
    /// Files skipped because they exceeded the configured text-index size cap.
    pub(crate) too_large: usize,
    /// Total files skipped from the persisted text index.
    pub(crate) skipped: usize,
    /// Maximum UTF-8 file size persisted into `SQLite` text search.
    pub(crate) max_bytes: u64,
    /// Source bytes stored in the text index.
    pub(crate) bytes: usize,
}

/// Deterministic structural-summary refresh report.
#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct StructuralSummaryReport {
    /// Indexed files considered for structural summaries.
    pub(crate) candidates: usize,
    /// Files whose observed summaries were refreshed.
    pub(crate) summarized: usize,
    /// Existing observed summaries cleared because current content was not summarizable.
    pub(crate) cleared: usize,
    /// Files skipped because they exceeded the parser size limit.
    pub(crate) too_large: usize,
    /// Files skipped because content was not valid UTF-8.
    pub(crate) binary_or_non_utf8: usize,
    /// Generated purpose suggestions that still need agent review.
    pub(crate) purpose_suggestions: usize,
}

/// Options controlling full-text persistence for `SQLite` search.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TextIndexOptions {
    /// Maximum UTF-8 file size persisted into `SQLite` text search.
    pub(crate) max_bytes: u64,
}

impl TextIndexOptions {
    /// Create text-index options from config and command overrides.
    pub(crate) fn new(max_bytes: u64) -> Self {
        Self { max_bytes }
    }
}

/// Reuse only within this batch and the aggregate publication budget.
/// A full scratch allowance falls back to ordinary bounded symbol extraction.
const DOCUMENT_REUSE_BYTES: usize = 8 * 1024 * 1024;

/// Text paired with the original extraction, when retained by this exact row.
type VerifiedText<'a> = (
    &'a IndexedFileText,
    Option<&'a projectatlas_symbols::DocumentFacts>,
);

/// Outcome of considering one file for persisted text search.
#[derive(Clone, Debug)]
pub(crate) struct TextIndexRow {
    /// Repository-relative path considered for text indexing.
    path: String,
    /// Persistable text row when the file is search-indexed.
    text: Option<IndexedFileText>,
    /// Exact parser evidence for the original document bytes, never persisted here.
    document: Option<Box<projectatlas_symbols::DocumentFacts>>,
    /// Indexing outcome for reporting.
    reason: TextIndexSkipReason,
}

/// Persisted text refresh result plus rows reused by structural summarizers.
pub(crate) struct TextIndexRefresh {
    /// Aggregate report rendered to callers.
    pub(crate) report: TextIndexReport,
    /// Per-file text outcomes from the same scan batch.
    pub(crate) rows: Vec<TextIndexRow>,
}

/// Text-index outcome categories.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TextIndexSkipReason {
    /// File text was persisted for search.
    Indexed,
    /// File exceeded the configured text-index size cap.
    TooLarge,
    /// File was binary or not valid UTF-8.
    BinaryOrNonUtf8,
}

/// Symbol graph build report.
#[derive(Debug, Serialize)]
pub(crate) struct SymbolBuildReport {
    /// Indexed file candidates considered for symbols.
    pub(crate) candidates: usize,
    /// Files parsed during this build.
    pub(crate) parsed: usize,
    /// Files skipped because they were unchanged and already had symbols.
    pub(crate) unchanged: usize,
    /// Files skipped because they exceeded the configured size limit.
    pub(crate) too_large: usize,
    /// Files skipped because content was not valid UTF-8.
    pub(crate) binary_or_non_utf8: usize,
    /// Files skipped because the build deadline was reached.
    pub(crate) timed_out: usize,
    /// Worker thread count used for parser work.
    pub(crate) max_workers: usize,
    /// Optional timeout seconds requested for parser work.
    pub(crate) timeout_seconds: Option<u64>,
    /// Symbols persisted.
    pub(crate) symbols: usize,
    /// Relations persisted.
    pub(crate) relations: usize,
    /// Node summaries refreshed from symbol graphs.
    pub(crate) summaries: usize,
    /// Generated purpose suggestions that still need agent review.
    pub(crate) purpose_suggestions: usize,
}

/// Filesystem and derived facts prepared before acquiring the `SQLite` writer.
struct IndexPublicationBatch {
    /// Selected same-clock budget retained through final validation and publication.
    automatic_timeout: Duration,
    /// Complete publication generation observed before source preparation.
    base_generation: IndexGeneration,
    /// Derivation contract bound to every staged projection.
    contract_fingerprint: String,
    /// Canonical selected source root.
    root: PathBuf,
    /// Full or affected-path node mutation plus the final expected source state.
    nodes: NodePublicationBatch,
    /// Optional legacy-purpose inputs consumed by a full scan.
    purpose_import: Option<PurposeImportSnapshot>,
    /// Repository paths whose persisted source text must be replaced.
    text_paths: Vec<String>,
    /// Prepared persisted source-text rows and report.
    text: TextIndexRefresh,
    /// Prepared registry-owned or bounded-text fallback roles.
    content_classifications: Vec<FileContentClassification>,
    /// Prepared symbol graph, summary, and suggestion mutations.
    symbols: SymbolBuildStage,
    /// Prepared normalized repository graph and canonical resolution-key mutation.
    graph: graph_projection::StagedRepositoryGraph,
    /// Prepared structural-summary and suggestion mutations.
    structural_summaries: StructuralSummaryStage,
}

/// Node mutations owned by one full or incremental publication.
enum NodePublicationBatch {
    /// Replace the complete observed source tree.
    Full {
        /// Complete staged node set.
        nodes: Vec<Node>,
    },
    /// Apply a bounded changed-path delta.
    Incremental {
        /// Added or modified nodes.
        nodes: Vec<Node>,
        /// Deleted paths and descendants to mark absent.
        absent_paths: Vec<String>,
        /// Complete expected source state used only for pre-publication revalidation.
        expected_nodes: Vec<Node>,
    },
}

impl NodePublicationBatch {
    /// Return the complete source state that must still exist before publication.
    fn expected_nodes(&self) -> &[Node] {
        match self {
            Self::Full { nodes } => nodes,
            Self::Incremental { expected_nodes, .. } => expected_nodes,
        }
    }
}

/// Reports produced after a staged batch commits successfully.
pub(crate) struct IndexPublicationOutcome {
    /// Legacy-purpose import decisions made against current authored state.
    purpose_import: PurposeImportReport,
    /// Persisted source-text report.
    text_index: TextIndexReport,
    /// Deterministic structural-summary report.
    structural_summaries: StructuralSummaryReport,
    /// Deep symbol graph report.
    symbols: SymbolBuildReport,
}

/// Symbol mutations retained outside the `SQLite` writer transaction.
struct SymbolBuildStage {
    /// Aggregate symbol build report.
    report: SymbolBuildReport,
    /// Deterministically ordered projection changes.
    changes: Vec<SymbolProjectionChange>,
    /// Retained parser-output string bytes admitted by the resource boundary.
    retained_bytes: u64,
    /// Source identity details captured while sanitizing parser output.
    identity_admission: graph_projection::GraphIdentityAdmission,
}

/// One closed symbol projection mutation.
enum SymbolProjectionChange {
    /// Persist one successfully parsed graph and its derived metadata.
    Parsed(SymbolParseSuccess),
    /// Clear stale symbol output for a skipped source file.
    Clear {
        /// Repository-relative path.
        path: String,
        /// Detected language used to preserve structural summaries where applicable.
        language: Option<String>,
    },
}

/// Structural summary mutations retained outside the `SQLite` writer transaction.
struct StructuralSummaryStage {
    /// Aggregate structural-summary report.
    report: StructuralSummaryReport,
    /// Deterministically ordered summary changes.
    changes: Vec<StructuralSummaryChange>,
    /// Retained summary and suggestion string bytes.
    retained_bytes: u64,
}

/// One file's closed structural-summary derivation.
#[derive(Default)]
struct StructuralSummaryDerivation {
    /// Optional persistence mutation for this file.
    change: Option<StructuralSummaryChange>,
    /// Observed summaries derived or reused.
    summarized: usize,
    /// Existing observed summaries cleared.
    cleared: usize,
    /// Files cleared because they exceeded the parser limit.
    too_large: usize,
    /// Files cleared because their content was not valid text.
    binary_or_non_utf8: usize,
    /// Unapproved purpose suggestions derived from observed summaries.
    purpose_suggestions: usize,
    /// String bytes retained until publication.
    retained_bytes: u64,
}

/// One closed structural-summary projection mutation.
enum StructuralSummaryChange {
    /// Replace one observed summary and optional unreviewed purpose suggestion.
    Set {
        /// Repository-relative path.
        path: String,
        /// Deterministic observed summary.
        summary: String,
        /// Optional generated purpose suggestion.
        purpose_suggestion: Option<String>,
    },
    /// Clear a stale observed summary.
    Clear {
        /// Repository-relative path.
        path: String,
    },
}

/// Watch command report.
#[derive(Debug, Serialize)]
pub(crate) struct WatchReport {
    /// Watcher mode.
    pub(crate) mode: String,
    /// Completed refresh cycles.
    pub(crate) cycles: usize,
    /// Whether the command ran a single refresh and exited.
    pub(crate) once: bool,
    /// Reason the watcher fell back from event mode, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) fallback_reason: Option<String>,
    /// Last persisted text search index report.
    pub(crate) text_index: TextIndexReport,
    /// Last structural summary refresh report.
    pub(crate) structural_summaries: StructuralSummaryReport,
    /// Last symbol refresh report.
    pub(crate) last_symbols: SymbolBuildReport,
}

impl WatchReport {
    /// Report one verified unchanged pass without claiming parse or publication work.
    pub(crate) fn unchanged(text_options: TextIndexOptions) -> Self {
        Self::from_refresh(empty_index_refresh_report(text_options))
    }

    /// Render one complete shared refresh outcome consistently across adapters.
    pub(crate) fn from_refresh(refresh: IndexRefreshReport) -> Self {
        Self {
            mode: WATCH_MODE_ONCE.to_string(),
            cycles: 1,
            once: true,
            fallback_reason: None,
            text_index: refresh.text_index,
            structural_summaries: refresh.structural_summaries,
            last_symbols: refresh.symbols,
        }
    }
}

/// Debounced filesystem changes observed by watcher mode.
#[derive(Debug, Default)]
pub(crate) struct WatchChangeSet {
    /// Whether a full scan is required for correctness.
    requires_full_scan: bool,
    /// Relevant native paths from event batches.
    paths: HashSet<PathBuf>,
    /// Safe repository paths that can invalidate document-target resolution
    /// even when the target is not itself indexable.
    document_paths: HashSet<PathBuf>,
}

impl WatchChangeSet {
    /// Return whether there is work to refresh.
    fn has_changes(&self) -> bool {
        self.requires_full_scan || !self.paths.is_empty() || !self.document_paths.is_empty()
    }

    /// Merge another event batch into this set.
    fn merge(&mut self, other: Self) {
        self.requires_full_scan |= other.requires_full_scan;
        self.paths.extend(other.paths);
        self.document_paths.extend(other.document_paths);
    }
}

/// Legacy purpose cleanup report.
#[derive(Debug, Serialize)]
pub(crate) struct LegacyPurposeReport {
    /// Whether files were modified.
    pub(crate) applied: bool,
    /// Number of `.purpose` files found.
    pub(crate) purpose_files_found: usize,
    /// Number of `.purpose` files removed.
    pub(crate) purpose_files_removed: usize,
    /// Source header candidates found.
    pub(crate) source_header_candidates: Vec<String>,
    /// Legacy purpose file paths.
    pub(crate) purpose_files: Vec<String>,
}

/// Local settings report.
#[derive(Debug, Serialize)]
pub(crate) struct SettingsReport {
    /// Runtime cache directory that owns local `ProjectAtlas` state.
    pub(crate) cache_dir: PathStatus,
    /// `SQLite` database file status.
    pub(crate) db: PathStatus,
    /// `SQLite` write-ahead log file status.
    pub(crate) db_wal: PathStatus,
    /// `SQLite` shared-memory sidecar file status.
    pub(crate) db_shm: PathStatus,
    /// `SQLite` rollback journal sidecar file status.
    pub(crate) db_journal: PathStatus,
    /// Project-local MCP configuration file status.
    pub(crate) mcp_config: PathStatus,
    /// Config file used for map/lint/scan imports, when discovered.
    pub(crate) config_path: Option<String>,
    /// Repository root used by map/lint config.
    pub(crate) repo_root: Option<String>,
    /// Source that selected the repository root.
    pub(crate) root_detection_source: String,
    /// Whether config and DB root metadata agree.
    pub(crate) root_verified: bool,
    /// Root mismatches that should be fixed before trusting the binding.
    pub(crate) root_mismatches: Vec<String>,
    /// Generated map path.
    pub(crate) map_path: Option<String>,
    /// Non-source summary path.
    pub(crate) nonsource_files_path: Option<String>,
    /// Default output format.
    pub(crate) default_format: String,
    /// Default search case sensitivity.
    pub(crate) default_search_case_sensitive: bool,
    /// Source used by search commands.
    pub(crate) search_source: String,
    /// Maximum UTF-8 file size persisted into `SQLite` text search.
    pub(crate) text_index_max_bytes: u64,
    /// Watcher runtime status.
    pub(crate) watcher: WatchStatusReport,
    /// Current index statistics, if the index exists.
    pub(crate) index: Option<SettingsIndexStats>,
    /// Content-free telemetry retention and maintenance state, when the index exists.
    pub(crate) telemetry: Option<TelemetryRetentionState>,
    /// Content-free Memory Atlas capability, budgets, and revisions.
    pub(crate) memory_atlas: crate::memory::MemorySettings,
    /// Read-only schema, publication, coverage, and `SQLite` operating diagnostics.
    pub(crate) database: DatabaseSettingsReport,
    /// Content-free language capability registry identity and derived counts.
    pub(crate) language_registry: LanguageRegistryReport,
    /// Closed classified-content navigation surface supported by this runtime.
    pub(crate) classified_navigation: SettingsClassifiedNavigationReport,
    /// Digest of the currently implemented provider-backed relation contract.
    pub(crate) semantic_relation_contract_digest: String,
    /// Versioned accepted relation-family inventory and lifecycle state.
    pub(crate) relation_family_inventory: RelationFamilyInventoryReport,
    /// Typed search-mode readiness without an implicit index build.
    pub(crate) search: SettingsSearchReport,
    /// Content-free optional parser-pack lifecycle state.
    pub(crate) optional_parser_pack: OptionalParserSettingsReport,
}

/// Content-free classified navigation capabilities shared by CLI and MCP settings.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct SettingsClassifiedNavigationReport {
    /// Closed persisted content roles.
    pub(crate) classifications: [ContentClassification; 5],
    /// Caller-visible explicit selection values.
    pub(crate) selections: [ContentSelection; 3],
    /// Canonical stored document relation.
    pub(crate) document_relation: &'static str,
    /// Inbound adapter view over the same stored relation.
    pub(crate) inbound_document_view: &'static str,
}

/// Return the closed classified navigation contract without inspecting private data.
pub(crate) fn classified_navigation_capabilities() -> SettingsClassifiedNavigationReport {
    SettingsClassifiedNavigationReport {
        classifications: [
            ContentClassification::Source,
            ContentClassification::Documentation,
            ContentClassification::ConfigurationData,
            ContentClassification::OtherText,
            ContentClassification::Opaque,
        ],
        selections: [
            ContentSelection::Source,
            ContentSelection::Documentation,
            ContentSelection::Both,
        ],
        document_relation: GraphRelationKind::Extended(ExtendedRelationKind::Documents).as_str(),
        inbound_document_view: "documented_by",
    }
}

/// Readiness of one settings capability.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SettingsCapabilityState {
    /// The capability has usable persisted state.
    Ready,
    /// The capability is implemented but the selected index has no rows yet.
    Empty,
    /// The capability is not available in the current runtime/index combination.
    Unavailable,
}

/// Typed settings projection for one search mode.
#[derive(Debug, Serialize)]
pub(crate) struct SettingsSearchModeReport {
    /// Current readiness.
    pub(crate) state: SettingsCapabilityState,
}

/// Typed lexical-search settings projection.
#[derive(Debug, Serialize)]
pub(crate) struct SettingsLexicalSearchReport {
    /// Current readiness.
    pub(crate) state: SettingsCapabilityState,
    /// Authoritative source searched by the correctness path.
    pub(crate) source: &'static str,
    /// Whether returned candidates are verified against persisted exact text.
    pub(crate) exact_verification: bool,
}

/// Content-free readiness for supported and planned search modes.
#[derive(Debug, Serialize)]
pub(crate) struct SettingsSearchReport {
    /// Compatible default when no explicit mode is supplied.
    pub(crate) default_mode: &'static str,
    /// Deterministic persisted-text search.
    pub(crate) lexical: SettingsLexicalSearchReport,
    /// Optional FTS candidate acceleration.
    pub(crate) fts: SettingsSearchModeReport,
    /// Optional semantic retrieval.
    pub(crate) semantic: SettingsSearchModeReport,
    /// Optional lexical-complete hybrid retrieval.
    pub(crate) hybrid: SettingsSearchModeReport,
}

/// Optional parser state present in both feature-enabled and default-core-only builds.
#[derive(Debug, Serialize)]
pub(crate) struct OptionalParserSettingsReport {
    /// Whether the supervised optional-parser lifecycle is compiled into this binary.
    pub(crate) compiled: bool,
    /// Bounded lifecycle metadata when the supervisor feature is present.
    #[cfg(feature = "optional-parser-supervisor")]
    pub(crate) lifecycle: OptionalParserPackLifecycleReport,
    /// Honest state for a binary compiled without the optional lifecycle.
    #[cfg(not(feature = "optional-parser-supervisor"))]
    pub(crate) state: &'static str,
}

/// Filesystem status for a diagnostic path.
#[derive(Debug, Serialize)]
pub(crate) struct PathStatus {
    /// Lossless UTF-8 path, when one is available.
    pub(crate) path: Option<String>,
    /// Whether the path exists.
    pub(crate) exists: bool,
    /// File size in bytes when the path is an existing file.
    pub(crate) size_bytes: Option<u64>,
}

/// Indexed state summary for settings diagnostics.
#[derive(Debug, Serialize)]
pub(crate) struct SettingsIndexStats {
    /// Canonical project root stored in the index metadata.
    pub(crate) project_root: Option<String>,
    /// Indexed file count.
    pub(crate) files: usize,
    /// Indexed folder count.
    pub(crate) folders: usize,
    /// Missing purpose count.
    pub(crate) missing_purposes: usize,
    /// Stale purpose count.
    pub(crate) stale_purposes: usize,
    /// Suggested purpose count.
    pub(crate) suggested_purposes: usize,
    /// Persisted searchable text rows.
    pub(crate) indexed_text_files: usize,
    /// Persisted searchable text bytes.
    pub(crate) indexed_text_bytes: usize,
    /// Persisted symbol count.
    pub(crate) symbols: usize,
    /// Persisted symbol relation count.
    pub(crate) relations: usize,
    /// Token telemetry event count.
    pub(crate) token_calls: usize,
    /// Unresolved structural health finding count.
    pub(crate) health_findings: usize,
}

/// Watcher status report.
#[derive(Debug, Serialize)]
pub(crate) struct WatchStatusReport {
    /// Whether a watcher implementation is available in this binary.
    pub(crate) available: bool,
    /// Whether a watcher is active.
    pub(crate) active: bool,
    /// Watcher mode.
    pub(crate) mode: String,
    /// Whether event-backed watching is available.
    pub(crate) event_backend_available: bool,
    /// Operational recommendation.
    pub(crate) recommendation: String,
}

/// Runtime index/cache cleanup report.
#[derive(Debug, Serialize)]
pub(crate) struct ResetIndexReport {
    /// Whether files were modified.
    pub(crate) applied: bool,
    /// Whether the command only previewed paths.
    pub(crate) dry_run: bool,
    /// Runtime files selected for cleanup.
    files: Vec<PathStatus>,
    /// Number of selected files removed.
    pub(crate) removed: usize,
}

/// Build settings diagnostics shared by CLI and MCP.
pub(crate) fn build_settings_report(
    db: &Path,
    config_path: Option<&Path>,
    format: OutputFormat,
) -> Result<SettingsReport, CliError> {
    let admission = preflight_database_discovery(db, config_path, true)?;
    let db = admitted_database_path(db, admission.as_ref());
    let absolute_db = absolute_path(db)?;
    let resolved_config = resolved_mcp_config_path(&absolute_db, config_path)?;
    let config = if let Some(config_path) = resolved_config.as_deref() {
        load_atlas_config(Some(config_path))?
    } else {
        let project_root = default_mcp_project_root(&absolute_db, None)?;
        load_atlas_config_for_root(&project_root)?
    };
    let config_root_identity = CanonicalProjectRoot::from_path(&config.root).ok();
    let cache_dir = absolute_db
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let database = database_settings_report(&absolute_db)?;
    let (index, telemetry, file_text_fts, db_root_identity, db_root_matches_config, memory_state) =
        if database.schema.compatibility == DatabaseSchemaCompatibility::Current {
            let store = AtlasStore::open_read_only(&absolute_db)?;
            let db_root_identity = store.project_root_identity()?;
            let db_root_matches_config = config_root_identity
                .as_ref()
                .is_some_and(|config_root| store.project_root_identity_matches(config_root));
            let snapshot_publication = store.index_publication()?;
            let memory_state = db_root_matches_config
                .then(|| store.memory_store_state())
                .transpose()?;
            if settings_publication_matches(
                database.publication.as_ref(),
                snapshot_publication.as_ref(),
            ) {
                (
                    Some(settings_index_stats(&store)?),
                    Some(store.telemetry_retention_state()?),
                    Some(store.file_text_fts_state()?),
                    db_root_identity,
                    db_root_matches_config,
                    memory_state,
                )
            } else {
                (
                    None,
                    None,
                    None,
                    db_root_identity,
                    db_root_matches_config,
                    memory_state,
                )
            }
        } else {
            (None, None, None, None, false, None)
        };
    let repo_root = config_root_identity
        .as_ref()
        .and_then(|root| root.display_string().ok());
    let mut root_mismatches = Vec::new();
    if let (Some(db_root), Some(config_root)) =
        (db_root_identity.as_ref(), config_root_identity.as_ref())
    {
        if !db_root_matches_config {
            root_mismatches.push(format!(
                "db root {:?} does not match config root {:?}",
                db_root
                    .display_string()
                    .unwrap_or_else(|_| "<native display unavailable>".to_string()),
                config_root
                    .display_string()
                    .unwrap_or_else(|_| "<native display unavailable>".to_string())
            ));
        }
    } else if db_root_identity.is_some() != config_root_identity.is_some() {
        root_mismatches
            .push("db root and config root do not both have a usable native identity".to_string());
    }
    let root_detection_source = if resolved_config.is_some() {
        "config"
    } else if db_root_identity.is_some() {
        "db"
    } else {
        "db-path-or-cwd"
    }
    .to_string();
    let lexical_publication_ready = database.publication.as_ref().is_some_and(|publication| {
        publication.state == IndexPublicationState::Complete
            && publication.generation != IndexGeneration::ZERO
            && publication.contract_fingerprint_state == DatabasePublicationContractState::Valid
    });
    let lexical_state = match (lexical_publication_ready, index.as_ref()) {
        (true, Some(stats)) if stats.indexed_text_files == 0 => SettingsCapabilityState::Empty,
        (true, Some(_)) => SettingsCapabilityState::Ready,
        _ => SettingsCapabilityState::Unavailable,
    };
    let fts_state = match (lexical_publication_ready, file_text_fts.as_ref()) {
        (true, Some(state)) if !state.synchronized => SettingsCapabilityState::Unavailable,
        (true, Some(state)) if state.source_rows == 0 => SettingsCapabilityState::Empty,
        (true, Some(_)) => SettingsCapabilityState::Ready,
        _ => SettingsCapabilityState::Unavailable,
    };
    let search = SettingsSearchReport {
        default_mode: "lexical",
        lexical: SettingsLexicalSearchReport {
            state: lexical_state,
            source: "persisted_text",
            exact_verification: true,
        },
        fts: SettingsSearchModeReport { state: fts_state },
        semantic: SettingsSearchModeReport {
            state: SettingsCapabilityState::Unavailable,
        },
        hybrid: SettingsSearchModeReport {
            state: SettingsCapabilityState::Unavailable,
        },
    };
    #[cfg(feature = "optional-parser-supervisor")]
    let optional_parser_pack = OptionalParserSettingsReport {
        compiled: true,
        lifecycle: OptionalParserPackLifecycle::new(&config.root, None)?.status()?,
    };
    #[cfg(not(feature = "optional-parser-supervisor"))]
    let optional_parser_pack = OptionalParserSettingsReport {
        compiled: false,
        state: "compiled_unavailable",
    };
    Ok(SettingsReport {
        cache_dir: path_status(&cache_dir)?,
        db: path_status(&absolute_db)?,
        db_wal: path_status(&db_sidecar_path(&absolute_db, "wal"))?,
        db_shm: path_status(&db_sidecar_path(&absolute_db, "shm"))?,
        db_journal: path_status(&db_sidecar_path(&absolute_db, "journal"))?,
        mcp_config: path_status(&mcp_config_path_for_db(&absolute_db))?,
        config_path: resolved_config
            .as_deref()
            .and_then(lossless_native_path_display),
        repo_root,
        root_detection_source,
        root_verified: root_mismatches.is_empty(),
        root_mismatches,
        map_path: lossless_native_path_display(&config.map_path),
        nonsource_files_path: lossless_native_path_display(&config.nonsource_files_path),
        default_format: format!("{format:?}").to_ascii_lowercase(),
        default_search_case_sensitive: false,
        search_source: "sqlite-file-text".to_string(),
        text_index_max_bytes: config.text_index_max_bytes(),
        watcher: watcher_status_report(false),
        index,
        telemetry,
        memory_atlas: crate::memory::MemorySettings::from_state(config.memory_atlas, memory_state),
        database,
        language_registry: language_registry_report(),
        classified_navigation: classified_navigation_capabilities(),
        semantic_relation_contract_digest: semantic_resolution_contract_digest(),
        relation_family_inventory: relation_family_inventory_report(),
        search,
        optional_parser_pack,
    })
}

/// Reject mixed settings projections when publication changed between read snapshots.
fn settings_publication_matches(
    diagnostic: Option<&DatabasePublicationReport>,
    snapshot: Option<&IndexPublication>,
) -> bool {
    match (diagnostic, snapshot) {
        (None, None) => true,
        (Some(diagnostic), Some(snapshot))
            if diagnostic.state == snapshot.state
                && diagnostic.generation == snapshot.generation =>
        {
            match diagnostic.contract_fingerprint_state {
                DatabasePublicationContractState::Missing => {
                    snapshot.contract_fingerprint.is_none()
                }
                DatabasePublicationContractState::Valid => {
                    diagnostic.contract_fingerprint.as_deref()
                        == snapshot.contract_fingerprint.as_deref()
                }
                DatabasePublicationContractState::Invalid => false,
            }
        }
        _ => false,
    }
}

/// Build index statistics for settings diagnostics.
pub(crate) fn settings_index_stats(store: &AtlasStore) -> Result<SettingsIndexStats, CliError> {
    let overview = store.overview()?;
    let health_findings = store.unresolved_health_finding_count_current()?;
    Ok(SettingsIndexStats {
        project_root: store
            .project_root_identity()?
            .and_then(|root| root.display_string().ok()),
        files: overview.files,
        folders: overview.folders,
        missing_purposes: overview.missing_purposes,
        stale_purposes: overview.stale_purposes,
        suggested_purposes: overview.suggested_purposes,
        indexed_text_files: store.file_text_count()?,
        indexed_text_bytes: store.file_text_byte_count()?,
        symbols: store.symbol_count()?,
        relations: store.symbol_relation_count()?,
        token_calls: store.token_overview(None)?.calls,
        health_findings,
    })
}

/// Preview or remove local runtime index/cache files.
pub(crate) fn reset_index_files(
    db: &Path,
    apply: bool,
    dry_run: bool,
    include_mcp_config: bool,
    admission: Option<&crate::project_state::ProjectStateGuard>,
) -> Result<ResetIndexReport, CliError> {
    let db = admitted_database_path(db, admission);
    let targets = reset_index_targets(db, include_mcp_config, admission)?;
    let files = targets
        .iter()
        .map(|path| path_status(path))
        .collect::<Result<Vec<_>, _>>()?;
    let should_apply = apply && !dry_run;
    let mut removed = 0;
    if should_apply {
        for target in &targets {
            verify_reset_admission(db, admission)?;
            if target.is_file() {
                fs::remove_file(target).map_err(|source| CliError::Io {
                    path: target.clone(),
                    source,
                })?;
                removed += 1;
            }
        }
    }
    Ok(ResetIndexReport {
        applied: should_apply,
        dry_run: !should_apply,
        files,
        removed,
    })
}

/// Remove registered reset targets only after staging and lifecycle revalidation.
pub(crate) fn reset_index_files_with_revalidation(
    db: &Path,
    include_mcp_config: bool,
    admission: Option<&crate::project_state::ProjectStateGuard>,
    mut revalidate: impl FnMut() -> Result<(), CliError>,
) -> Result<ResetIndexReport, CliError> {
    // A replaced registration must retain its lifecycle error before even
    // enumerating the newly selected namespace or its recovery files.
    revalidate()?;
    let db = admitted_database_path(db, admission);
    let targets = reset_index_targets(db, include_mcp_config, admission)?;
    let files = targets
        .iter()
        .map(|path| path_status(path))
        .collect::<Result<Vec<_>, _>>()?;
    if !targets.iter().any(|target| target.is_file()) {
        revalidate()?;
        return Ok(ResetIndexReport {
            applied: true,
            dry_run: false,
            files,
            removed: 0,
        });
    }

    let absolute_db = absolute_path(db)?;
    let parent = absolute_db.parent().ok_or_else(|| {
        CliError::InvalidInput("reset database path has no parent directory".to_string())
    })?;
    let recovery = tempfile::Builder::new()
        .prefix("reset-recovery-")
        .tempdir_in(parent)
        .map_err(|source| CliError::Io {
            path: parent.to_path_buf(),
            source,
        })?
        .keep();
    let mut staged = Vec::with_capacity(targets.len());
    for (index, target) in targets.iter().enumerate() {
        if let Err(error) = revalidate().and_then(|()| verify_reset_admission(db, admission)) {
            return Err(recover_staged_reset_files(
                db, admission, &recovery, &staged, error,
            ));
        }
        if !target.is_file() {
            continue;
        }
        let recovery_file = recovery.join(format!("{index:02}.reset"));
        if let Err(source) = move_reset_file_noclobber(target, &recovery_file) {
            let operation = revalidate().err().unwrap_or_else(|| CliError::Io {
                path: target.clone(),
                source,
            });
            return Err(recover_staged_reset_files(
                db, admission, &recovery, &staged, operation,
            ));
        }
        staged.push((target.clone(), recovery_file));
    }

    if let Err(error) = revalidate().and_then(|()| verify_reset_admission(db, admission)) {
        return Err(recover_staged_reset_files(
            db, admission, &recovery, &staged, error,
        ));
    }

    let removed = staged.len();
    for (_, recovery_file) in &staged {
        verify_reset_admission(db, admission).map_err(|error| {
            retained_reset_recovery(&recovery, &error, "owning namespace changed during cleanup")
        })?;
        if let Err(source) = fs::remove_file(recovery_file) {
            return Err(CliError::Io {
                path: recovery,
                source,
            });
        }
    }
    fs::remove_dir(&recovery).map_err(|source| CliError::Io {
        path: recovery,
        source,
    })?;
    Ok(ResetIndexReport {
        applied: true,
        dry_run: false,
        files,
        removed,
    })
}

/// Restore only through the retained reset namespace; otherwise retain its files.
fn recover_staged_reset_files(
    db: &Path,
    admission: Option<&crate::project_state::ProjectStateGuard>,
    recovery: &Path,
    staged: &[(PathBuf, PathBuf)],
    operation: CliError,
) -> CliError {
    if let Err(error) = verify_reset_admission(db, admission) {
        return retained_reset_recovery(recovery, &operation, &error.to_string());
    }
    restore_staged_reset_files(db, admission, recovery, staged, operation)
}

/// Report retained reset artifacts without resolving a changed directory again.
fn retained_reset_recovery(recovery: &Path, operation: &CliError, cause: &str) -> CliError {
    CliError::Io {
        path: recovery.to_path_buf(),
        source: io::Error::other(format!(
            "{operation}; staged reset recovery retained because its owning namespace could not be verified: {cause}; the reported recovery path is its original location and may have moved with that directory"
        )),
    }
}

/// Return the fixed file inventory owned by one index reset.
fn reset_index_targets(
    db: &Path,
    include_mcp_config: bool,
    admission: Option<&crate::project_state::ProjectStateGuard>,
) -> Result<Vec<PathBuf>, CliError> {
    let absolute_db = absolute_path(db)?;
    let mut targets = vec![
        absolute_db.clone(),
        db_sidecar_path(&absolute_db, "wal"),
        db_sidecar_path(&absolute_db, "shm"),
        db_sidecar_path(&absolute_db, "journal"),
    ];
    if let Some(admission) = admission {
        targets.extend(
            admission
                .alternate_reset_paths()
                .map_err(|source| CliError::Io {
                    path: absolute_db.clone(),
                    source,
                })?,
        );
    }
    if include_mcp_config {
        targets.push(mcp_config_path_for_db(&absolute_db));
    }
    targets.sort();
    targets.dedup();
    Ok(targets)
}

/// Recheck only reset's retained namespace before unlinking or staging an entry.
fn verify_reset_admission(
    db: &Path,
    admission: Option<&crate::project_state::ProjectStateGuard>,
) -> Result<(), CliError> {
    if let Some(admission) = admission {
        admission.verify().map_err(|source| CliError::Io {
            path: db.to_path_buf(),
            source,
        })?;
    }
    Ok(())
}

/// Move one existing reset target without overwriting another path.
fn move_reset_file_noclobber(source: &Path, destination: &Path) -> io::Result<()> {
    let temporary = tempfile::TempPath::try_from_path(source)?;
    match temporary.persist_noclobber(destination) {
        Ok(()) => Ok(()),
        Err(mut error) => {
            error.path.disable_cleanup(true);
            Err(error.error)
        }
    }
}

/// Restore staged reset files without overwriting a replacement lifecycle.
fn restore_staged_reset_files(
    db: &Path,
    admission: Option<&crate::project_state::ProjectStateGuard>,
    recovery: &Path,
    staged: &[(PathBuf, PathBuf)],
    operation: CliError,
) -> CliError {
    for (target, recovery_file) in staged.iter().rev() {
        if let Err(error) = verify_reset_admission(db, admission) {
            return retained_reset_recovery(recovery, &operation, &error.to_string());
        }
        if let Err(source) = move_reset_file_noclobber(recovery_file, target) {
            let kind = source.kind();
            return CliError::Io {
                path: recovery.to_path_buf(),
                source: io::Error::new(
                    kind,
                    format!("{operation}; reset recovery restore failed: {source}"),
                ),
            };
        }
    }
    // Preserve the owning failure; only an empty recovery directory can remain here.
    drop(fs::remove_dir(recovery));
    operation
}

/// Resolve the config path that should travel with generated MCP configs.
pub(crate) fn resolved_mcp_config_path(
    db: &Path,
    config: Option<&Path>,
) -> Result<Option<PathBuf>, CliError> {
    let admission = preflight_database_discovery(db, config, true)?;
    let db = admitted_database_path(db, admission.as_ref());
    if let Some(path) = config {
        // Preserve predecessor-authority refusal before configuration discovery.
        legacy_project_root_candidate(db, admission.as_ref())?;
        return Ok(Some(absolute_path(path)?));
    }
    let mut candidate_roots = Vec::new();
    if db.exists()
        && let Some(project_root) = read_project_root_identity_read_only(db)?
    {
        candidate_roots.push(project_root.into_path());
    } else if let Some(project_root) = legacy_project_root_candidate(db, admission.as_ref())? {
        candidate_roots.push(project_root);
    }
    let absolute_db = absolute_path(db)?;
    if let Some(project_root) = project_root_from_db_path(&absolute_db) {
        candidate_roots.push(project_root);
    }
    for root in candidate_roots {
        for candidate in config_candidates_for_root(&root) {
            if candidate.exists() {
                return Ok(Some(absolute_path(&candidate)?));
            }
        }
    }
    Ok(None)
}

/// Return supported config paths for one project root.
fn config_candidates_for_root(root: &Path) -> [PathBuf; 2] {
    [
        root.join(".projectatlas").join("config.toml"),
        root.join("projectatlas.toml"),
    ]
}

/// Return an absolute path without requiring the target to exist.
pub(crate) fn absolute_path(path: &Path) -> Result<PathBuf, CliError> {
    if path.is_absolute() {
        return Ok(path.to_path_buf());
    }
    let current_dir = std::env::current_dir().map_err(|source| CliError::Io {
        path: PathBuf::from("."),
        source,
    })?;
    Ok(current_dir.join(path))
}

/// Return a diagnostic status for one path.
pub(crate) fn path_status(path: &Path) -> Result<PathStatus, CliError> {
    let absolute = absolute_path(path)?;
    let metadata = fs::metadata(&absolute).ok();
    Ok(PathStatus {
        path: lossless_native_path_display(&absolute),
        exists: metadata.is_some(),
        size_bytes: metadata
            .as_ref()
            .and_then(|metadata| metadata.is_file().then_some(metadata.len())),
    })
}

/// Return the path to a `SQLite` sidecar file.
pub(crate) fn db_sidecar_path(db: &Path, suffix: &str) -> PathBuf {
    let mut sidecar = db.as_os_str().to_os_string();
    sidecar.push(format!("-{suffix}"));
    PathBuf::from(sidecar)
}

/// Return the project-local MCP config path associated with a database path.
pub(crate) fn mcp_config_path_for_db(db: &Path) -> PathBuf {
    db.parent().map_or_else(
        || PathBuf::from("projectatlas.mcp.json"),
        |parent| parent.join("projectatlas.mcp.json"),
    )
}

/// Build a watcher status report from a lightweight runtime probe.
pub(crate) fn watcher_status_report(active: bool) -> WatchStatusReport {
    let notify_available = notify_runtime_available();
    let mode = if notify_available {
        WATCH_MODE_NOTIFY
    } else {
        WATCH_MODE_POLLING
    };
    let recommendation = if notify_available {
        "Run `projectatlas watch --once` for one refresh or `projectatlas watch` for event-backed refresh with portable polling fallback."
    } else {
        "Run `projectatlas watch --once` for one refresh or `projectatlas watch` for portable polling refresh."
    };
    WatchStatusReport {
        available: true,
        active,
        mode: mode.to_string(),
        event_backend_available: notify_available,
        recommendation: recommendation.to_string(),
    }
}

/// Typed SQLite-owned portion of one lint result.
#[derive(Debug, Eq, PartialEq, Serialize)]
pub(crate) struct DatabaseLintReport {
    /// Purpose strictness used to select blocking health categories.
    pub(crate) purpose_level: String,
    /// Blocking findings returned within the bounded page.
    pub(crate) shown: usize,
    /// Total matching health findings before category blocking policy.
    pub(crate) total: usize,
    /// Typed blocking health findings.
    pub(crate) findings: Vec<HealthFinding>,
}

impl DatabaseLintReport {
    /// Render the compatibility text from typed health findings.
    fn render_text(&self) -> Result<String, CliError> {
        if self.findings.is_empty() {
            return Ok(String::new());
        }
        let mut report = format!(
            "ProjectAtlas SQLite index health findings (purpose-level {}, showing {} of {}):\n",
            self.purpose_level, self.shown, self.total
        );
        for finding in &self.findings {
            writeln!(
                &mut report,
                "- [{}] {}: {}",
                finding.category, finding.path, finding.recommendation
            )
            .map_err(|source| CliError::Output(io::Error::other(source.to_string())))?;
        }
        Ok(report)
    }
}

/// Shared typed lint result consumed by CLI and MCP adapters.
#[derive(Debug, Eq, PartialEq, Serialize)]
pub(crate) struct LintReport {
    /// Whether every selected lint check passed.
    pub(crate) ok: bool,
    /// CLI-compatible process exit code.
    pub(crate) exit_code: i32,
    /// Map and filesystem-owned lint facts.
    pub(crate) map: atlas_map::MapLintReport,
    /// SQLite-owned lint facts when an index exists.
    pub(crate) index: Option<DatabaseLintReport>,
    /// Human-readable compatibility rendering of the same facts.
    pub(crate) report: String,
}

/// Build one shared typed lint result for CLI and MCP callers.
pub(crate) fn lint_project(
    config: &atlas_map::AtlasMapConfig,
    db: &Path,
    config_path: Option<&Path>,
    options: atlas_map::LintOptions,
    purpose_level: PurposeLintLevel,
) -> Result<LintReport, CliError> {
    let map = atlas_map::lint_map(config, options)?;
    let index = lint_database_if_present(db, &config.root, config_path, purpose_level)?;
    let exit_code = map.exit_code().max(i32::from(
        index
            .as_ref()
            .is_some_and(|report| !report.findings.is_empty()),
    ));
    let mut report = map.render_text();
    if let Some(index) = &index {
        let index_text = index.render_text()?;
        if !index_text.is_empty() {
            if !report.is_empty() && !report.ends_with('\n') {
                report.push('\n');
            }
            report.push_str(&index_text);
        }
    }
    Ok(LintReport {
        ok: exit_code == 0,
        exit_code,
        map,
        index,
        report,
    })
}

/// Build typed lint facts for an existing `SQLite` index.
pub(crate) fn lint_database_if_present(
    db: &Path,
    root: &Path,
    config_path: Option<&Path>,
    purpose_level: PurposeLintLevel,
) -> Result<Option<DatabaseLintReport>, CliError> {
    match db.try_exists() {
        Ok(false) => return Ok(None),
        Ok(true) => {}
        Err(source) => {
            return Err(CliError::Io {
                path: db.to_path_buf(),
                source,
            });
        }
    }
    let control = standalone_index_work_control();
    let exact = open_exact_saved_source_matches_index_controlled(db, root, config_path, &control)?;
    let store = &exact.store;
    let query = purpose_level.health_query();
    let page = store.unresolved_health_findings_page_current(&query)?;
    let blocking = page
        .findings
        .into_iter()
        .filter(|finding| purpose_level.blocks_category(finding.category.as_str()))
        .collect::<Vec<_>>();
    let report = DatabaseLintReport {
        purpose_level: purpose_level.as_str().to_string(),
        shown: blocking.len(),
        total: page.total,
        findings: blocking,
    };
    store.finish_index_read_snapshot()?;
    Ok(Some(report))
}

/// Purpose curation strictness used by `projectatlas lint`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PurposeLintLevel {
    /// Advisory first-pass curation scope for folders and high-impact files.
    Low,
    /// Also require agent review for all source files.
    Medium,
    /// Require agent review for every indexed file and folder.
    Strict,
}

impl PurposeLintLevel {
    /// Stable CLI/report label.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::Strict => "strict",
        }
    }

    /// Convert lint strictness into the bounded DB health query.
    fn health_query(self) -> HealthQuery {
        let scope = match self {
            Self::Low => HealthScope::purpose_default(),
            Self::Medium => HealthScope::purpose_with_source_files(),
            Self::Strict => HealthScope::purpose_strict(),
        };
        HealthQuery {
            start_index: 0,
            limit: MAX_HEALTH_LIMIT,
            category: None,
            severity: Some(Severity::Warning),
            path_prefix: None,
            summary_only: false,
            scope,
        }
    }

    /// Return whether a category should make lint fail at this strictness.
    fn blocks_category(self, category: &str) -> bool {
        match category {
            CATEGORY_STALE_PURPOSE
            | CATEGORY_DUPLICATE_PURPOSE
            | CATEGORY_REPEATED_TEMPORARY_FOLDER => true,
            CATEGORY_MISSING_PURPOSE
            | CATEGORY_SUGGESTED_PURPOSE_REVIEW
            | CATEGORY_PURPOSE_AGENT_REVIEW_REQUIRED => self != Self::Low,
            _ => false,
        }
    }
}

/// Return whether the platform watcher can be constructed in this process.
pub(crate) fn notify_runtime_available() -> bool {
    let (sender, _receiver) = mpsc::channel();
    RecommendedWatcher::new(
        move |result: notify::Result<Event>| {
            if sender.send(result).is_err() {
                // Receiver shutdown only means this status probe is done.
            }
        },
        Config::default(),
    )
    .is_ok()
}

/// Options controlling source parsing during symbol graph builds.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SymbolBuildOptions {
    /// Maximum file size parsed for symbols.
    pub(crate) max_bytes: u64,
    /// Optional maximum worker threads for parser work.
    max_workers: Option<usize>,
    /// Optional deadline for starting parser work.
    timeout: Option<Duration>,
    /// Serialized timeout value for reports.
    pub(crate) timeout_seconds: Option<u64>,
}

impl SymbolBuildOptions {
    /// Create symbol build options from CLI/MCP values.
    pub(crate) fn new(
        max_bytes: u64,
        max_workers: Option<usize>,
        timeout_seconds: Option<u64>,
    ) -> Self {
        Self {
            max_bytes: max_bytes.min(MAX_SYMBOL_FILE_BYTES),
            max_workers: max_workers.filter(|workers| *workers > 0),
            timeout: timeout_seconds.map(Duration::from_secs),
            timeout_seconds,
        }
    }

    /// Apply a worker ceiling without weakening a tighter caller limit.
    #[must_use]
    pub(crate) fn with_worker_ceiling(mut self, max_workers: usize) -> Self {
        let ceiling = max_workers.max(1);
        self.max_workers = Some(
            self.max_workers
                .map_or(ceiling, |workers| workers.min(ceiling)),
        );
        self
    }

    /// Return the worker count that will be reported.
    pub(crate) fn reported_workers(self) -> usize {
        self.effective_workers()
    }

    /// Derive the worker count from caller policy, host availability, and the safety ceiling.
    fn effective_workers(self) -> usize {
        let available = thread::available_parallelism().map_or(1, usize::from);
        self.max_workers
            .unwrap_or(available)
            .min(available)
            .min(INDEX_WORKER_SAFE_CEILING)
    }

    /// Return whether the parser build deadline has elapsed.
    pub(crate) fn is_timed_out(self, started_at: Instant) -> bool {
        self.timeout
            .is_some_and(|timeout| started_at.elapsed() >= timeout)
    }
}

/// Bound a worker pool by its work cardinality and runtime ceiling.
fn worker_count_for_work(work_items: usize, max_workers: usize) -> usize {
    work_items.min(max_workers.clamp(1, INDEX_WORKER_SAFE_CEILING))
}

/// Aggregate rows and retained string bytes admitted by one symbol publication.
#[derive(Clone, Copy, Debug)]
struct SymbolPublicationLimits {
    /// Maximum symbol rows persisted by the operation.
    symbol_rows: u64,
    /// Maximum relation rows persisted by the operation.
    relation_rows: u64,
    /// Maximum retained parser-output string bytes persisted by the operation.
    output_bytes: u64,
}

impl SymbolPublicationLimits {
    /// Durable process-safe limits used by CLI and MCP indexing operations.
    const STANDARD: Self = Self {
        symbol_rows: 2_000_000,
        relation_rows: 8_000_000,
        output_bytes: MAX_PUBLICATION_STAGING_BYTES,
    };
}

/// Start unknown work at the ceiling while preserving explicit caller limits.
pub(crate) fn index_work_control(options: &SymbolBuildOptions) -> IndexWorkControl {
    IndexWorkControl::new(IndexCancellation::new(), options.timeout)
        .with_timeout_ceiling(MAX_INDEX_WORK_TIMEOUT)
        .with_worker_ceiling(options.effective_workers())
}

/// Check a refresh no-op against its actual discovery work and the original operation clock.
pub(crate) fn check_unchanged_index_budget(
    options: &SymbolBuildOptions,
    control: &IndexWorkControl,
    entries: u64,
    bytes: u64,
) -> Result<(), CliError> {
    index_budget::unchanged_control(options, control, entries, bytes)
        .check(IndexWorkStage::Publication)?;
    Ok(())
}

/// Create a bounded work boundary for runtime paths without symbol options.
pub(crate) fn standalone_index_work_control() -> IndexWorkControl {
    IndexWorkControl::new(IndexCancellation::new(), Some(MAX_INDEX_WORK_TIMEOUT))
}

/// Apply the runtime's safe whole-operation deadline without weakening caller bounds.
fn bounded_index_work_control(control: &IndexWorkControl) -> IndexWorkControl {
    control.with_timeout_ceiling(MAX_INDEX_WORK_TIMEOUT)
}

/// Source file queued for symbol parsing.
#[derive(Clone, Debug)]
pub(crate) struct SymbolParseJob {
    /// Repository-relative file path.
    pub(crate) path: String,
    /// Native absolute file path.
    native_path: PathBuf,
    /// Content hash captured by the staged filesystem scan.
    expected_content_hash: String,
    /// Detected language name.
    language: Option<String>,
    /// Existing node summary fallback.
    fallback_summary: Option<String>,
    /// Whether a generated purpose suggestion should be written or refreshed.
    purpose_needs_suggestion: bool,
}

/// Successful parser output waiting for sequential DB persistence.
#[derive(Debug)]
pub(crate) struct SymbolParseSuccess {
    /// Repository-relative file path.
    pub(crate) path: String,
    /// Extracted symbol graph.
    graph: SymbolGraph,
    /// Bounded Markdown headings and explicit document candidates from the same parse.
    markdown_facts: Option<Box<MarkdownFacts>>,
    /// Source-owned lexical/import occurrences from the same captured parse.
    source_semantics: Option<Box<SourceSemanticFacts>>,
    /// File-level parser kept independent from fact-level parser provenance.
    source_parser: ParserKind,
    /// Observed one-line source summary.
    summary: String,
    /// Whether the existing parser worker derived the summary through the structural adapter.
    summary_is_structural: bool,
    /// Optional generated purpose suggestion.
    purpose_suggestion: Option<String>,
}

/// Outcome from one parser worker.
#[derive(Debug)]
pub(crate) enum SymbolParseOutcome {
    /// Source parsed successfully.
    Parsed(SymbolParseSuccess),
    /// File was skipped because it was not UTF-8 source text.
    BinaryOrNonUtf8 {
        /// Repository-relative file path.
        path: String,
    },
    /// A supported document failed its typed extraction boundary.
    Document(Box<crate::document_failure::DocumentFailure>),
    /// Source bytes changed after the staged filesystem scan.
    SourceChanged {
        /// Repository-relative file path.
        path: String,
    },
    /// Source read failed.
    Io {
        /// Native path that failed to read.
        path: PathBuf,
        /// Source IO error.
        source: io::Error,
    },
    /// Cooperative parsing work was canceled or reached its deadline.
    IndexWork(IndexWorkFailure),
}

/// Failure from one cancellation-aware bounded source read.
#[derive(Debug)]
enum SourceReadFailure {
    /// The source file could not be opened or read.
    Io(io::Error),
    /// The shared indexing operation was canceled or reached its deadline.
    IndexWork(IndexWorkFailure),
    /// The source grew beyond the caller's admitted byte count.
    LimitExceeded {
        /// First observed byte count beyond the limit.
        observed: u64,
    },
}

/// Read at most one admitted source-byte budget while checking cooperative stop state.
fn read_source_bytes_controlled(
    path: &Path,
    max_bytes: u64,
    stage: IndexWorkStage,
    control: &IndexWorkControl,
) -> Result<Vec<u8>, SourceReadFailure> {
    control.check(stage).map_err(SourceReadFailure::IndexWork)?;
    let mut file = fs::File::open(path).map_err(SourceReadFailure::Io)?;
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; CONTROLLED_SOURCE_READ_BUFFER_BYTES];
    loop {
        control.check(stage).map_err(SourceReadFailure::IndexWork)?;
        let count = file.read(&mut buffer).map_err(SourceReadFailure::Io)?;
        if count == 0 {
            break;
        }
        let observed = u64::try_from(bytes.len())
            .unwrap_or(u64::MAX)
            .saturating_add(count as u64);
        if observed > max_bytes {
            return Err(SourceReadFailure::LimitExceeded { observed });
        }
        bytes.extend_from_slice(&buffer[..count]);
    }
    control.check(stage).map_err(SourceReadFailure::IndexWork)?;
    Ok(bytes)
}

/// Build selected symbol graphs under explicit aggregate publication limits.
#[cfg(test)]
fn build_symbols_for_paths_with_limits(
    store: &mut AtlasStore,
    root: &Path,
    options: &SymbolBuildOptions,
    previous_hashes: Option<&HashMap<String, String>>,
    target_paths: Option<&HashSet<String>>,
    control: &IndexWorkControl,
    limits: SymbolPublicationLimits,
) -> Result<SymbolBuildReport, CliError> {
    let nodes = if let Some(paths) = target_paths {
        let mut sorted_paths = paths.iter().cloned().collect::<Vec<_>>();
        sorted_paths.sort();
        store
            .load_nodes_by_paths(&sorted_paths)?
            .into_iter()
            .map(|indexed| indexed.node)
            .collect::<Vec<_>>()
    } else {
        store
            .load_nodes()?
            .into_iter()
            .map(|indexed| indexed.node)
            .collect::<Vec<_>>()
    };
    #[cfg(feature = "optional-parser-supervisor")]
    let optional_parser_selection =
        OptionalParserPackLifecycle::new(root, None)?.derive_project_selection()?;
    let staged = stage_symbols_for_nodes_with_limits(
        store,
        root,
        #[cfg(feature = "optional-parser-supervisor")]
        &optional_parser_selection,
        &nodes,
        options,
        previous_hashes,
        target_paths,
        &[],
        &HashSet::new(),
        control,
        limits,
    )?;
    let mut staged = staged;
    apply_symbol_build_stage(store, &mut staged, control)?;
    Ok(staged.report)
}

/// Keep document admission at its parser-owned ceiling and ordinary source at caller policy.
fn source_input_byte_limit(
    path: &str,
    language: Option<&str>,
    observed: Option<u64>,
    source_limit: u64,
    stage: IndexWorkStage,
) -> Result<u64, Box<crate::document_failure::DocumentFailure>> {
    if document_format_for_path(path, language).is_none() {
        return Ok(source_limit);
    }
    let maximum = MAX_DOCUMENT_COMPRESSED_BYTES as u64;
    if let Some(observed) = observed.filter(|observed| *observed > maximum) {
        return Err(Box::new(
            crate::document_failure::DocumentFailure::input_limit(path, stage, observed),
        ));
    }
    Ok(maximum)
}

/// Build selected symbol mutations without acquiring the `SQLite` writer.
#[allow(clippy::too_many_arguments)]
fn stage_symbols_for_nodes_with_limits(
    store: &AtlasStore,
    root: &Path,
    #[cfg(feature = "optional-parser-supervisor")]
    optional_parser_selection: &OptionalParserPackProjectSelection,
    nodes: &[Node],
    options: &SymbolBuildOptions,
    previous_hashes: Option<&HashMap<String, String>>,
    target_paths: Option<&HashSet<String>>,
    staged_text: &[TextIndexRow],
    protected_purpose_paths: &HashSet<String>,
    control: &IndexWorkControl,
    limits: SymbolPublicationLimits,
) -> Result<SymbolBuildStage, CliError> {
    control.check(IndexWorkStage::SymbolParsing)?;
    #[cfg(feature = "optional-parser-supervisor")]
    let admit_optional_languages = optional_parser_selection.selection_key().is_some();
    #[cfg(not(feature = "optional-parser-supervisor"))]
    let admit_optional_languages = false;
    let root = root.canonicalize().map_err(|source| CliError::Io {
        path: root.to_path_buf(),
        source,
    })?;
    let considered_paths = nodes
        .iter()
        .filter(|node| node.kind == NodeKind::File)
        .filter(|node| target_paths.is_none_or(|paths| paths.contains(&node.path)))
        .map(|node| node.path.clone())
        .collect::<Vec<_>>();
    let previously_parsed_paths = store.source_parse_metadata_paths_for_paths(&considered_paths)?;
    let mut candidate_paths = nodes
        .iter()
        .filter(|node| node.kind == NodeKind::File)
        .filter(|node| target_paths.is_none_or(|paths| paths.contains(&node.path)))
        .filter(|node| {
            is_symbol_candidate_for_admission(
                &node.path,
                node.language.as_deref(),
                admit_optional_languages,
            )
        })
        .map(|node| node.path.clone())
        .collect::<Vec<_>>();
    candidate_paths.sort();
    let existing_nodes = store
        .load_nodes_by_paths(&candidate_paths)?
        .into_iter()
        .map(|indexed| (indexed.node.path.clone(), indexed))
        .collect::<HashMap<_, _>>();
    let symbol_counts = store.symbol_counts_for_paths(&candidate_paths)?;
    let mut report = SymbolBuildReport {
        candidates: 0,
        parsed: 0,
        unchanged: 0,
        too_large: 0,
        binary_or_non_utf8: 0,
        timed_out: 0,
        max_workers: options.reported_workers(),
        timeout_seconds: options.timeout_seconds,
        symbols: 0,
        relations: 0,
        summaries: 0,
        purpose_suggestions: 0,
    };
    let mut jobs = Vec::new();
    let mut changes = Vec::new();
    let mut output_bytes = 0_u64;
    for node in nodes
        .iter()
        .filter(|node| node.kind == NodeKind::File)
        .filter(|node| target_paths.is_none_or(|paths| paths.contains(&node.path)))
        .filter(|node| {
            !is_symbol_candidate_for_admission(
                &node.path,
                node.language.as_deref(),
                admit_optional_languages,
            ) && previously_parsed_paths.contains(&node.path)
        })
    {
        output_bytes = checked_symbol_publication_usage(
            output_bytes,
            node.path.len() as u64 + node.language.as_ref().map_or(0, String::len) as u64,
            limits.output_bytes,
            IndexWorkResource::OutputBytes,
        )?;
        changes.push(SymbolProjectionChange::Clear {
            path: node.path.clone(),
            language: node.language.clone(),
        });
    }
    for node in nodes
        .iter()
        .filter(|node| node.kind == NodeKind::File)
        .filter(|node| target_paths.is_none_or(|paths| paths.contains(&node.path)))
        .filter(|node| {
            is_symbol_candidate_for_admission(
                &node.path,
                node.language.as_deref(),
                admit_optional_languages,
            )
        })
    {
        control.check(IndexWorkStage::SymbolParsing)?;
        report.candidates += 1;
        let max_bytes = source_input_byte_limit(
            &node.path,
            node.language.as_deref(),
            node.size_bytes,
            options.max_bytes,
            IndexWorkStage::SymbolParsing,
        )?;
        if node.size_bytes.is_some_and(|size| size > max_bytes) {
            output_bytes = checked_symbol_publication_usage(
                output_bytes,
                node.path.len() as u64 + node.language.as_ref().map_or(0, String::len) as u64,
                limits.output_bytes,
                IndexWorkResource::OutputBytes,
            )?;
            changes.push(SymbolProjectionChange::Clear {
                path: node.path.clone(),
                language: node.language.clone(),
            });
            report.too_large += 1;
            continue;
        }
        let symbol_count = symbol_counts.get(&node.path).copied().unwrap_or_default();
        if node.content_hash.as_ref().is_some_and(|hash| {
            previous_hashes.and_then(|hashes| hashes.get(&node.path)) == Some(hash)
        }) {
            let has_source_index =
                symbol_count > 0 || store.load_source_parse_metadata(&node.path)?.is_some();
            if has_source_index {
                report.unchanged += 1;
                continue;
            }
        }
        let existing = existing_nodes.get(&node.path);
        jobs.push(SymbolParseJob {
            path: node.path.clone(),
            native_path: root.join(repo_path_to_native(&node.path)),
            expected_content_hash: node
                .content_hash
                .clone()
                .ok_or_else(|| source_changed_during_derivation(&root, &node.path))?,
            language: node.language.clone(),
            fallback_summary: existing.and_then(|indexed| indexed.summary.clone()),
            purpose_needs_suggestion: !protected_purpose_paths.contains(&node.path)
                && existing.is_none_or(|indexed| {
                    matches!(
                        indexed.purpose.status,
                        PurposeStatus::Missing | PurposeStatus::Suggested
                    )
                }),
        });
        if jobs.len() > MAX_SYMBOL_PARSE_JOBS {
            return Err(IndexWorkFailure::resource_limit(
                IndexWorkStage::SymbolParsing,
                IndexWorkResource::SymbolJobs,
                MAX_SYMBOL_PARSE_JOBS as u64,
                jobs.len() as u64,
            )
            .into());
        }
    }
    report.max_workers = worker_count_for_work(jobs.len(), report.max_workers);
    if !jobs.is_empty() {
        let verified_text = staged_text
            .iter()
            .filter_map(|row| {
                row.text
                    .as_ref()
                    .map(|text| (row.path.as_str(), (text, row.document.as_deref())))
            })
            .collect::<HashMap<_, _>>();
        let pool = ThreadPoolBuilder::new()
            .num_threads(report.max_workers)
            .build()
            .map_err(|source| {
                CliError::InvalidInput(format!("symbol worker pool failed: {source}"))
            })?;
        #[cfg(feature = "optional-parser-supervisor")]
        let outcomes = optional_parser_runtime::parse_symbol_jobs_controlled(
            &root,
            optional_parser_selection,
            &pool,
            &jobs,
            options,
            control,
            &verified_text,
        )?;
        #[cfg(not(feature = "optional-parser-supervisor"))]
        let outcomes =
            parse_symbol_job_batches_controlled(&pool, &jobs, options, control, &verified_text)?;
        for outcome in outcomes {
            match outcome {
                SymbolParseOutcome::Parsed(parsed) => {
                    let next_symbols = checked_symbol_publication_usage(
                        report.symbols as u64,
                        graph_projection::navigable_symbol_count(&parsed.graph) as u64,
                        limits.symbol_rows,
                        IndexWorkResource::SymbolRows,
                    )?;
                    let next_relations = checked_symbol_publication_usage(
                        report.relations as u64,
                        parsed.graph.relations.len() as u64,
                        limits.relation_rows,
                        IndexWorkResource::RelationRows,
                    )?;
                    let next_output_bytes = checked_symbol_publication_usage(
                        output_bytes,
                        symbol_parse_output_bytes(&parsed),
                        limits.output_bytes,
                        IndexWorkResource::OutputBytes,
                    )?;
                    report.summaries += 1;
                    if parsed.purpose_suggestion.is_some() {
                        report.purpose_suggestions += 1;
                    }
                    report.parsed += 1;
                    report.symbols = next_symbols as usize;
                    report.relations = next_relations as usize;
                    output_bytes = next_output_bytes;
                    changes.push(SymbolProjectionChange::Parsed(parsed));
                }
                SymbolParseOutcome::BinaryOrNonUtf8 { path } => {
                    let language = nodes
                        .iter()
                        .find(|node| node.path == path)
                        .and_then(|node| node.language.clone());
                    output_bytes = checked_symbol_publication_usage(
                        output_bytes,
                        path.len() as u64 + language.as_ref().map_or(0, String::len) as u64,
                        limits.output_bytes,
                        IndexWorkResource::OutputBytes,
                    )?;
                    changes.push(SymbolProjectionChange::Clear { path, language });
                    report.binary_or_non_utf8 += 1;
                }
                SymbolParseOutcome::Document(failure) => {
                    return Err(CliError::Document(failure));
                }
                SymbolParseOutcome::SourceChanged { path } => {
                    return Err(source_changed_during_derivation(&root, &path));
                }
                SymbolParseOutcome::Io { path, source } => {
                    return Err(CliError::Io { path, source });
                }
                SymbolParseOutcome::IndexWork(failure) => return Err(failure.into()),
            }
        }
    }
    control.check(IndexWorkStage::SymbolParsing)?;
    let mut staged = SymbolBuildStage {
        report,
        changes,
        retained_bytes: output_bytes,
        identity_admission: graph_projection::GraphIdentityAdmission::default(),
    };
    staged.identity_admission = graph_projection::admit_symbol_build_stage_with_limit(
        &mut staged,
        control,
        limits.output_bytes.saturating_sub(output_bytes),
    )?;
    staged.retained_bytes = staged
        .retained_bytes
        .saturating_add(staged.identity_admission.retained_bytes());
    Ok(staged)
}

/// Parse all built-in symbol jobs in bounded Rayon batches.
#[cfg(not(feature = "optional-parser-supervisor"))]
fn parse_symbol_job_batches_controlled(
    pool: &rayon::ThreadPool,
    jobs: &[SymbolParseJob],
    options: &SymbolBuildOptions,
    control: &IndexWorkControl,
    verified_text: &HashMap<&str, VerifiedText<'_>>,
) -> Result<Vec<SymbolParseOutcome>, CliError> {
    let mut outcomes = Vec::with_capacity(jobs.len());
    for batch in jobs.chunks(SYMBOL_PARSE_BATCH_SIZE) {
        control.check(IndexWorkStage::SymbolParsing)?;
        outcomes.extend(parse_symbol_jobs_controlled(
            pool,
            batch,
            options,
            control,
            verified_text,
        )?);
    }
    Ok(outcomes)
}

/// Apply prepared symbol mutations inside the parent publication transaction.
fn apply_symbol_build_stage(
    store: &mut AtlasStore,
    staged: &mut SymbolBuildStage,
    control: &IndexWorkControl,
) -> Result<(), CliError> {
    if !staged.identity_admission.source_admitted() {
        staged.identity_admission = graph_projection::admit_symbol_build_stage_with_limit(
            staged,
            control,
            MAX_PUBLICATION_STAGING_BYTES.saturating_sub(staged.retained_bytes),
        )?;
        staged.retained_bytes = staged
            .retained_bytes
            .saturating_add(staged.identity_admission.retained_bytes());
    }
    for change in &staged.changes {
        control.check(IndexWorkStage::Publication)?;
        match change {
            SymbolProjectionChange::Parsed(parsed) => {
                store.set_node_summary(&parsed.path, &parsed.summary)?;
                if let Some(suggestion) = parsed.purpose_suggestion.as_deref() {
                    store.set_suggested_purpose(&parsed.path, suggestion)?;
                }
                let mut metadata = SourceParseMetadata::from_graph(&parsed.graph);
                metadata.parser = parsed.source_parser;
                store.replace_symbol_graph_with_metadata(&parsed.graph, &metadata)?;
            }
            SymbolProjectionChange::Clear { path, language } => {
                clear_skipped_symbol_index(store, path, language.as_deref())?;
            }
        }
    }
    control.check(IndexWorkStage::Publication)?;
    Ok(())
}

/// Parse one bounded symbol batch under the shared work boundary.
#[cfg(not(feature = "optional-parser-supervisor"))]
fn parse_symbol_jobs_controlled(
    pool: &rayon::ThreadPool,
    jobs: &[SymbolParseJob],
    options: &SymbolBuildOptions,
    control: &IndexWorkControl,
    verified_text: &HashMap<&str, VerifiedText<'_>>,
) -> Result<Vec<SymbolParseOutcome>, CliError> {
    control.check(IndexWorkStage::SymbolParsing)?;
    Ok(pool.install(|| {
        jobs.par_iter()
            .map(|job| {
                parse_symbol_job_with_staged_text_controlled(
                    job,
                    options,
                    control,
                    verified_text.get(job.path.as_str()).copied(),
                )
            })
            .collect::<Vec<_>>()
    }))
}

/// Admit one aggregate symbol-publication resource before persistence.
fn checked_symbol_publication_usage(
    current: u64,
    added: u64,
    limit: u64,
    resource: IndexWorkResource,
) -> Result<u64, CliError> {
    let observed = current.saturating_add(added);
    if observed > limit {
        return Err(IndexWorkFailure::resource_limit(
            IndexWorkStage::SymbolParsing,
            resource,
            limit,
            observed,
        )
        .into());
    }
    Ok(observed)
}

/// Count retained string bytes in one parser output without serializing a second copy.
fn symbol_parse_output_bytes(parsed: &SymbolParseSuccess) -> u64 {
    let graph = &parsed.graph;
    let mut bytes = graph.path.len() as u64
        + graph.language.as_ref().map_or(0, String::len) as u64
        + parsed.summary.len() as u64
        + parsed.purpose_suggestion.as_ref().map_or(0, String::len) as u64;
    for symbol in &graph.symbols {
        if graph_projection::is_document_coverage_marker(graph, symbol) {
            continue;
        }
        bytes = bytes.saturating_add(
            symbol.path.len() as u64
                + symbol.language.as_ref().map_or(0, String::len) as u64
                + symbol.name.len() as u64
                + symbol.signature.len() as u64
                + symbol.documentation.as_ref().map_or(0, String::len) as u64
                + symbol.parent.as_ref().map_or(0, String::len) as u64
                + symbol.detail.as_ref().map_or(0, String::len) as u64,
        );
    }
    for relation in &graph.relations {
        bytes = bytes.saturating_add(
            relation.path.len() as u64
                + relation.source_name.len() as u64
                + relation.target_name.len() as u64
                + relation.context.len() as u64,
        );
    }
    if let Some(facts) = &parsed.source_semantics {
        bytes = bytes.saturating_add(facts.retained_bytes());
    }
    if let Some(facts) = &parsed.markdown_facts {
        for heading in &facts.headings {
            bytes = bytes
                .saturating_add(heading.text.len() as u64)
                .saturating_add(heading.slug.len() as u64);
        }
        for candidate in &facts.link_candidates {
            bytes = bytes
                .saturating_add(candidate.selector.len() as u64)
                .saturating_add(candidate.label.as_ref().map_or(0, String::len) as u64)
                .saturating_add(candidate.enclosing_heading.as_ref().map_or(0, String::len) as u64);
        }
    }
    bytes
}

/// Parse one source file into a symbol graph.
#[cfg(test)]
pub(crate) fn parse_symbol_job(
    job: &SymbolParseJob,
    options: &SymbolBuildOptions,
    started_at: Instant,
) -> SymbolParseOutcome {
    let control = options
        .timeout
        .and_then(|timeout| started_at.checked_add(timeout))
        .map_or_else(
            || IndexWorkControl::new(IndexCancellation::new(), None),
            |deadline| IndexWorkControl::with_deadline(IndexCancellation::new(), deadline),
        );
    parse_symbol_job_controlled(job, options, &control)
}

/// Borrow byte-preserving staged UTF-8 input for built-in parsers when admission matches.
fn parse_symbol_job_with_staged_text_controlled(
    job: &SymbolParseJob,
    options: &SymbolBuildOptions,
    control: &IndexWorkControl,
    verified_text: Option<VerifiedText<'_>>,
) -> SymbolParseOutcome {
    if let Err(failure) = control.check(IndexWorkStage::SymbolParsing) {
        return SymbolParseOutcome::IndexWork(failure);
    }
    if let Some((text, document)) = verified_text
        && text.path == job.path
        && text.content_hash.as_deref() == Some(job.expected_content_hash.as_str())
    {
        match (
            document_format_for_path(&job.path, job.language.as_deref()),
            document,
        ) {
            (Some(format), Some(facts)) if format == facts.format => {
                return project_document_job(job, facts);
            }
            (None, None) if text.content.len() as u64 <= options.max_bytes => {
                return parse_admitted_symbol_job(job, &text.content, None, options, control);
            }
            _ => {}
        }
    }
    parse_symbol_job_controlled(job, options, control)
}

/// Parse one source file while observing cancellation before and during parsing.
fn parse_symbol_job_controlled(
    job: &SymbolParseJob,
    options: &SymbolBuildOptions,
    control: &IndexWorkControl,
) -> SymbolParseOutcome {
    if options.is_timed_out(control.started_at()) {
        return SymbolParseOutcome::IndexWork(IndexWorkFailure::DeadlineExceeded {
            stage: IndexWorkStage::SymbolParsing,
        });
    }
    if let Err(failure) = control.check(IndexWorkStage::SymbolParsing) {
        return SymbolParseOutcome::IndexWork(failure);
    }
    let bytes = match admit_symbol_job_bytes(job, options, control) {
        Ok(bytes) => bytes,
        Err(outcome) => return *outcome,
    };
    if document_format_for_path(&job.path, job.language.as_deref()).is_some() {
        return parse_document_symbol_job(job, &bytes, options, control);
    }
    let Ok(content) = String::from_utf8(bytes) else {
        return SymbolParseOutcome::BinaryOrNonUtf8 {
            path: job.path.clone(),
        };
    };
    parse_admitted_symbol_job(job, &content, None, options, control)
}

/// Read, bound, and hash-check one source exactly once for symbol staging.
fn admit_symbol_job_bytes(
    job: &SymbolParseJob,
    options: &SymbolBuildOptions,
    control: &IndexWorkControl,
) -> Result<Vec<u8>, Box<SymbolParseOutcome>> {
    let max_bytes = source_input_byte_limit(
        &job.path,
        job.language.as_deref(),
        None,
        options.max_bytes,
        IndexWorkStage::SymbolParsing,
    )
    .map_err(|failure| Box::new(SymbolParseOutcome::Document(failure)))?;
    let is_document = document_format_for_path(&job.path, job.language.as_deref()).is_some();
    let bytes = match read_source_bytes_controlled(
        &job.native_path,
        max_bytes,
        IndexWorkStage::SymbolParsing,
        control,
    ) {
        Ok(bytes) => bytes,
        Err(SourceReadFailure::Io(source)) => {
            return Err(Box::new(SymbolParseOutcome::Io {
                path: job.native_path.clone(),
                source,
            }));
        }
        Err(SourceReadFailure::IndexWork(failure)) => {
            return Err(Box::new(SymbolParseOutcome::IndexWork(failure)));
        }
        Err(SourceReadFailure::LimitExceeded { observed }) if is_document => {
            return Err(Box::new(SymbolParseOutcome::Document(Box::new(
                crate::document_failure::DocumentFailure::input_limit(
                    &job.path,
                    IndexWorkStage::SymbolParsing,
                    observed,
                ),
            ))));
        }
        Err(SourceReadFailure::LimitExceeded { observed }) => {
            return Err(Box::new(SymbolParseOutcome::IndexWork(
                IndexWorkFailure::resource_limit(
                    IndexWorkStage::SymbolParsing,
                    IndexWorkResource::SourceBytes,
                    max_bytes,
                    observed,
                ),
            )));
        }
    };
    if let Err(failure) = control.check(IndexWorkStage::SymbolParsing) {
        return Err(Box::new(SymbolParseOutcome::IndexWork(failure)));
    }
    if blake3::hash(&bytes).to_hex().as_str() != job.expected_content_hash {
        return Err(Box::new(SymbolParseOutcome::SourceChanged {
            path: job.path.clone(),
        }));
    }
    Ok(bytes)
}

/// Parse one admitted PDF/DOCX byte stream into the existing publication shape.
fn parse_document_symbol_job(
    job: &SymbolParseJob,
    bytes: &[u8],
    _options: &SymbolBuildOptions,
    control: &IndexWorkControl,
) -> SymbolParseOutcome {
    let facts = match extract_document_symbol_facts_controlled(
        bytes,
        &job.path,
        job.language.as_deref(),
        control,
    ) {
        Ok(facts) => facts,
        Err(error) => {
            return SymbolParseOutcome::Document(Box::new(
                crate::document_failure::DocumentFailure::new(
                    &job.path,
                    IndexWorkStage::SymbolParsing,
                    error,
                ),
            ));
        }
    };
    project_document_job(job, &facts)
}

/// Build summary, graph and coverage from a single verified extraction.
fn project_document_job(
    job: &SymbolParseJob,
    facts: &projectatlas_symbols::DocumentFacts,
) -> SymbolParseOutcome {
    let summary = document_summary_from_facts(facts);
    let graph = facts.symbol_graph(&job.path, job.language.as_deref());
    let purpose_suggestion = job
        .purpose_needs_suggestion
        .then(|| suggest_file_purpose(&job.path, &summary));
    SymbolParseOutcome::Parsed(SymbolParseSuccess {
        path: job.path.clone(),
        graph,
        markdown_facts: None,
        source_semantics: None,
        source_parser: ParserKind::Structural,
        summary,
        summary_is_structural: false,
        purpose_suggestion,
    })
}

/// Attach the admitted path to a text extraction failure.
fn document_navigation_error(path: &str, error: DocumentExtractionError) -> CliError {
    CliError::Document(Box::new(crate::document_failure::DocumentFailure::new(
        path,
        IndexWorkStage::TextIndex,
        error,
    )))
}

/// Extract conservative facts from admitted source and retain independent source provenance.
fn parse_admitted_symbol_job(
    job: &SymbolParseJob,
    content: &str,
    source_parser: Option<ParserKind>,
    options: &SymbolBuildOptions,
    control: &IndexWorkControl,
) -> SymbolParseOutcome {
    if options.is_timed_out(control.started_at()) {
        return SymbolParseOutcome::IndexWork(IndexWorkFailure::DeadlineExceeded {
            stage: IndexWorkStage::SymbolParsing,
        });
    }
    let (observed_source_parser, graph, markdown_facts, source_semantics) = if job
        .language
        .as_deref()
        .and_then(language_capability)
        .is_some_and(|capability| capability.symbol_parser == SymbolParserOwner::Markdown)
    {
        let facts = match extract_markdown_facts_controlled(content, control) {
            Ok(facts) => facts,
            Err(failure) => return SymbolParseOutcome::IndexWork(failure),
        };
        let graph = facts.symbol_graph(&job.path, job.language.as_deref());
        (graph.parser, graph, Some(Box::new(facts)), None)
    } else {
        let (parser, graph, semantics) = match extract_symbol_graph_with_semantics_controlled(
            &job.path,
            job.language.as_deref(),
            content,
            control,
        ) {
            Ok(extraction) => extraction.into_parts(),
            Err(failure) => return SymbolParseOutcome::IndexWork(failure),
        };
        (parser, graph, None, Some(Box::new(semantics)))
    };
    let source_parser = source_parser.unwrap_or(observed_source_parser);
    let structural_summary = if let Some(facts) = &markdown_facts {
        markdown_summary_from_facts(
            facts,
            content
                .lines()
                .filter(|line| !line.trim().is_empty())
                .count(),
        )
    } else if graph.symbols.is_empty() {
        structural_summary_for_path(&job.path, job.language.as_deref(), content)
    } else {
        None
    };
    let summary_is_structural = structural_summary.is_some();
    let summary = structural_summary
        .unwrap_or_else(|| summarize_symbol_graph(&graph, job.fallback_summary.as_deref()));
    let purpose_suggestion = job
        .purpose_needs_suggestion
        .then(|| suggest_file_purpose(&job.path, &summary));
    SymbolParseOutcome::Parsed(SymbolParseSuccess {
        path: job.path.clone(),
        graph,
        markdown_facts,
        source_semantics,
        source_parser,
        summary,
        summary_is_structural,
        purpose_suggestion,
    })
}

/// Return an empty symbol build report.
pub(crate) fn empty_symbol_build_report() -> SymbolBuildReport {
    SymbolBuildReport {
        candidates: 0,
        parsed: 0,
        unchanged: 0,
        too_large: 0,
        binary_or_non_utf8: 0,
        timed_out: 0,
        max_workers: 0,
        timeout_seconds: None,
        symbols: 0,
        relations: 0,
        summaries: 0,
        purpose_suggestions: 0,
    }
}

/// Return an empty text-index report for a no-op refresh.
fn empty_text_index_report(options: TextIndexOptions) -> TextIndexReport {
    TextIndexReport {
        candidates: 0,
        indexed: 0,
        binary_or_non_utf8: 0,
        too_large: 0,
        skipped: 0,
        max_bytes: options.max_bytes,
        bytes: 0,
    }
}

/// Create a deterministic one-line content summary from extracted symbols.
pub(crate) fn summarize_symbol_graph(graph: &SymbolGraph, fallback: Option<&str>) -> String {
    if graph.symbols.is_empty() {
        if let Some(fallback) = fallback.filter(|summary| !is_scanner_fallback_summary(summary)) {
            return fallback.to_string();
        }
        let language = observed_language_label(graph.language.as_deref());
        if observed_content_noun(graph.language.as_deref()) == "document" {
            return format!("{language} document with no headings found.");
        }
        return format!("{language} source file with no declarations found.");
    }
    let language = observed_language_label(graph.language.as_deref());
    let primary_names = primary_symbol_names(graph, 4);
    let primary_kinds = primary_symbol_kinds(graph);
    let imports = relation_targets(graph, RelationKind::Imports, 2);
    let dependencies = relation_targets(graph, RelationKind::DependsOn, 3);
    if !dependencies.is_empty() {
        let subject = observed_manifest_subject(&language);
        return format!(
            "{subject} declaring {} and depending on {}.",
            primary_names.join(", "),
            dependencies.join(", ")
        );
    }
    if !imports.is_empty() {
        return format!(
            "{language} source defining {} {} with imports {}.",
            primary_kinds,
            primary_names.join(", "),
            imports.join(", ")
        );
    }
    if observed_content_noun(graph.language.as_deref()) == "document" {
        return format!(
            "{language} document with {} {}.",
            primary_kinds,
            primary_names.join(", ")
        );
    }
    format!(
        "{language} source defining {} {}.",
        primary_kinds,
        primary_names.join(", ")
    )
}

/// Return the truthful noun for registry-classified source versus documentation.
fn observed_content_noun(language: Option<&str>) -> &'static str {
    if content_classification(language, true)
        == projectatlas_core::language::ContentClassification::Documentation
    {
        "document"
    } else {
        "source"
    }
}

/// Return a readable language label for agent-facing content summaries.
fn observed_language_label(language: Option<&str>) -> String {
    match language.unwrap_or("source") {
        "cargo-manifest" => "cargo manifest".to_string(),
        "cargo-lock" => "cargo lock".to_string(),
        "rust-build-script" => "rust build script".to_string(),
        "objective-c" => "Objective-C".to_string(),
        "csharp" => "C#".to_string(),
        "cpp" => "C++".to_string(),
        other => other.replace('-', " "),
    }
}

/// Return the subject phrase for manifest-style content summaries.
fn observed_manifest_subject(language: &str) -> String {
    if language.contains("manifest") {
        language.to_string()
    } else {
        format!("{language} manifest")
    }
}

/// Return a compact phrase describing the most important symbol kinds.
pub(crate) fn primary_symbol_kinds(graph: &SymbolGraph) -> String {
    let mut function_like = 0_usize;
    let mut type_like = 0_usize;
    let mut manifest_like = 0_usize;
    let mut value_like = 0_usize;
    let mut heading_like = 0_usize;
    for symbol in &graph.symbols {
        match symbol.kind {
            SymbolKind::Function | SymbolKind::Method => function_like += 1,
            SymbolKind::Class
            | SymbolKind::Struct
            | SymbolKind::Enum
            | SymbolKind::Trait
            | SymbolKind::Interface
            | SymbolKind::Type => type_like += 1,
            SymbolKind::Package | SymbolKind::Workspace | SymbolKind::Dependency => {
                manifest_like += 1;
            }
            SymbolKind::Value => value_like += 1,
            SymbolKind::Heading => heading_like += 1,
            SymbolKind::Module | SymbolKind::Import | SymbolKind::Unknown => {}
        }
    }
    if manifest_like > 0 && function_like == 0 && type_like == 0 {
        return "manifest entries".to_string();
    }
    if value_like > 0 && function_like == 0 && type_like == 0 {
        return value_only_symbol_kind_label(graph, value_like);
    }
    if heading_like > 0 && function_like == 0 && type_like == 0 {
        return if heading_like == 1 {
            "heading".to_string()
        } else {
            "headings".to_string()
        };
    }
    match (type_like, function_like) {
        (0, 0) => "symbols".to_string(),
        (0, 1) => "function".to_string(),
        (0, _) => "functions".to_string(),
        (1, 0) => "type".to_string(),
        (_, 0) => "types".to_string(),
        (1, 1) => "type and function".to_string(),
        (1, _) => "type and functions".to_string(),
        (_, 1) => "types and function".to_string(),
        (_, _) => "types and functions".to_string(),
    }
}

/// Return the right value-only summary noun for the indexed language.
pub(crate) fn value_only_symbol_kind_label(graph: &SymbolGraph, count: usize) -> String {
    let language = graph.language.as_deref().unwrap_or_default();
    let binding_language = matches!(
        language,
        "javascript" | "typescript" | "tsx" | "vue" | "svelte"
    ) || graph
        .symbols
        .iter()
        .any(|symbol| symbol.detail.as_deref() == Some("fallback-composition-binding"));
    let singular = if binding_language { "binding" } else { "value" };
    let plural = if binding_language {
        "bindings"
    } else {
        "values"
    };
    if count == 1 {
        singular.to_string()
    } else {
        plural.to_string()
    }
}

/// Return stable names for the most important declaration symbols.
pub(crate) fn primary_symbol_names(graph: &SymbolGraph, limit: usize) -> Vec<String> {
    let has_primary_definitions = graph.symbols.iter().any(|symbol| {
        matches!(
            symbol.kind,
            SymbolKind::Function
                | SymbolKind::Method
                | SymbolKind::Class
                | SymbolKind::Struct
                | SymbolKind::Enum
                | SymbolKind::Trait
                | SymbolKind::Interface
                | SymbolKind::Type
        )
    });
    let mut names = graph
        .symbols
        .iter()
        .filter(|symbol| {
            if has_primary_definitions && symbol.kind == SymbolKind::Value {
                return false;
            }
            !matches!(
                symbol.kind,
                SymbolKind::Import
                    | SymbolKind::Dependency
                    | SymbolKind::Module
                    | SymbolKind::Unknown
            )
        })
        .map(|symbol| symbol.name.clone())
        .collect::<Vec<_>>();
    if names.is_empty() {
        names = graph
            .symbols
            .iter()
            .map(|symbol| symbol.name.clone())
            .collect::<Vec<_>>();
    }
    names.sort();
    names.dedup();
    names.truncate(limit);
    if names.is_empty() {
        vec!["indexed symbols".to_string()]
    } else {
        names
    }
}

/// Return relation targets for one relation kind.
pub(crate) fn relation_targets(
    graph: &SymbolGraph,
    kind: RelationKind,
    limit: usize,
) -> Vec<String> {
    let mut targets = graph
        .relations
        .iter()
        .filter(|relation| relation.kind == kind)
        .map(|relation| relation.target_name.clone())
        .collect::<Vec<_>>();
    targets.sort();
    targets.dedup();
    targets.truncate(limit);
    targets
}

/// Create a generated file-purpose suggestion from a path and content summary.
pub(crate) fn suggest_file_purpose(path: &str, summary: &str) -> String {
    let subject = path_context_subject(path);
    if let Some(text) = summary
        .strip_prefix("pdf document text: ")
        .or_else(|| summary.strip_prefix("docx document text: "))
    {
        format!("Document {text}")
    } else if summary.contains("dataset manifest") {
        if let Some(datasets) = summary_between(summary, " including ", " and keys") {
            format!("Define the {subject} dataset manifest for {datasets}.")
        } else {
            format!("Define the {subject} dataset manifest.")
        }
    } else if let Some(workflow) = summary_between(summary, "yaml workflow ", " triggered") {
        format!("Define the {workflow} workflow.")
    } else if summary.contains("manifest") {
        if let Some(package) = summary_between(summary, " manifest for ", " with ") {
            format!("Define the {package} manifest.")
        } else {
            format!("Define the {subject} manifest.")
        }
    } else if let Some(title) = summary_between(summary, "document titled ", " with ") {
        format!("Document {title}.")
    } else if summary.contains("stylesheet") {
        format!("Style the {subject} stylesheet.")
    } else if summary.contains("config") {
        format!("Configure the {subject}.")
    } else if is_gradle_build_script(path) {
        if let Some(declarations) = summary_primary_declarations(summary) {
            format!("Define Gradle build tasks around {declarations}.")
        } else {
            "Configure the Gradle build.".to_string()
        }
    } else if let Some(declarations) = summary_primary_declarations(summary) {
        format!("Implement the {subject} source around {declarations}.")
    } else if summary.contains("source") {
        format!("Implement the {subject} source.")
    } else {
        format!("Implement the {subject}.")
    }
}

/// Return whether a path is a Gradle build script rather than ordinary Kotlin/Groovy source.
fn is_gradle_build_script(path: &str) -> bool {
    let normalized = path.replace('\\', "/");
    normalized.ends_with("build.gradle") || normalized.ends_with("build.gradle.kts")
}

/// Return a path-aware subject phrase for a generated purpose suggestion.
fn path_context_subject(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    let mut segments = normalized
        .split('/')
        .filter(|segment| !segment.is_empty() && *segment != ".")
        .collect::<Vec<_>>();
    let Some(file_name) = segments.pop() else {
        return "path".to_string();
    };
    let stem = file_name
        .rsplit_once('.')
        .map_or(file_name, |(stem, _)| stem);
    let stem_words = path_segment_words(stem);
    let parent_words = segments
        .iter()
        .rev()
        .find(|segment| !is_generic_context_segment(segment))
        .map(|segment| path_segment_words(segment));
    match parent_words {
        Some(parent) if !parent.is_empty() && parent != stem_words => {
            format!("{parent} {stem_words}")
        }
        _ => stem_words,
    }
}

/// Convert one path segment into readable lowercase words.
fn path_segment_words(segment: &str) -> String {
    let mut words = String::new();
    let mut previous_lowercase = false;
    for character in segment.chars() {
        if character == '-' || character == '_' || character == '.' {
            push_word_space(&mut words);
            previous_lowercase = false;
            continue;
        }
        if character.is_uppercase() && previous_lowercase {
            push_word_space(&mut words);
        }
        words.extend(character.to_lowercase());
        previous_lowercase = character.is_lowercase() || character.is_ascii_digit();
    }
    let words = words.trim();
    if words.is_empty() {
        "path".to_string()
    } else {
        words.to_string()
    }
}

/// Append one word separator when the phrase already has content.
fn push_word_space(words: &mut String) {
    if !words.ends_with(' ') && !words.is_empty() {
        words.push(' ');
    }
}

/// Return whether a path segment is too generic to add useful purpose context.
fn is_generic_context_segment(segment: &str) -> bool {
    matches!(
        segment.to_ascii_lowercase().as_str(),
        "src"
            | "source"
            | "sources"
            | "app"
            | "apps"
            | "lib"
            | "libs"
            | "crate"
            | "crates"
            | "package"
            | "packages"
            | "test"
            | "tests"
            | "spec"
            | "specs"
            | "fixture"
            | "fixtures"
            | "example"
            | "examples"
            | "script"
            | "scripts"
    )
}

/// Extract primary declaration names from a deterministic content summary.
fn summary_primary_declarations(summary: &str) -> Option<String> {
    let after_marker = summary
        .split_once(" source defining ")
        .map(|(_, value)| value)
        .or_else(|| summary.split_once(" declaring ").map(|(_, value)| value))?;
    let declaration_clause = trim_summary_clause(after_marker);
    let names = strip_declaration_kind_prefix(declaration_clause)
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .take(3)
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();
    if names.is_empty() {
        None
    } else {
        Some(join_human_names(&names))
    }
}

/// Trim trailing summary details from a declaration clause.
fn trim_summary_clause(value: &str) -> &str {
    value
        .split(" with imports ")
        .next()
        .unwrap_or(value)
        .split(" and depending on ")
        .next()
        .unwrap_or(value)
        .trim_end_matches('.')
        .trim()
}

/// Remove the deterministic symbol-kind phrase before the primary names.
fn strip_declaration_kind_prefix(value: &str) -> &str {
    const PREFIXES: &[&str] = &[
        "types and functions ",
        "type and functions ",
        "types and function ",
        "type and function ",
        "manifest entries ",
        "functions ",
        "function ",
        "types ",
        "type ",
        "bindings ",
        "binding ",
        "values ",
        "value ",
        "symbols ",
    ];
    PREFIXES
        .iter()
        .find_map(|prefix| value.strip_prefix(prefix))
        .unwrap_or(value)
}

/// Join declaration names as a compact human phrase.
fn join_human_names(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first, second] => format!("{first} and {second}"),
        [first, second, third, ..] => format!("{first}, {second}, and {third}"),
    }
}

/// Return a non-empty substring between two markers.
fn summary_between<'a>(summary: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let after_start = summary.split_once(start)?.1;
    let value = after_start.split_once(end)?.0.trim();
    (!value.is_empty()).then_some(value)
}

/// Return whether a language should be parsed for symbols.
pub(crate) fn is_symbol_candidate(path: &str, language: Option<&str>) -> bool {
    let Some(language) = language else {
        let embedded_host = normalized_language_extension(Path::new(path))
            .and_then(|extension| detect_language_for_path(path, Some(&extension)))
            .and_then(|language| language_capability(&language))
            .is_some_and(|capability| capability.embedded_language.is_some());
        return embedded_host
            || path.ends_with("Cargo.toml")
            || path.ends_with("Cargo.lock")
            || Path::new(path)
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| {
                    ["ps1", "psm1", "psd1"]
                        .iter()
                        .any(|expected| extension.eq_ignore_ascii_case(expected))
                });
    };
    language_capability(language).is_none_or(|capability| {
        capability.symbol_parser != SymbolParserOwner::Unavailable
            || capability.embedded_language.is_some()
    })
}

/// Apply the project-selected optional-language boundary to symbol work admission.
fn is_symbol_candidate_for_admission(
    path: &str,
    language: Option<&str>,
    admit_optional_languages: bool,
) -> bool {
    if !admit_optional_languages
        && language
            .and_then(language_capability)
            .is_some_and(|capability| capability.optional_pack.is_some())
    {
        return false;
    }
    is_symbol_candidate(path, language)
}

/// Clear stale symbol output while preserving structural summaries when present.
fn clear_skipped_symbol_index(
    store: &AtlasStore,
    path: &str,
    language: Option<&str>,
) -> Result<(), CliError> {
    if is_structural_summary_candidate(path, language) {
        store.clear_symbol_graph_for_path(path)?;
    } else {
        store.clear_source_index_for_path(path)?;
    }
    Ok(())
}

/// Normalize and validate a user-supplied path as a repository-relative file key.
pub(crate) fn validated_file_key(file: &Path) -> Result<String, CliError> {
    validated_repo_file_key(file).map_err(|source| CliError::InvalidInput(source.to_string()))
}

/// Normalize a folder filter into the repository path convention.
pub(crate) fn normalized_folder_filter(folder: &str) -> Result<String, CliError> {
    let trimmed = folder.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() || trimmed == "." {
        return Ok(".".to_string());
    }
    validated_file_key(Path::new(trimmed)).map_err(|_error| {
        CliError::InvalidInput(format!(
            "folder filter {folder:?} must be a project-relative path"
        ))
    })
}

/// Validate that a path belongs to the indexed project file set.
pub(crate) fn validated_indexed_file_key(
    store: &AtlasStore,
    file: &Path,
) -> Result<String, CliError> {
    let file_key = validated_file_key(file)?;
    let indexed = store
        .load_node_by_path(&file_key)?
        .ok_or_else(|| CliError::InvalidInput(format!("file {file_key:?} is not indexed")))?;
    if indexed.node.kind != NodeKind::File {
        return Err(CliError::InvalidInput(format!(
            "path {file_key:?} is not an indexed file"
        )));
    }
    Ok(file_key)
}

/// Load the project root recorded by the latest scan.
pub(crate) fn indexed_project_root(store: &AtlasStore) -> Result<PathBuf, CliError> {
    store
        .project_root_identity()?
        .map(CanonicalProjectRoot::into_path)
        .ok_or_else(|| {
            CliError::InvalidInput(
                "indexed project root is missing; run projectatlas scan <project-root> first"
                    .to_string(),
            )
        })
}

/// Build an absolute native path for a previously validated indexed file key.
pub(crate) fn indexed_native_path(store: &AtlasStore, file_key: &str) -> Result<PathBuf, CliError> {
    Ok(indexed_project_root(store)?.join(repo_path_to_native(file_key)))
}

/// Read content for a previously validated indexed file key.
pub(crate) fn read_indexed_file_content(
    store: &AtlasStore,
    file_key: &str,
) -> Result<String, CliError> {
    let native = indexed_native_path(store, file_key)?;
    let indexed = store.load_node_by_path(file_key)?.ok_or_else(|| {
        CliError::InvalidInput(format!("indexed file {file_key:?} was not found"))
    })?;
    let project_root = lossless_project_root_display(&indexed_project_root(store)?);
    let metadata = match fs::metadata(&native) {
        Ok(metadata) => metadata,
        Err(source) if source.kind() == io::ErrorKind::NotFound => {
            return Err(CliError::RefreshRequired(Box::new(IndexRefreshRequired {
                project_root,
                worktree: None,
                status: IndexReadStatus::RefreshRequired,
                reason: IndexRefreshReason::PathsChanged,
                scope: IndexRefreshScope::Full,
                changed: 1,
                added: 0,
                removed: 1,
                modified: 0,
                sample_paths: vec![file_key.to_string()],
            })));
        }
        Err(source) => {
            return Err(CliError::VerificationIncomplete(Box::new(
                IndexVerificationIncomplete {
                    unavailable_source_root: None,
                    policy_work_limit: None,
                    project_root,
                    worktree: None,
                    status: IndexReadStatus::VerificationIncomplete,
                    reason: IndexVerificationReason::SourceInspectionFailed,
                    scope: IndexRefreshScope::Full,
                    message: format!("failed to read '{}': {source}", native.display()),
                },
            )));
        }
    };
    if indexed
        .node
        .size_bytes
        .is_some_and(|indexed_bytes| indexed_bytes != metadata.len())
    {
        return Err(CliError::RefreshRequired(Box::new(IndexRefreshRequired {
            project_root,
            worktree: None,
            status: IndexReadStatus::RefreshRequired,
            reason: IndexRefreshReason::SourceChanged,
            scope: IndexRefreshScope::Full,
            changed: 1,
            added: 0,
            removed: 0,
            modified: 1,
            sample_paths: vec![file_key.to_string()],
        })));
    }
    if metadata.len() > MAX_INDEXED_NAVIGATION_SOURCE_BYTES {
        return Err(CliError::VerificationIncomplete(Box::new(
            IndexVerificationIncomplete {
                unavailable_source_root: None,
                policy_work_limit: None,
                project_root,
                worktree: None,
                status: IndexReadStatus::VerificationIncomplete,
                reason: IndexVerificationReason::SourceTooLarge,
                scope: IndexRefreshScope::Full,
                message: format!(
                    "indexed file {file_key:?} contains {} bytes; bounded navigation reads admit at most {MAX_INDEXED_NAVIGATION_SOURCE_BYTES} bytes",
                    metadata.len()
                ),
            },
        )));
    }
    let file = fs::File::open(&native).map_err(|source| {
        CliError::VerificationIncomplete(Box::new(IndexVerificationIncomplete {
            unavailable_source_root: None,
            policy_work_limit: None,
            project_root: project_root.clone(),
            worktree: None,
            status: IndexReadStatus::VerificationIncomplete,
            reason: IndexVerificationReason::SourceInspectionFailed,
            scope: IndexRefreshScope::Full,
            message: format!("failed to open '{}': {source}", native.display()),
        }))
    })?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_INDEXED_NAVIGATION_SOURCE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| {
            CliError::VerificationIncomplete(Box::new(IndexVerificationIncomplete {
                unavailable_source_root: None,
                policy_work_limit: None,
                project_root: project_root.clone(),
                worktree: None,
                status: IndexReadStatus::VerificationIncomplete,
                reason: IndexVerificationReason::SourceInspectionFailed,
                scope: IndexRefreshScope::Full,
                message: format!("failed to read '{}': {source}", native.display()),
            }))
        })?;
    if bytes.len() as u64 != metadata.len()
        || bytes.len() as u64 > MAX_INDEXED_NAVIGATION_SOURCE_BYTES
    {
        return Err(CliError::RefreshRequired(Box::new(IndexRefreshRequired {
            project_root,
            worktree: None,
            status: IndexReadStatus::RefreshRequired,
            reason: IndexRefreshReason::SourceChanged,
            scope: IndexRefreshScope::Full,
            changed: 1,
            added: 0,
            removed: 0,
            modified: 1,
            sample_paths: vec![file_key.to_string()],
        })));
    }
    let current_hash = blake3::hash(&bytes).to_hex().to_string();
    if indexed.node.content_hash.as_deref() != Some(current_hash.as_str()) {
        return Err(CliError::RefreshRequired(Box::new(IndexRefreshRequired {
            project_root,
            worktree: None,
            status: IndexReadStatus::RefreshRequired,
            reason: IndexRefreshReason::SourceChanged,
            scope: IndexRefreshScope::Full,
            changed: 1,
            added: 0,
            removed: 0,
            modified: 1,
            sample_paths: vec![file_key.to_string()],
        })));
    }
    if document_format_for_path(file_key, indexed.node.language.as_deref()).is_some() {
        return extract_document_text_controlled(
            &bytes,
            file_key,
            indexed.node.language.as_deref(),
            &standalone_index_work_control(),
        )
        .map(|facts| facts.text)
        .map_err(|error| document_navigation_error(file_key, error));
    }
    String::from_utf8(bytes).map_err(|source| {
        CliError::VerificationIncomplete(Box::new(IndexVerificationIncomplete {
            unavailable_source_root: None,
            policy_work_limit: None,
            project_root,
            worktree: None,
            status: IndexReadStatus::VerificationIncomplete,
            reason: IndexVerificationReason::SourceInspectionFailed,
            scope: IndexRefreshScope::Full,
            message: format!("indexed file {file_key:?} is not valid UTF-8: {source}"),
        }))
    })
}

/// Run the watcher refresh loop.
pub(crate) fn run_watch_loop(
    store: &mut AtlasStore,
    database: &Path,
    plan: &ScanRuntimePlan,
    once: bool,
    poll_seconds: u64,
    max_cycles: usize,
    symbol_options: &SymbolBuildOptions,
) -> Result<WatchReport, CliError> {
    if once {
        return run_single_watch_refresh(store, plan, symbol_options);
    }
    run_watch_with_polling_fallback(
        store,
        plan,
        poll_seconds,
        max_cycles,
        symbol_options,
        |store| {
            run_notify_watch_loop(
                store,
                database,
                plan,
                poll_seconds,
                max_cycles,
                symbol_options,
            )
        },
    )
}

/// Run an event-backed watcher and preserve current changes through polling fallback.
fn run_watch_with_polling_fallback<F>(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    poll_seconds: u64,
    max_cycles: usize,
    symbol_options: &SymbolBuildOptions,
    run_notify: F,
) -> Result<WatchReport, CliError>
where
    F: FnOnce(&mut AtlasStore) -> Result<WatchReport, CliError>,
{
    match run_notify(store) {
        Ok(report) => Ok(report),
        Err(error @ CliError::Watcher(_)) => run_polling_watch_loop(
            store,
            plan,
            poll_seconds,
            max_cycles,
            symbol_options,
            Some(error.to_string()),
        ),
        Err(error) => Err(error),
    }
}

/// Run one deterministic watcher refresh and exit.
pub(crate) fn run_single_watch_refresh(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    symbol_options: &SymbolBuildOptions,
) -> Result<WatchReport, CliError> {
    let control = index_work_control(symbol_options);
    run_single_watch_refresh_controlled(store, plan, symbol_options, &control)
}

/// Run one watcher refresh under one cancellation and publication boundary.
pub(crate) fn run_single_watch_refresh_controlled(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    symbol_options: &SymbolBuildOptions,
    control: &IndexWorkControl,
) -> Result<WatchReport, CliError> {
    let bounded_control = bounded_index_work_control(control);
    let control = &bounded_control;
    control.check(IndexWorkStage::RepositoryTraversal)?;
    let current_plan = plan.reload_controlled(control)?;
    let last_refresh = refresh_index_controlled(store, &current_plan, symbol_options, control)?;
    Ok(WatchReport::from_refresh(last_refresh))
}

/// Run an event-backed watcher loop with `notify`.
pub(crate) fn run_notify_watch_loop(
    store: &mut AtlasStore,
    database: &Path,
    plan: &ScanRuntimePlan,
    poll_seconds: u64,
    max_cycles: usize,
    symbol_options: &SymbolBuildOptions,
) -> Result<WatchReport, CliError> {
    run_notify_watch_loop_with_backend(
        store,
        database,
        plan,
        poll_seconds,
        max_cycles,
        symbol_options,
        |handler| RecommendedWatcher::new(handler, Config::default()),
        &mut |duration| {
            thread::sleep(duration);
            Ok(())
        },
    )
}

/// Callback owned by the selected native watch backend.
type NativeWatchEventHandler = Box<dyn FnMut(notify::Result<Event>) + Send>;

/// A selected pathname can disappear briefly between the two root-replacement renames.
const MAX_WATCH_ROOT_ATTEMPTS: usize = 3;

/// Recognize absence without treating permission, child-path or policy failures as root gaps.
fn fs_error_is_root_unavailable(error: &FsError, root: &Path) -> bool {
    match error {
        FsError::RootNotDirectory(path) => path == root,
        FsError::Io { path, source } | FsError::RepositoryBoundary { path, source } => {
            path == root && root_absence_kind(source.kind())
        }
        _ => false,
    }
}

/// Only these native failures permit bounded selected-root recovery.
fn root_absence_kind(kind: io::ErrorKind) -> bool {
    matches!(kind, io::ErrorKind::NotFound | io::ErrorKind::NotADirectory)
}

/// Preserve the typed cause even when inspection has already adapted its public diagnostic.
fn error_is_root_unavailable(error: &CliError, root: &Path) -> bool {
    match error {
        CliError::Fs(source) => fs_error_is_root_unavailable(source, root),
        CliError::Io { path, source } => path == root && root_absence_kind(source.kind()),
        CliError::VerificationIncomplete(report) => {
            report.unavailable_source_root.as_deref() == Some(root)
        }
        _ => false,
    }
}

/// Retry only a retained selected-root absence within the original continuous-refresh control.
fn reconcile_watch_root_controlled<T>(
    plan: &ScanRuntimePlan,
    control: &IndexWorkControl,
    interval: Duration,
    wait: &mut dyn FnMut(Duration) -> Result<(), CliError>,
    mut reconcile: impl FnMut(bool) -> Result<T, CliError>,
) -> Result<T, CliError> {
    let mut attempt = 0;
    loop {
        control.check(IndexWorkStage::RepositoryTraversal)?;
        let error = match reconcile(attempt != 0) {
            Ok(report) => return Ok(report),
            Err(error) => error,
        };
        let root_unavailable = error_is_root_unavailable(&error, &plan.root)
            || plan
                .config
                .as_ref()
                .is_some_and(|config| error_is_root_unavailable(&error, &config.root));
        attempt += 1;
        if !root_unavailable || attempt == MAX_WATCH_ROOT_ATTEMPTS {
            return Err(error);
        }
        control.check(IndexWorkStage::RepositoryTraversal)?;
        wait(interval)?;
        control.check(IndexWorkStage::RepositoryTraversal)?;
    }
}

/// Own native reconciliation and polling handoff independently of platform I/O.
fn run_notify_watch_loop_with_backend<W: Watcher>(
    store: &mut AtlasStore,
    database: &Path,
    plan: &ScanRuntimePlan,
    poll_seconds: u64,
    max_cycles: usize,
    symbol_options: &SymbolBuildOptions,
    create_watcher: impl FnOnce(NativeWatchEventHandler) -> notify::Result<W>,
    wait: &mut dyn FnMut(Duration) -> Result<(), CliError>,
) -> Result<WatchReport, CliError> {
    let control = index_work_control(symbol_options);
    let debounce = Duration::from_secs(poll_seconds.max(1));
    let (mut current_plan, watch_root, runtime_binding) =
        reconcile_watch_root_controlled(plan, &control, debounce, wait, |_| {
            let current_plan = plan.reload_controlled(&control)?;
            let watch_root = current_plan
                .root
                .canonicalize()
                .map_err(|source| CliError::Io {
                    path: current_plan.root.clone(),
                    source,
                })?;
            let binding = source_observation::SourceBinding::new(
                database,
                &watch_root,
                current_plan.selected_config_path.as_deref(),
            )?;
            Ok((current_plan, watch_root, binding))
        })?;
    let (sender, receiver) = mpsc::sync_channel(WATCH_EVENT_QUEUE_CAPACITY);
    let continuity_lost = Arc::new(AtomicBool::new(false));
    let callback_continuity_lost = Arc::clone(&continuity_lost);
    let policy_selection = policy_watch::PolicyWatchSelection::new(watch_root.clone());
    let callback_selection = policy_selection.clone();
    let runtime_ingress = source_observation::RuntimeEventIngress::new(runtime_binding);
    let callback_runtime = runtime_ingress.clone();
    let mut watcher = create_watcher(Box::new(move |result: notify::Result<Event>| {
        if let Ok(event) = &result
            && !callback_runtime.observe(&callback_selection, event)
        {
            return;
        }
        if result.is_err() {
            callback_selection.require_recursive_rebind();
        }
        match sender.try_send(result) {
            Ok(()) => {}
            Err(TrySendError::Full(_result)) => {
                callback_continuity_lost.store(true, Ordering::Release);
            }
            Err(TrySendError::Disconnected(_result)) => {
                // Receiver shutdown means the command is exiting.
            }
        }
    }))
    .map_err(|source| CliError::Watcher(source.to_string()))?;
    reconcile_watch_root_controlled(plan, &control, debounce, wait, |retry| {
        if retry {
            current_plan = plan.reload_controlled(&control)?;
        }
        watcher
            .watch(&watch_root, RecursiveMode::Recursive)
            .map_err(|error| policy_selection.recursive_watch_error(error, "start"))
    })?;
    let mut registered_policy_directories = std::collections::BTreeSet::new();
    let mut cycles = 0;
    let (mut last_refresh, mut policy_inputs) =
        match reconcile_watch_root_controlled(plan, &control, debounce, wait, |root_retry| {
            if root_retry {
                policy_selection.retain_policy_recheck();
                policy_selection.require_recursive_rebind();
                current_plan = plan.reload_controlled(&control)?;
                policy_selection.rebind_recursive_if_required(&mut watcher, &control)?;
            }
            let mut policy_inputs = policy_watch::PolicyWatchInputs::install_selected(
                &watch_root,
                current_plan.selected_config_path.as_deref(),
                &policy_selection,
                &mut watcher,
                &mut registered_policy_directories,
                &control,
            )?;
            let report = policy_selection.reconcile_with_policy_fence(&control, |retry| {
                if retry {
                    current_plan = plan.reload_controlled(&control)?;
                    policy_selection.require_recursive_rebind();
                    policy_selection.rebind_recursive_if_required(&mut watcher, &control)?;
                    policy_inputs = policy_watch::PolicyWatchInputs::install_selected(
                        &watch_root,
                        current_plan.selected_config_path.as_deref(),
                        &policy_selection,
                        &mut watcher,
                        &mut registered_policy_directories,
                        &control,
                    )?;
                }
                refresh_index_controlled(store, &current_plan, symbol_options, &control)
            })?;
            Ok((report, policy_inputs))
        }) {
            Ok(report) => report,
            Err(error @ CliError::Watcher(_)) => {
                drop(watcher);
                return run_polling_watch_loop_with_wait(
                    store,
                    plan,
                    poll_seconds,
                    max_cycles,
                    symbol_options,
                    Some(error.to_string()),
                    &control,
                    wait,
                );
            }
            Err(error) => return Err(error),
        };
    cycles += 1;
    while max_cycles == 0 || cycles < max_cycles {
        runtime_ingress.begin_drain();
        let mut changes = wait_for_index_event_with_continuity(
            &receiver,
            &watch_root,
            debounce,
            &current_plan.scan_options,
            &continuity_lost,
            &policy_inputs,
            &policy_selection,
        )?;
        changes.requires_full_scan |= policy_selection.recursive_rebind_pending();
        if changes.has_changes() {
            let control = index_work_control(symbol_options);
            last_refresh = match reconcile_watch_root_controlled(
                plan,
                &control,
                debounce,
                wait,
                |root_retry| {
                    if root_retry {
                        policy_selection.retain_policy_recheck();
                        policy_selection.require_recursive_rebind();
                        changes.requires_full_scan = true;
                    }
                    current_plan = plan.reload_controlled(&control)?;
                    policy_selection.rebind_recursive_if_required(&mut watcher, &control)?;
                    policy_inputs = policy_watch::PolicyWatchInputs::install_selected(
                        &watch_root,
                        current_plan.selected_config_path.as_deref(),
                        &policy_selection,
                        &mut watcher,
                        &mut registered_policy_directories,
                        &control,
                    )?;
                    policy_selection.reconcile_with_policy_fence(&control, |retry| {
                        if retry {
                            current_plan = plan.reload_controlled(&control)?;
                            policy_selection.require_recursive_rebind();
                            policy_selection
                                .rebind_recursive_if_required(&mut watcher, &control)?;
                            policy_inputs = policy_watch::PolicyWatchInputs::install_selected(
                                &watch_root,
                                current_plan.selected_config_path.as_deref(),
                                &policy_selection,
                                &mut watcher,
                                &mut registered_policy_directories,
                                &control,
                            )?;
                            refresh_index_controlled(store, &current_plan, symbol_options, &control)
                        } else {
                            refresh_index_for_changes_controlled(
                                store,
                                &current_plan,
                                &changes,
                                symbol_options,
                                &control,
                            )
                        }
                    })
                },
            ) {
                Ok(report) => report,
                Err(error @ CliError::Watcher(_)) => {
                    drop(watcher);
                    let mut report = run_polling_watch_loop_with_wait(
                        store,
                        plan,
                        poll_seconds,
                        max_cycles.saturating_sub(cycles),
                        symbol_options,
                        Some(error.to_string()),
                        &control,
                        wait,
                    )?;
                    report.cycles += cycles;
                    return Ok(report);
                }
                Err(error) => return Err(error),
            };
            cycles += 1;
        }
    }
    Ok(WatchReport {
        mode: WATCH_MODE_NOTIFY.to_string(),
        cycles,
        once: false,
        fallback_reason: None,
        text_index: last_refresh.text_index,
        structural_summaries: last_refresh.structural_summaries,
        last_symbols: last_refresh.symbols,
    })
}

/// Wait for one bounded event batch and preserve local queue-overflow uncertainty.
fn wait_for_index_event_with_continuity(
    receiver: &mpsc::Receiver<notify::Result<Event>>,
    root: &Path,
    debounce: Duration,
    scan_options: &ScanOptions,
    continuity_lost: &AtomicBool,
    policy_inputs: &policy_watch::PolicyWatchInputs,
    policy_selection: &policy_watch::PolicyWatchSelection,
) -> Result<WatchChangeSet, CliError> {
    let first = receiver
        .recv()
        .map_err(|source| CliError::Watcher(format!("watch event channel disconnected: {source}")))?
        .map_err(|source| CliError::Watcher(source.to_string()))?;
    let control = standalone_index_work_control();
    let mut policy = None;
    let mut classify = |event: &Event| {
        let classified = (|| {
            if !event_kind_affects_index(event.kind) && !event.need_rescan() {
                return Ok(WatchChangeSet::default());
            }
            if policy.is_none() {
                policy = Some(RootScanPolicy::discover(root, scan_options, &control)?);
            }
            let mut changes = if let Some(policy) = &policy {
                notify_event_changes_with_policy(root, scan_options, event, policy)?
            } else {
                WatchChangeSet::default()
            };
            changes.requires_full_scan |= policy_inputs.affects(event)
                || policy_inputs.ancestor_bindings_changed(event, &control)?;
            Ok::<_, CliError>(changes)
        })();
        match classified {
            Err(error) if error_is_root_unavailable(&error, root) => {
                // Retain uncertainty through the debounce even if a cached-policy
                // or ancestor check, rather than discovery, encounters the gap.
                policy_selection.retain_policy_recheck();
                policy_selection.require_recursive_rebind();
                Ok(WatchChangeSet {
                    requires_full_scan: true,
                    ..WatchChangeSet::default()
                })
            }
            other => other,
        }
    };
    let mut changes = classify(&first)?;
    loop {
        match receiver.recv_timeout(debounce) {
            Ok(result) => {
                let event = result.map_err(|source| CliError::Watcher(source.to_string()))?;
                if !changes.requires_full_scan {
                    // Full reconciliation owns all paths and document outcomes.
                    // Still drain native errors and preserve the original debounce.
                    changes.merge(classify(&event)?);
                }
            }
            Err(RecvTimeoutError::Timeout) => break,
            Err(RecvTimeoutError::Disconnected) => {
                return Err(CliError::Watcher(
                    "watch event channel disconnected".to_string(),
                ));
            }
        }
    }
    if continuity_lost.swap(false, Ordering::AcqRel) {
        changes.requires_full_scan = true;
    }
    if policy_selection.take_policy_recheck() {
        let structural = policy_selection.take_structural_policy_recheck();
        match policy_inputs.policy_state_changed(&control) {
            Ok(changed) if changed || structural => {
                policy_selection.require_recursive_rebind();
                changes.requires_full_scan = true;
            }
            Ok(_) => {}
            Err(error) => {
                policy_selection.retain_policy_recheck();
                if error_is_root_unavailable(&error, root) {
                    policy_selection.require_recursive_rebind();
                    changes.requires_full_scan = true;
                } else {
                    return Err(error);
                }
            }
        }
    }
    Ok(changes)
}

/// Classify one standalone test event under the same batch policy boundary.
#[cfg(test)]
pub(crate) fn notify_event_changes(
    root: &Path,
    scan_options: &ScanOptions,
    event: &Event,
) -> WatchChangeSet {
    let control = standalone_index_work_control();
    RootScanPolicy::discover(root, scan_options, &control)
        .map_err(CliError::from)
        .and_then(|policy| notify_event_changes_with_policy(root, scan_options, event, &policy))
        .unwrap_or_else(|_inspection_failed| WatchChangeSet {
            requires_full_scan: true,
            ..WatchChangeSet::default()
        })
}

/// Classify a whole event using the caller's one policy snapshot for its batch.
fn notify_event_changes_with_policy(
    root: &Path,
    scan_options: &ScanOptions,
    event: &Event,
    policy: &RootScanPolicy,
) -> Result<WatchChangeSet, CliError> {
    if !event_kind_affects_index(event.kind) && !event.need_rescan() {
        return Ok(WatchChangeSet::default());
    }
    let mut changes = WatchChangeSet {
        requires_full_scan: event.need_rescan(),
        paths: HashSet::new(),
        document_paths: HashSet::new(),
    };
    for path in &event.paths {
        let candidate = absolute_watch_path(root, path);
        if safe_watch_relative_path(root, &candidate).is_some() {
            changes.document_paths.insert(candidate.clone());
        }
        if watch_path_requires_full_scan(root, &candidate) {
            changes.requires_full_scan = true;
            changes.paths.insert(candidate);
            continue;
        }
        let Some(index_path) = normalized_watch_index_path(root, path, scan_options, policy)?
        else {
            continue;
        };
        if matches!(
            event.kind,
            EventKind::Modify(notify::event::ModifyKind::Name(_))
        ) || watch_path_requires_full_scan(root, &index_path)
        {
            changes.requires_full_scan = true;
        }
        changes.paths.insert(index_path);
    }
    Ok(changes)
}

/// Return whether a `notify` event kind can change indexed content.
pub(crate) fn event_kind_affects_index(kind: EventKind) -> bool {
    !matches!(kind, EventKind::Access(_))
}

/// Return whether a native event path belongs to indexed repository content.
#[cfg(test)]
pub(crate) fn watch_path_affects_index(
    root: &Path,
    path: &Path,
    scan_options: &ScanOptions,
) -> bool {
    let control = standalone_index_work_control();
    RootScanPolicy::discover(root, scan_options, &control).is_ok_and(|policy| {
        normalized_watch_index_path(root, path, scan_options, &policy)
            .is_ok_and(|path| path.is_some())
    })
}

/// Return one repository-contained native path after watcher normalization and policy checks.
fn normalized_watch_index_path(
    root: &Path,
    path: &Path,
    scan_options: &ScanOptions,
    policy: &RootScanPolicy,
) -> Result<Option<PathBuf>, CliError> {
    let candidate = absolute_watch_path(root, path);
    let Some(relative) = safe_watch_relative_path(root, &candidate) else {
        return Ok(None);
    };
    if relative == "." {
        return Ok(Some(root.to_path_buf()));
    }
    let policy_path = if candidate.strip_prefix(root).is_ok() {
        candidate.clone()
    } else {
        match candidate.try_exists() {
            Ok(true) => candidate.clone(),
            Ok(false) => root.join(repo_path_to_native(&relative)),
            Err(source) => {
                return Err(CliError::Io {
                    path: candidate,
                    source,
                });
            }
        }
    };
    // Unknown selection cannot acknowledge the event or preserve a warm epoch.
    let ignored = policy.excludes_path(&policy_path)?;
    if ignored {
        return Ok(None);
    }
    if relative.split('/').any(|component| component == ".purpose")
        || scan_options.excludes_relative_path(&relative)
    {
        return Ok(None);
    }
    Ok(Some(candidate))
}

/// Return a safe normalized repository path for a watcher event.
fn safe_watch_relative_path(root: &Path, candidate: &Path) -> Option<String> {
    let relative = normalize_repo_path(root, candidate)
        .ok()
        .or_else(|| native_display_relative_path(root, candidate))?;
    valid_watch_relative_path(relative)
}

/// Reconcile equivalent native paths when Windows extended prefixes differ.
fn native_display_relative_path(root: &Path, candidate: &Path) -> Option<String> {
    let root = normalize_native_path_display_str(root.to_str()?);
    let candidate = normalize_native_path_display_str(candidate.to_str()?);
    let root = if root == "/" {
        root.as_str()
    } else {
        root.trim_end_matches('/')
    };
    if candidate == root || cfg!(windows) && candidate.eq_ignore_ascii_case(root) {
        return Some(".".to_string());
    }
    let prefix = if root == "/" {
        "/".to_string()
    } else {
        format!("{root}/")
    };
    if let Some(relative) = candidate.strip_prefix(&prefix) {
        return Some(relative.to_string());
    }
    #[cfg(windows)]
    {
        let prefix_candidate = candidate.get(..prefix.len())?;
        if prefix_candidate.eq_ignore_ascii_case(&prefix) {
            return candidate.get(prefix.len()..).map(ToOwned::to_owned);
        }
    }
    None
}

/// Reject empty, current-directory, and parent traversal path components.
fn valid_watch_relative_path(relative: String) -> Option<String> {
    if relative == "." {
        return Some(relative);
    }
    if relative
        .split('/')
        .any(|component| component.is_empty() || component == "." || component == "..")
    {
        return None;
    }
    Some(relative)
}

/// Return an absolute path for a watcher event path.
pub(crate) fn absolute_watch_path(root: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

/// Return whether a path event requires a full scan for correctness.
pub(crate) fn watch_path_requires_full_scan(root: &Path, path: &Path) -> bool {
    let Some(relative) = safe_watch_relative_path(root, path) else {
        return false;
    };
    if relative == "." {
        return true;
    }
    path.is_dir()
        || matches!(relative.rsplit('/').next(), Some(".gitignore" | ".ignore"))
        || relative == ".git"
        || relative.ends_with("/.git")
        || relative == ".git/info/exclude"
        || relative.ends_with("/.git/info/exclude")
        || matches!(
            relative.rsplit('/').next(),
            Some("tsconfig.json" | "jsconfig.json")
        )
        || index_policy_path(relative.as_str())
}

/// Return whether one repository-relative path owns derived-index policy.
fn index_policy_path(relative: &str) -> bool {
    CORE_INDEX_POLICY_PATHS.contains(&relative)
        || cfg!(feature = "optional-parser-supervisor") && {
            #[cfg(feature = "optional-parser-supervisor")]
            {
                relative == OPTIONAL_PARSER_PACK_SELECTION_POLICY_PATH
            }
            #[cfg(not(feature = "optional-parser-supervisor"))]
            {
                false
            }
        }
}

/// Run the portable polling watcher fallback loop.
pub(crate) fn run_polling_watch_loop(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    poll_seconds: u64,
    max_cycles: usize,
    symbol_options: &SymbolBuildOptions,
    fallback_reason: Option<String>,
) -> Result<WatchReport, CliError> {
    let control = index_work_control(symbol_options);
    run_polling_watch_loop_controlled(
        store,
        plan,
        poll_seconds,
        max_cycles,
        symbol_options,
        fallback_reason,
        &control,
    )
}

/// Preserve active work through the first sample when native observation hands off.
fn run_polling_watch_loop_controlled(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    poll_seconds: u64,
    max_cycles: usize,
    symbol_options: &SymbolBuildOptions,
    fallback_reason: Option<String>,
    control: &IndexWorkControl,
) -> Result<WatchReport, CliError> {
    run_polling_watch_loop_with_wait(
        store,
        plan,
        poll_seconds,
        max_cycles,
        symbol_options,
        fallback_reason,
        control,
        &mut |duration| {
            thread::sleep(duration);
            Ok(())
        },
    )
}

/// Run real polling captures while the caller owns interval waiting.
fn run_polling_watch_loop_with_wait(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    poll_seconds: u64,
    max_cycles: usize,
    symbol_options: &SymbolBuildOptions,
    fallback_reason: Option<String>,
    control: &IndexWorkControl,
    wait: &mut dyn FnMut(Duration) -> Result<(), CliError>,
) -> Result<WatchReport, CliError> {
    control.check(IndexWorkStage::RepositoryTraversal)?;
    let mut cycles = 0;
    let interval = Duration::from_secs(poll_seconds.max(1));
    let mut last_refresh = reconcile_watch_root_controlled(plan, control, interval, wait, |_| {
        let current_plan = plan.reload_controlled(control)?;
        refresh_index_controlled(store, &current_plan, symbol_options, control)
    })?;
    cycles += 1;
    while max_cycles == 0 || cycles < max_cycles {
        wait(interval)?;
        let control = index_work_control(symbol_options);
        last_refresh = reconcile_watch_root_controlled(plan, &control, interval, wait, |_| {
            let current_plan = plan.reload_controlled(&control)?;
            refresh_index_controlled(store, &current_plan, symbol_options, &control)
        })?;
        cycles += 1;
    }
    Ok(WatchReport {
        mode: WATCH_MODE_POLLING.to_string(),
        cycles,
        once: false,
        fallback_reason,
        text_index: last_refresh.text_index,
        structural_summaries: last_refresh.structural_summaries,
        last_symbols: last_refresh.symbols,
    })
}

/// Combined refresh output for watcher and one-shot refresh paths.
pub(crate) struct IndexRefreshReport {
    /// Persisted text search index refresh report.
    pub(crate) text_index: TextIndexReport,
    /// Structural summary refresh report.
    pub(crate) structural_summaries: StructuralSummaryReport,
    /// Deep symbol graph refresh report.
    symbols: SymbolBuildReport,
}

/// Refresh filesystem and symbol state.
#[cfg(test)]
pub(crate) fn refresh_index(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    symbol_options: &SymbolBuildOptions,
) -> Result<IndexRefreshReport, CliError> {
    let control = index_work_control(symbol_options);
    refresh_index_controlled(store, plan, symbol_options, &control)
}

/// Refresh every derived projection under one cancellation boundary.
pub(crate) fn refresh_index_controlled(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    symbol_options: &SymbolBuildOptions,
    control: &IndexWorkControl,
) -> Result<IndexRefreshReport, CliError> {
    let bounded_control = bounded_index_work_control(control);
    let control = &bounded_control;
    let reuse_unchanged_symbols = publication_contract_matches(store, plan)?;
    if reuse_unchanged_symbols {
        let assessment =
            detect_index_freshness_controlled(store, plan, ScanLimits::default(), control)?;
        return refresh_index_from_assessment_controlled(
            store,
            plan,
            symbol_options,
            assessment,
            control,
        );
    }
    refresh_full_index_controlled(
        store,
        plan,
        symbol_options,
        reuse_unchanged_symbols,
        control,
    )
}

/// Consume exact read-side discovery through the existing affected or full refresh owner.
pub(crate) fn refresh_index_from_assessment_controlled(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    symbol_options: &SymbolBuildOptions,
    assessment: IndexFreshnessAssessment,
    control: &IndexWorkControl,
) -> Result<IndexRefreshReport, CliError> {
    verify_captured_source_identity(store, plan, &assessment.source)?;
    if !assessment.source.policies.is_current(&plan.root, control)? {
        let reuse = publication_contract_matches(store, plan)?;
        return refresh_full_index_controlled(store, plan, symbol_options, reuse, control);
    }
    match assessment.delta {
        None => {
            let work_control = index_budget::unchanged_control(
                symbol_options,
                control,
                assessment.work.filesystem_entries,
                assessment.work.filesystem_bytes,
            );
            let control = &work_control;
            control.check(IndexWorkStage::Publication)?;
            graph_projection::cleanup_abandoned_repository_graph_staging(
                store, &plan.root, control,
            )?;
            return Ok(empty_index_refresh_report(plan.text_options));
        }
        Some(delta) if delta.paths_complete && !delta.requires_full_scan => {
            let changes = WatchChangeSet {
                requires_full_scan: false,
                document_paths: delta.paths.clone(),
                paths: delta.paths,
            };
            match attempt_incremental_refresh_controlled(
                store,
                plan,
                &changes,
                symbol_options,
                Some(assessment.source),
                control,
            ) {
                Ok(Some(report)) => return Ok(report),
                Ok(None) => {
                    return refresh_index_controlled(store, plan, symbol_options, control);
                }
                Err(error) if incremental_refresh_needs_full(&error) => {}
                Err(error) => return Err(error),
            }
        }
        Some(_) => {
            return refresh_full_index_from_source_controlled(
                store,
                plan,
                symbol_options,
                true,
                Some(assessment.source),
                control,
            );
        }
    }
    refresh_full_index_controlled(store, plan, symbol_options, true, control)
}

/// Reconcile complete state when policy or an incremental work bound requires it.
fn refresh_full_index_controlled(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    symbol_options: &SymbolBuildOptions,
    reuse_unchanged_symbols: bool,
    control: &IndexWorkControl,
) -> Result<IndexRefreshReport, CliError> {
    refresh_full_index_from_source_controlled(
        store,
        plan,
        symbol_options,
        reuse_unchanged_symbols,
        None,
        control,
    )
}

/// Keep the exact inventory alive only in the full staging owner that consumes it.
fn refresh_full_index_from_source_controlled(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    symbol_options: &SymbolBuildOptions,
    reuse_unchanged_symbols: bool,
    captured: Option<CapturedSourceState>,
    control: &IndexWorkControl,
) -> Result<IndexRefreshReport, CliError> {
    control.check(IndexWorkStage::Publication)?;
    store.probe_index_publication_writer()?;
    let document_projection_changed = captured
        .as_ref()
        .is_some_and(|source| source.document_projection_changed);
    let batch = stage_full_index_publication_from_source(
        store,
        plan,
        symbol_options,
        reuse_unchanged_symbols,
        false,
        captured,
        control,
    )?;
    let publication_control = control.with_timeout_ceiling(batch.automatic_timeout);
    let control = &publication_control;
    revalidate_staged_publication_inputs_controlled(
        plan,
        batch.nodes.expected_nodes(),
        None,
        control,
    )?;
    if !document_projection_changed
        && staged_full_refresh_is_unchanged(store, &batch, &plan.scan_options, control)?
    {
        return Ok(empty_index_refresh_report(plan.text_options));
    }
    let outcome = publish_index_batch(store, batch, &plan.scan_options, control)?;
    Ok(IndexRefreshReport {
        text_index: outcome.text_index,
        structural_summaries: outcome.structural_summaries,
        symbols: outcome.symbols,
    })
}

/// Return whether one fully staged watcher refresh matches complete durable state.
fn staged_full_refresh_is_unchanged(
    store: &AtlasStore,
    batch: &IndexPublicationBatch,
    scan_options: &ScanOptions,
    control: &IndexWorkControl,
) -> Result<bool, CliError> {
    let NodePublicationBatch::Full { nodes: expected } = &batch.nodes else {
        return Ok(false);
    };
    if batch.purpose_import.is_some() {
        return Ok(false);
    }
    let Some(publication) = store.index_publication()? else {
        return Ok(false);
    };
    if publication.state != IndexPublicationState::Complete
        || publication.generation != batch.base_generation
        || publication.contract_fingerprint.as_deref() != Some(batch.contract_fingerprint.as_str())
    {
        return Ok(false);
    }
    let current = store
        .load_nodes()?
        .into_iter()
        .map(|indexed| indexed.node)
        .collect::<Vec<_>>();
    if current.len() != expected.len()
        || !current
            .iter()
            .zip(expected)
            .all(|(current, expected)| current.same_indexed_source(expected))
    {
        return Ok(false);
    }
    drop(current);
    // Equal source nodes do not prove equal document policy. A missing capture,
    // or a prior unchanged capture, cannot authorize a no-op after full staging.
    let (document_projection_changed, _) =
        graph_projection::nonindexed_document_projection_changed(
            store,
            &batch.root,
            expected,
            scan_options,
            control,
        )?;
    // The bounded pages use separate reads; do not accept a mixed-generation view.
    let current_generation = publication_base_generation(store)?;
    if current_generation != batch.base_generation {
        return Err(projectatlas_db::DbError::PublicationBaseGenerationChanged {
            expected: batch.base_generation,
            found: current_generation,
        }
        .into());
    }
    Ok(!document_projection_changed)
}

/// Build the stable report for a verified watcher no-op.
fn empty_index_refresh_report(text_options: TextIndexOptions) -> IndexRefreshReport {
    IndexRefreshReport {
        text_index: empty_text_index_report(text_options),
        structural_summaries: StructuralSummaryReport::default(),
        symbols: empty_symbol_build_report(),
    }
}

/// Refresh a test event batch with the ordinary operation budget.
#[cfg(test)]
pub(crate) fn refresh_index_for_changes(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    changes: &WatchChangeSet,
    symbol_options: &SymbolBuildOptions,
) -> Result<IndexRefreshReport, CliError> {
    let control = index_work_control(symbol_options);
    refresh_index_for_changes_controlled(store, plan, changes, symbol_options, &control)
}

/// Identify explicit-refresh uncertainty that can safely use complete reconciliation.
fn incremental_refresh_needs_full(error: &CliError) -> bool {
    matches!(error,
        CliError::RefreshRequired(report)
            if report.reason == IndexRefreshReason::DependencyClosureLimit
    ) || matches!(
        error,
        CliError::IndexWork(IndexWorkFailure::ResourceLimitExceeded {
            resource: IndexWorkResource::SourceBytes | IndexWorkResource::Entries,
            ..
        })
    )
}

/// Refresh one watcher batch under one cancellation and publication boundary.
pub(crate) fn refresh_index_for_changes_controlled(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    changes: &WatchChangeSet,
    symbol_options: &SymbolBuildOptions,
    control: &IndexWorkControl,
) -> Result<IndexRefreshReport, CliError> {
    match attempt_incremental_refresh_controlled(
        store,
        plan,
        changes,
        symbol_options,
        None,
        control,
    ) {
        Ok(Some(report)) => Ok(report),
        Ok(None) => refresh_index_controlled(store, plan, symbol_options, control),
        Err(error) if incremental_refresh_needs_full(&error) => {
            let reuse = publication_contract_matches(store, plan)?;
            refresh_full_index_controlled(store, plan, symbol_options, reuse, control)
        }
        Err(error) => Err(error),
    }
}

/// Consume optional exact discovery with the existing explicit full-refresh route.
fn refresh_index_for_changes_from_source_controlled(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    changes: &WatchChangeSet,
    symbol_options: &SymbolBuildOptions,
    captured: Option<CapturedSourceState>,
    control: &IndexWorkControl,
) -> Result<IndexRefreshReport, CliError> {
    match attempt_incremental_refresh_controlled(
        store,
        plan,
        changes,
        symbol_options,
        captured,
        control,
    )? {
        Some(report) => Ok(report),
        None => refresh_index_controlled(store, plan, symbol_options, control),
    }
}

/// Attempt incremental publication without performing a full refresh.
///
/// A completed report is `Some`; `None` selects full reconciliation before it runs.
/// Keep that selection distinct from incremental limit failures so full failures
/// are never retried by an outer incremental fallback. The optional report stays
/// inline without adding a heap allocation to every warm refresh.
fn attempt_incremental_refresh_controlled(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    changes: &WatchChangeSet,
    symbol_options: &SymbolBuildOptions,
    captured: Option<CapturedSourceState>,
    control: &IndexWorkControl,
) -> Result<Option<IndexRefreshReport>, CliError> {
    attempt_scoped_incremental_refresh(
        store,
        plan,
        changes,
        symbol_options,
        captured,
        control,
        None,
    )
}

/// Keep costly source staging outside optional control-catalog writer exclusion.
fn attempt_scoped_incremental_refresh(
    store: &mut AtlasStore,
    plan: &ScanRuntimePlan,
    changes: &WatchChangeSet,
    symbol_options: &SymbolBuildOptions,
    captured: Option<CapturedSourceState>,
    control: &IndexWorkControl,
    admission: Option<BoundRepair<'_>>,
) -> Result<Option<IndexRefreshReport>, CliError> {
    let bounded_control = bounded_index_work_control(control);
    let control = &bounded_control;
    control.check(IndexWorkStage::RepositoryTraversal)?;
    if changes.requires_full_scan || !publication_contract_matches(store, plan)? {
        return Ok(None);
    }
    let changed_event_path_count = changes.paths.union(&changes.document_paths).count();
    if changed_event_path_count > MAX_INCREMENTAL_CHANGED_PATHS {
        return Err(IndexWorkFailure::resource_limit(
            IndexWorkStage::RepositoryTraversal,
            IndexWorkResource::Entries,
            MAX_INCREMENTAL_CHANGED_PATHS as u64,
            changed_event_path_count as u64,
        )
        .into());
    }
    let root = &plan.root;
    let base_generation = publication_base_generation(store)?;
    if let Some(source) = &captured {
        verify_captured_source_identity(store, plan, source)?;
        if !source.policies.is_current(root, control)? {
            return Ok(None);
        }
    }
    let mut baseline_nodes = Vec::new();
    if captured.is_none() {
        store.visit_source_nodes_controlled(control, |node| {
            baseline_nodes.push(node);
            Ok(())
        })?;
    }
    let mut nodes = Vec::new();
    let mut absent_paths = Vec::new();
    let mut source_bytes = 0_u64;
    let scan_policy = RootScanPolicy::discover(root, &plan.scan_options, control)
        .map_err(|source| source_inspection_error(root, source))?;
    let mut direct_document_paths = changes
        .paths
        .union(&changes.document_paths)
        .map(|path| normalized_deleted_path(root, path))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .collect::<BTreeSet<_>>();
    for path in sorted_watch_paths(&changes.paths) {
        control.check(IndexWorkStage::RepositoryTraversal)?;
        let node = if let Some(source) = &captured {
            normalized_deleted_path(root, &path)?.and_then(|key| {
                source
                    .nodes
                    .binary_search_by(|node| node.path.cmp(&key))
                    .ok()
                    .map(|index| source.nodes[index].clone())
            })
        } else {
            scan_incremental_path_controlled(
                root,
                &scan_policy,
                &path,
                MAX_INCREMENTAL_SOURCE_BYTES.saturating_sub(source_bytes),
                control,
            )?
        };
        if let Some(node) = node {
            source_bytes = source_bytes
                .checked_add(node.size_bytes.unwrap_or_default())
                .ok_or_else(|| {
                    IndexWorkFailure::resource_limit(
                        IndexWorkStage::SourceMetadata,
                        IndexWorkResource::SourceBytes,
                        MAX_INCREMENTAL_SOURCE_BYTES,
                        u64::MAX,
                    )
                })?;
            if source_bytes > MAX_INCREMENTAL_SOURCE_BYTES {
                return Err(IndexWorkFailure::resource_limit(
                    IndexWorkStage::SourceMetadata,
                    IndexWorkResource::SourceBytes,
                    MAX_INCREMENTAL_SOURCE_BYTES,
                    source_bytes,
                )
                .into());
            }
            nodes.push(node);
        } else if let Some(key) = normalized_deleted_path(root, &path)? {
            absent_paths.push(key);
        }
    }
    absent_paths.sort();
    absent_paths.dedup();
    let sorted_candidate_paths = nodes
        .iter()
        .map(|node| node.path.clone())
        .chain(absent_paths.iter().cloned())
        .chain(direct_document_paths.iter().cloned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let existing_nodes = store
        .load_nodes_by_paths_controlled(&sorted_candidate_paths, Some(control))?
        .into_iter()
        .map(|indexed| (indexed.node.path.clone(), indexed.node))
        .collect::<HashMap<_, _>>();
    if absent_paths.iter().any(|path| {
        existing_nodes
            .get(path)
            .is_some_and(|node| node.kind == NodeKind::Folder)
    }) {
        return Ok(None);
    }
    graph_projection::cleanup_abandoned_repository_graph_staging(store, root, control)?;
    direct_document_paths.extend(
        nodes
            .iter()
            .map(|node| node.path.clone())
            .chain(absent_paths.iter().cloned()),
    );
    nodes.retain(|node| {
        existing_nodes
            .get(&node.path)
            .is_none_or(|indexed| !node.same_indexed_source(indexed))
    });
    absent_paths.retain(|path| existing_nodes.contains_key(path));
    let changed_paths = nodes
        .iter()
        .map(|node| node.path.clone())
        .chain(absent_paths.iter().cloned())
        .collect::<HashSet<_>>();
    direct_document_paths
        .retain(|path| changed_paths.contains(path) || !existing_nodes.contains_key(path));
    let expected_nodes = match captured {
        Some(source) => source.nodes,
        None => expected_nodes_after_incremental(baseline_nodes, &nodes, &absent_paths),
    };
    let automatic_timeout = index_budget::planned_timeout(
        symbol_options,
        &nodes,
        &expected_nodes,
        !absent_paths.is_empty(),
    );
    if nodes.is_empty() && absent_paths.is_empty() && direct_document_paths.is_empty() {
        let work_control = control.with_timeout_ceiling(automatic_timeout);
        revalidate_staged_publication_inputs_controlled(
            plan,
            &expected_nodes,
            None,
            &work_control,
        )?;
        return Ok(Some(empty_index_refresh_report(plan.text_options)));
    }
    // Closure work is unknown until its existing staging owner measures old and new rows.
    // Retain the original bounded control until then; never restart the operation clock.
    control.check(IndexWorkStage::Publication)?;
    store.probe_index_publication_writer()?;
    drop(existing_nodes);
    let previous_hashes = indexed_file_hashes_for_paths(store, &changed_paths)?;
    let mut text_paths = changed_paths.iter().cloned().collect::<Vec<_>>();
    text_paths.sort();
    let mut text =
        stage_text_index_for_changed_paths_controlled(root, &nodes, plan.text_options, control)?;
    let content_classifications = stage_file_content_classifications(&nodes, &text.rows);
    let protected_purpose_paths = protected_purpose_paths(&nodes, None);
    let target_paths = nodes
        .iter()
        .filter(|node| node.kind == NodeKind::File)
        .map(|node| node.path.clone())
        .collect::<HashSet<_>>();
    let contract_fingerprint = plan.publication_contract_fingerprint();
    let retained_before_symbols = staged_publication_identity_bytes(root, &contract_fingerprint)
        .saturating_add(staged_string_bytes(&text_paths))
        .saturating_add(staged_string_bytes(&absent_paths))
        .saturating_add(staged_node_bytes(&expected_nodes))
        .saturating_add(staged_node_bytes(&nodes))
        .saturating_add(staged_text_bytes(&text))
        .saturating_add(staged_file_content_classification_bytes(
            &content_classifications,
        ));
    let symbol_limits = document_symbol_limits(&mut text.rows, retained_before_symbols)?;
    let mut symbols = stage_symbols_for_nodes_with_limits(
        store,
        root,
        #[cfg(feature = "optional-parser-supervisor")]
        &plan.optional_parser_selection,
        &nodes,
        symbol_options,
        Some(&previous_hashes),
        Some(&target_paths),
        &text.rows,
        &protected_purpose_paths,
        control,
        symbol_limits,
    )?;
    release_document_facts(&mut text.rows);
    let graph = graph_projection::stage_incremental_repository_graph_with_limit(
        store,
        root,
        base_generation,
        &expected_nodes,
        &direct_document_paths.into_iter().collect::<Vec<_>>(),
        &scan_policy,
        &symbols,
        control,
        MAX_PUBLICATION_STAGING_BYTES.saturating_sub(retained_before_symbols),
    )?;
    let automatic_timeout = index_budget::staged_timeout(
        symbol_options,
        automatic_timeout,
        symbols.retained_bytes,
        graph.incremental_work_bytes(),
    );
    let work_control = control.with_timeout_ceiling(automatic_timeout);
    let control = &work_control;
    control.check(IndexWorkStage::Publication)?;
    graph.account_source_recovery(&mut symbols.report)?;
    let structural_summaries = stage_structural_summaries_for_nodes_controlled(
        store,
        &nodes,
        &text.rows,
        Some(&symbols),
        &protected_purpose_paths,
        symbol_options.effective_workers(),
        control,
    )?;
    enforce_publication_staging_budget(
        retained_before_symbols
            .saturating_add(symbols.retained_bytes)
            .saturating_add(graph.retained_bytes())
            .saturating_add(structural_summaries.retained_bytes),
    )?;
    let batch = IndexPublicationBatch {
        automatic_timeout,
        base_generation,
        contract_fingerprint,
        root: root.clone(),
        nodes: NodePublicationBatch::Incremental {
            nodes,
            absent_paths,
            expected_nodes,
        },
        purpose_import: None,
        text_paths,
        text,
        content_classifications,
        symbols,
        graph,
        structural_summaries,
    };
    revalidate_staged_publication_inputs_controlled(
        plan,
        batch.nodes.expected_nodes(),
        None,
        control,
    )?;
    let outcome = if let Some(bound) = admission {
        (bound.commit)(Box::new(|| {
            (bound.verify)(store)?;
            publish_index_batch(store, batch, &plan.scan_options, control)
        }))?
    } else {
        publish_index_batch(store, batch, &plan.scan_options, control)?
    };
    Ok(Some(IndexRefreshReport {
        text_index: outcome.text_index,
        structural_summaries: outcome.structural_summaries,
        symbols: outcome.symbols,
    }))
}

/// Fence operation-owned discovery against the current publication and selected plan.
fn verify_captured_source_identity(
    store: &AtlasStore,
    plan: &ScanRuntimePlan,
    source: &CapturedSourceState,
) -> Result<(), CliError> {
    if store.captured_project_binding()?.project_instance_id != source.project_instance_id {
        return Err(CliError::InvalidInput(
            "captured source belongs to a different project database".to_string(),
        ));
    }
    if source.root != plan.root
        || source.contract_fingerprint != plan.publication_contract_fingerprint()
    {
        return Err(CliError::RefreshRequired(Box::new(
            index_policy_refresh_required(&plan.root),
        )));
    }
    let generation = verify_index_publication(store, plan)?;
    if source.generation != generation {
        return Err(projectatlas_db::DbError::PublicationBaseGenerationChanged {
            expected: source.generation,
            found: generation,
        }
        .into());
    }
    Ok(())
}

/// Inspect one affected path when no exact operation-owned discovery is available.
fn scan_incremental_path_controlled(
    root: &Path,
    policy: &RootScanPolicy,
    path: &Path,
    remaining_source_bytes: u64,
    control: &IndexWorkControl,
) -> Result<Option<Node>, CliError> {
    match path.try_exists() {
        Ok(true) => scan_path_with_policy_controlled(
            policy,
            path,
            ScanLimits::new(1, remaining_source_bytes, 1),
            control,
        )
        .map_err(|source| source_inspection_error(root, source)),
        Ok(false) => Ok(None),
        Err(source) => Err(CliError::VerificationIncomplete(Box::new(
            IndexVerificationIncomplete {
                unavailable_source_root: None,
                policy_work_limit: None,
                project_root: lossless_project_root_display(root),
                worktree: None,
                status: IndexReadStatus::VerificationIncomplete,
                reason: IndexVerificationReason::SourceInspectionFailed,
                scope: IndexRefreshScope::Full,
                message: format!("failed to inspect '{}': {source}", path.display()),
            },
        ))),
    }
}

/// Seed built-in purposes for reserved `ProjectAtlas` metadata nodes when needed.
pub(crate) fn seed_builtin_projectatlas_purposes(
    store: &AtlasStore,
    nodes: &[Node],
) -> Result<(), CliError> {
    let indexed_paths = nodes
        .iter()
        .map(|node| node.path.as_str())
        .collect::<HashSet<_>>();
    for (path, purpose) in BUILTIN_PROJECTATLAS_PURPOSES {
        if !indexed_paths.contains(path) {
            continue;
        }
        let Some(indexed) = store.load_node_by_path(path)? else {
            continue;
        };
        if !matches!(
            indexed.purpose.status,
            PurposeStatus::Approved | PurposeStatus::Stale
        ) {
            store.set_purpose(path, purpose, PurposeSource::Imported)?;
        }
    }
    Ok(())
}

/// Refresh structural summaries while observing the operation work boundary.
#[cfg(test)]
pub(crate) fn refresh_structural_summaries_for_nodes(
    store: &mut AtlasStore,
    nodes: &[Node],
    text_rows: &[TextIndexRow],
) -> Result<StructuralSummaryReport, CliError> {
    let control = standalone_index_work_control();
    refresh_structural_summaries_for_nodes_controlled(store, nodes, text_rows, &control)
}

/// Refresh structural summaries while observing the operation work boundary.
#[cfg(test)]
fn refresh_structural_summaries_for_nodes_controlled(
    store: &mut AtlasStore,
    nodes: &[Node],
    text_rows: &[TextIndexRow],
    control: &IndexWorkControl,
) -> Result<StructuralSummaryReport, CliError> {
    let staged = stage_structural_summaries_for_nodes_controlled(
        store,
        nodes,
        text_rows,
        None,
        &HashSet::new(),
        2,
        control,
    )?;
    apply_structural_summary_stage(store, &staged, control)?;
    Ok(staged.report)
}

/// Derive structural summary mutations without acquiring the `SQLite` writer.
fn stage_structural_summaries_for_nodes_controlled(
    store: &AtlasStore,
    nodes: &[Node],
    text_rows: &[TextIndexRow],
    symbols: Option<&SymbolBuildStage>,
    protected_purpose_paths: &HashSet<String>,
    max_workers: usize,
    control: &IndexWorkControl,
) -> Result<StructuralSummaryStage, CliError> {
    control.check(IndexWorkStage::TextIndex)?;
    let candidates = nodes
        .iter()
        .filter(|node| node.kind == NodeKind::File)
        .filter(|node| is_structural_summary_candidate(&node.path, node.language.as_deref()))
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        return Ok(StructuralSummaryStage {
            report: StructuralSummaryReport::default(),
            changes: Vec::new(),
            retained_bytes: 0,
        });
    }
    let paths = candidates
        .iter()
        .map(|node| node.path.clone())
        .collect::<Vec<_>>();
    let indexed_nodes = store
        .load_nodes_by_paths(&paths)?
        .into_iter()
        .map(|indexed| (indexed.node.path.clone(), indexed))
        .collect::<HashMap<_, _>>();
    let symbol_counts = store.symbol_counts_for_paths(&paths)?;
    let text_by_path = text_rows
        .iter()
        .filter_map(|row| row.text.as_ref().map(|text| (text.path.as_str(), text)))
        .collect::<HashMap<_, _>>();
    let reason_by_path = text_rows
        .iter()
        .map(|row| (row.path.as_str(), row.reason))
        .collect::<HashMap<_, _>>();
    let mut staged_symbol_counts = HashMap::new();
    let mut staged_symbol_summaries = HashMap::new();
    let mut staged_structural_summaries = HashMap::new();
    if let Some(symbols) = symbols {
        for change in &symbols.changes {
            match change {
                SymbolProjectionChange::Parsed(parsed) => {
                    staged_symbol_counts.insert(parsed.path.as_str(), parsed.graph.symbols.len());
                    staged_symbol_summaries.insert(parsed.path.as_str(), parsed.summary.as_str());
                    if parsed.summary_is_structural {
                        staged_structural_summaries
                            .insert(parsed.path.as_str(), parsed.purpose_suggestion.is_some());
                    }
                }
                SymbolProjectionChange::Clear { path, .. } => {
                    staged_symbol_counts.insert(path.as_str(), 0);
                }
            }
        }
    }
    let mut report = StructuralSummaryReport {
        candidates: paths.len(),
        ..StructuralSummaryReport::default()
    };
    let worker_count = worker_count_for_work(candidates.len(), max_workers);
    let pool = ThreadPoolBuilder::new()
        .num_threads(worker_count)
        .build()
        .map_err(|source| {
            CliError::InvalidInput(format!("structural summary worker pool failed: {source}"))
        })?;
    let derivations = pool.install(|| {
        candidates
            .par_iter()
            .map(|node| -> Result<StructuralSummaryDerivation, CliError> {
                control.check(IndexWorkStage::TextIndex)?;
                let existing = indexed_nodes.get(&node.path);
                let max_bytes = source_input_byte_limit(
                    &node.path,
                    node.language.as_deref(),
                    node.size_bytes,
                    MAX_SYMBOL_FILE_BYTES,
                    IndexWorkStage::TextIndex,
                )?;
                if reason_by_path.get(node.path.as_str()) == Some(&TextIndexSkipReason::TooLarge)
                    || node
                        .size_bytes
                        .is_some_and(|size_bytes| size_bytes > max_bytes)
                {
                    return Ok(StructuralSummaryDerivation {
                        change: Some(StructuralSummaryChange::Clear {
                            path: node.path.clone(),
                        }),
                        cleared: 1,
                        too_large: 1,
                        retained_bytes: node.path.len() as u64,
                        ..StructuralSummaryDerivation::default()
                    });
                }
                let Some(text) = text_by_path.get(node.path.as_str()) else {
                    return Ok(StructuralSummaryDerivation {
                        change: Some(StructuralSummaryChange::Clear {
                            path: node.path.clone(),
                        }),
                        cleared: 1,
                        binary_or_non_utf8: usize::from(
                            reason_by_path.get(node.path.as_str())
                                == Some(&TextIndexSkipReason::BinaryOrNonUtf8),
                        ),
                        retained_bytes: node.path.len() as u64,
                        ..StructuralSummaryDerivation::default()
                    });
                };
                if let Some(purpose_suggested) = staged_structural_summaries.get(node.path.as_str())
                {
                    return Ok(StructuralSummaryDerivation {
                        summarized: 1,
                        purpose_suggestions: usize::from(*purpose_suggested),
                        ..StructuralSummaryDerivation::default()
                    });
                }
                let symbol_count = staged_symbol_counts
                    .get(node.path.as_str())
                    .copied()
                    .or_else(|| symbol_counts.get(node.path.as_str()).copied())
                    .unwrap_or_default();
                let effective_summary = staged_symbol_summaries
                    .get(node.path.as_str())
                    .copied()
                    .or_else(|| existing.and_then(|indexed| indexed.summary.as_deref()));
                if symbol_count > 0
                    && effective_summary.is_some_and(|summary| {
                        !summary.trim().is_empty() && !is_scanner_fallback_summary(summary)
                    })
                {
                    return Ok(StructuralSummaryDerivation::default());
                }
                let Some(summary) = structural_summary_for_path(
                    &node.path,
                    node.language.as_deref(),
                    &text.content,
                ) else {
                    return Ok(StructuralSummaryDerivation {
                        change: Some(StructuralSummaryChange::Clear {
                            path: node.path.clone(),
                        }),
                        cleared: 1,
                        retained_bytes: node.path.len() as u64,
                        ..StructuralSummaryDerivation::default()
                    });
                };
                let purpose_needs_suggestion = !protected_purpose_paths.contains(&node.path)
                    && existing.is_none_or(|indexed| {
                        matches!(
                            indexed.purpose.status,
                            PurposeStatus::Missing | PurposeStatus::Suggested
                        )
                    });
                let purpose_suggestion =
                    purpose_needs_suggestion.then(|| suggest_file_purpose(&node.path, &summary));
                let purpose_suggestions = usize::from(purpose_suggestion.is_some());
                let retained_bytes = (node.path.len() as u64)
                    .saturating_add(summary.len() as u64)
                    .saturating_add(
                        purpose_suggestion
                            .as_ref()
                            .map_or(0, |suggestion| suggestion.len() as u64),
                    );
                control.check(IndexWorkStage::TextIndex)?;
                Ok(StructuralSummaryDerivation {
                    change: Some(StructuralSummaryChange::Set {
                        path: node.path.clone(),
                        summary,
                        purpose_suggestion,
                    }),
                    summarized: 1,
                    purpose_suggestions,
                    retained_bytes,
                    ..StructuralSummaryDerivation::default()
                })
            })
            .collect::<Result<Vec<_>, CliError>>()
    })?;
    let mut changes = Vec::new();
    let mut retained_bytes = 0_u64;
    for derivation in derivations {
        report.summarized += derivation.summarized;
        report.cleared += derivation.cleared;
        report.too_large += derivation.too_large;
        report.binary_or_non_utf8 += derivation.binary_or_non_utf8;
        report.purpose_suggestions += derivation.purpose_suggestions;
        retained_bytes = retained_bytes.saturating_add(derivation.retained_bytes);
        if let Some(change) = derivation.change {
            changes.push(change);
        }
    }
    Ok(StructuralSummaryStage {
        report,
        changes,
        retained_bytes,
    })
}

/// Apply prepared structural summaries inside the parent publication transaction.
fn apply_structural_summary_stage(
    store: &mut AtlasStore,
    staged: &StructuralSummaryStage,
    control: &IndexWorkControl,
) -> Result<(), CliError> {
    for change in &staged.changes {
        control.check(IndexWorkStage::Publication)?;
        match change {
            StructuralSummaryChange::Set {
                path,
                summary,
                purpose_suggestion,
            } => {
                store.set_node_summary(path, summary)?;
                if let Some(suggestion) = purpose_suggestion.as_deref() {
                    store.set_suggested_purpose(path, suggestion)?;
                }
            }
            StructuralSummaryChange::Clear { path } => store.clear_node_summary(path)?,
        }
    }
    control.check(IndexWorkStage::Publication)?;
    Ok(())
}

/// Refresh the persisted text index for every scanned file node.
#[cfg(test)]
pub(crate) fn refresh_text_index_for_nodes(
    store: &mut AtlasStore,
    root: &Path,
    nodes: &[Node],
    options: TextIndexOptions,
) -> Result<TextIndexReport, CliError> {
    let control = standalone_index_work_control();
    Ok(
        refresh_text_index_for_nodes_with_rows_controlled(store, root, nodes, options, &control)?
            .report,
    )
}

/// Refresh all text rows under one cancellation and staging-byte boundary.
#[cfg(test)]
pub(crate) fn refresh_text_index_for_nodes_with_rows(
    store: &mut AtlasStore,
    root: &Path,
    nodes: &[Node],
    options: TextIndexOptions,
) -> Result<TextIndexRefresh, CliError> {
    let control = standalone_index_work_control();
    refresh_text_index_for_nodes_with_rows_controlled(store, root, nodes, options, &control)
}

/// Refresh all text rows under one cancellation and staging-byte boundary.
#[cfg(test)]
fn refresh_text_index_for_nodes_with_rows_controlled(
    store: &mut AtlasStore,
    root: &Path,
    nodes: &[Node],
    options: TextIndexOptions,
    control: &IndexWorkControl,
) -> Result<TextIndexRefresh, CliError> {
    let file_paths = nodes
        .iter()
        .filter(|node| node.kind == NodeKind::File)
        .map(|node| node.path.clone())
        .collect::<Vec<_>>();
    refresh_text_index_for_changed_paths_with_rows_controlled(
        store,
        root,
        &file_paths,
        nodes,
        options,
        control,
    )
}

/// Refresh selected text rows under one cancellation and staging-byte boundary.
#[cfg(test)]
fn refresh_text_index_for_changed_paths_with_rows_controlled(
    store: &mut AtlasStore,
    root: &Path,
    considered_paths: &[String],
    nodes: &[Node],
    options: TextIndexOptions,
    control: &IndexWorkControl,
) -> Result<TextIndexRefresh, CliError> {
    let staged = stage_text_index_for_changed_paths_controlled(root, nodes, options, control)?;
    apply_text_index_stage(store, considered_paths, &staged, control)?;
    Ok(staged)
}

/// Build selected persisted-text rows without acquiring the `SQLite` writer.
fn stage_text_index_for_changed_paths_controlled(
    root: &Path,
    nodes: &[Node],
    options: TextIndexOptions,
    control: &IndexWorkControl,
) -> Result<TextIndexRefresh, CliError> {
    control.check(IndexWorkStage::TextIndex)?;
    let text_rows = indexed_file_texts_for_nodes_controlled(root, nodes, options, control)?;
    let indexed = text_rows.iter().filter(|row| row.text.is_some()).count();
    let indexed_bytes = text_rows
        .iter()
        .filter_map(|row| row.text.as_ref())
        .map(|text| text.byte_count)
        .fold(0usize, usize::saturating_add);
    let file_candidates = nodes
        .iter()
        .filter(|node| node.kind == NodeKind::File)
        .count();
    let binary_or_non_utf8 = text_rows
        .iter()
        .filter(|row| row.reason == TextIndexSkipReason::BinaryOrNonUtf8)
        .count();
    let too_large = text_rows
        .iter()
        .filter(|row| row.reason == TextIndexSkipReason::TooLarge)
        .count();
    let report = TextIndexReport {
        candidates: file_candidates,
        indexed,
        binary_or_non_utf8,
        too_large,
        skipped: file_candidates.saturating_sub(indexed),
        max_bytes: options.max_bytes,
        bytes: indexed_bytes,
    };
    control.check(IndexWorkStage::TextIndex)?;
    Ok(TextIndexRefresh {
        report,
        rows: text_rows,
    })
}

/// Apply prepared persisted-text rows inside the parent publication transaction.
fn apply_text_index_stage(
    store: &mut AtlasStore,
    considered_paths: &[String],
    staged: &TextIndexRefresh,
    control: &IndexWorkControl,
) -> Result<(), CliError> {
    let text_by_path = staged
        .rows
        .iter()
        .filter_map(|row| row.text.as_ref().map(|text| (text.path.as_str(), text)))
        .collect::<HashMap<_, _>>();
    for paths in considered_paths.chunks(PUBLICATION_TEXT_BATCH_SIZE) {
        control.check(IndexWorkStage::Publication)?;
        store.replace_file_texts_for_paths(
            paths,
            paths
                .iter()
                .filter_map(|path| text_by_path.get(path.as_str()).copied()),
        )?;
    }
    control.check(IndexWorkStage::Publication)?;
    Ok(())
}

/// Build indexed text rows for UTF-8 scanned files with size caps.
#[cfg(test)]
pub(crate) fn indexed_file_texts_for_nodes(
    root: &Path,
    nodes: &[Node],
    options: TextIndexOptions,
) -> Result<Vec<TextIndexRow>, CliError> {
    let control = standalone_index_work_control();
    indexed_file_texts_for_nodes_controlled(root, nodes, options, &control)
}

/// Build bounded UTF-8 text rows while observing cancellation between files.
fn indexed_file_texts_for_nodes_controlled(
    root: &Path,
    nodes: &[Node],
    options: TextIndexOptions,
    control: &IndexWorkControl,
) -> Result<Vec<TextIndexRow>, CliError> {
    indexed_file_texts_for_nodes_with_limit(root, nodes, options, MAX_STAGED_TEXT_BYTES, control)
}

/// Build UTF-8 text rows under an explicit aggregate staging-byte limit.
fn indexed_file_texts_for_nodes_with_limit(
    root: &Path,
    nodes: &[Node],
    options: TextIndexOptions,
    max_staged_bytes: u64,
    control: &IndexWorkControl,
) -> Result<Vec<TextIndexRow>, CliError> {
    let mut rows = Vec::new();
    let mut reuse_left = DOCUMENT_REUSE_BYTES;
    let mut staged_bytes = 0_u64;
    for node in nodes.iter().filter(|node| node.kind == NodeKind::File) {
        control.check(IndexWorkStage::TextIndex)?;
        let max_bytes = source_input_byte_limit(
            &node.path,
            node.language.as_deref(),
            node.size_bytes,
            options.max_bytes,
            IndexWorkStage::TextIndex,
        )?;
        if node
            .size_bytes
            .is_some_and(|size_bytes| size_bytes > max_bytes)
        {
            rows.push(TextIndexRow {
                document: None,
                path: node.path.clone(),
                text: None,
                reason: TextIndexSkipReason::TooLarge,
            });
            continue;
        }
        let remaining_staged_bytes = max_staged_bytes.saturating_sub(staged_bytes);
        let is_document = document_format_for_path(&node.path, node.language.as_deref()).is_some();
        if !is_document
            && node
                .size_bytes
                .is_some_and(|size_bytes| size_bytes > remaining_staged_bytes)
        {
            return Err(IndexWorkFailure::resource_limit(
                IndexWorkStage::TextIndex,
                IndexWorkResource::TextBytes,
                max_staged_bytes,
                staged_bytes.saturating_add(node.size_bytes.unwrap_or_default()),
            )
            .into());
        }
        let native_path = root.join(repo_path_to_native(&node.path));
        let read_limit = if is_document {
            max_bytes
        } else {
            max_bytes.min(remaining_staged_bytes)
        };
        let aggregate_limit_is_narrower = !is_document && remaining_staged_bytes <= max_bytes;
        let bytes = match read_source_bytes_controlled(
            &native_path,
            read_limit,
            IndexWorkStage::TextIndex,
            control,
        ) {
            Ok(bytes) => bytes,
            Err(SourceReadFailure::Io(source)) => {
                return Err(CliError::Io {
                    path: native_path,
                    source,
                });
            }
            Err(SourceReadFailure::IndexWork(failure)) => return Err(failure.into()),
            Err(SourceReadFailure::LimitExceeded { observed }) if aggregate_limit_is_narrower => {
                return Err(IndexWorkFailure::resource_limit(
                    IndexWorkStage::TextIndex,
                    IndexWorkResource::TextBytes,
                    max_staged_bytes,
                    staged_bytes.saturating_add(observed),
                )
                .into());
            }
            Err(SourceReadFailure::LimitExceeded { .. }) => {
                return Err(source_changed_during_derivation(root, &node.path));
            }
        };
        control.check(IndexWorkStage::TextIndex)?;
        let current_hash = blake3::hash(&bytes).to_hex().to_string();
        if node.content_hash.as_deref() != Some(current_hash.as_str()) {
            return Err(source_changed_during_derivation(root, &node.path));
        }
        let mut document = None;
        let content = if is_document {
            let facts = extract_document_text_controlled(
                &bytes,
                &node.path,
                node.language.as_deref(),
                control,
            )
            .map_err(|error| document_navigation_error(&node.path, error))?;
            if let Some(remaining) = reuse_left.checked_sub(facts.retained_bytes()) {
                reuse_left = remaining;
                let content = facts.text.clone();
                document = Some(Box::new(facts));
                content
            } else {
                facts.text
            }
        } else {
            let Ok(content) = String::from_utf8(bytes) else {
                rows.push(TextIndexRow {
                    document: None,
                    path: node.path.clone(),
                    text: None,
                    reason: TextIndexSkipReason::BinaryOrNonUtf8,
                });
                continue;
            };
            content
        };
        let next_staged_bytes = staged_bytes.saturating_add(content.len() as u64);
        if next_staged_bytes > max_staged_bytes {
            return Err(IndexWorkFailure::resource_limit(
                IndexWorkStage::TextIndex,
                IndexWorkResource::TextBytes,
                max_staged_bytes,
                next_staged_bytes,
            )
            .into());
        }
        staged_bytes = next_staged_bytes;
        rows.push(TextIndexRow {
            document,
            path: node.path.clone(),
            reason: TextIndexSkipReason::Indexed,
            text: Some(IndexedFileText {
                path: node.path.clone(),
                content_hash: node.content_hash.clone(),
                byte_count: content.len(),
                line_count: content.lines().count(),
                content,
            }),
        });
    }
    Ok(rows)
}

/// Load reusable hashes and accumulate prior work in the same required source cursor.
fn indexed_file_hashes(
    store: &AtlasStore,
    control: &IndexWorkControl,
) -> Result<(HashMap<String, String>, Option<index_budget::SourceWork>), CliError> {
    let mut hashes = HashMap::new();
    let mut work = Some(index_budget::SourceWork::default());
    store.visit_source_nodes_controlled(control, |node| {
        work = work.and_then(|work| work.include(&node));
        if node.kind == NodeKind::File
            && let Some(hash) = node.content_hash
        {
            hashes.insert(node.path, hash);
        }
        Ok(())
    })?;
    Ok((hashes, work))
}

/// Load indexed file hashes for selected repository paths.
pub(crate) fn indexed_file_hashes_for_paths(
    store: &AtlasStore,
    paths: &HashSet<String>,
) -> Result<HashMap<String, String>, CliError> {
    let mut sorted_paths = paths.iter().cloned().collect::<Vec<_>>();
    sorted_paths.sort();
    Ok(store
        .load_nodes_by_paths(&sorted_paths)?
        .into_iter()
        .filter(|node| node.node.kind == NodeKind::File)
        .filter_map(|node| node.node.content_hash.map(|hash| (node.node.path, hash)))
        .collect::<HashMap<_, _>>())
}

/// Return event paths in deterministic order.
pub(crate) fn sorted_watch_paths(paths: &HashSet<PathBuf>) -> Vec<PathBuf> {
    let mut paths = paths.iter().cloned().collect::<Vec<_>>();
    paths.sort();
    paths
}

/// Normalize a deleted path if it belongs to the watched repository.
pub(crate) fn normalized_deleted_path(
    root: &Path,
    path: &Path,
) -> Result<Option<String>, CliError> {
    match normalize_repo_path(root, path) {
        Ok(path) => Ok(valid_watch_relative_path(path)),
        Err(projectatlas_core::CoreError::PathOutsideRoot { .. }) => {
            Ok(native_display_relative_path(root, path).and_then(valid_watch_relative_path))
        }
        Err(source) => Err(CliError::InvalidInput(source.to_string())),
    }
}

/// Inspect and optionally remove legacy `.purpose` files.
pub(crate) fn strip_legacy_purpose(
    root: &Path,
    config_path: Option<&Path>,
    apply: bool,
    dry_run: bool,
    strip_source_headers: bool,
) -> Result<LegacyPurposeReport, CliError> {
    let root = root.canonicalize().map_err(|source| CliError::Io {
        path: root.to_path_buf(),
        source,
    })?;
    let scan_options = scan_options_for_root(config_path, &root)?;
    let nodes = scan_repo(&root, &scan_options)?;
    let effective_dry_run = dry_run || !apply;
    let purpose_files = indexed_purpose_files(&root, &nodes);
    let mut removed = 0;
    if !effective_dry_run {
        for path in &purpose_files {
            let native = root.join(repo_path_to_native(path));
            fs::remove_file(&native).map_err(|source| CliError::Io {
                path: native,
                source,
            })?;
            removed += 1;
        }
    }
    let source_header_candidates = if strip_source_headers {
        purpose_header_candidates(&root, &nodes)?
    } else {
        Vec::new()
    };
    Ok(LegacyPurposeReport {
        applied: !effective_dry_run,
        purpose_files_found: purpose_files.len(),
        purpose_files_removed: removed,
        source_header_candidates,
        purpose_files,
    })
}

/// Collect `.purpose` files only from folders included in the normal index.
pub(crate) fn indexed_purpose_files(root: &Path, nodes: &[Node]) -> Vec<String> {
    let mut purpose_files = Vec::new();
    for node in nodes.iter().filter(|node| node.kind == NodeKind::Folder) {
        let relative = if node.path == "." {
            ".purpose".to_string()
        } else {
            format!("{}/.purpose", node.path)
        };
        let native = root.join(repo_path_to_native(&relative));
        if native.exists() {
            purpose_files.push(relative);
        }
    }
    purpose_files.sort();
    purpose_files
}

/// Return source files that appear to start with legacy Purpose headers.
pub(crate) fn purpose_header_candidates(
    root: &Path,
    nodes: &[Node],
) -> Result<Vec<String>, CliError> {
    let mut candidates = Vec::new();
    for node in nodes
        .iter()
        .filter(|node| node.kind == NodeKind::File)
        .filter(|node| is_symbol_candidate(&node.path, node.language.as_deref()))
    {
        let path = root.join(repo_path_to_native(&node.path));
        let content = fs::read_to_string(&path).map_err(|source| CliError::Io { path, source })?;
        if content
            .lines()
            .take(3)
            .any(|line| line.trim_start().contains("Purpose:"))
        {
            candidates.push(node.path.clone());
        }
    }
    Ok(candidates)
}

#[cfg(test)]
mod tests {
    use super::*;
    use projectatlas_core::graph::{
        DocumentTargetUnresolvedReason, EntitySelector, ExtendedRelationKind, GraphRelationKind,
        RelationResolution, RepositoryNodePath,
    };
    use projectatlas_db::{DbError, RepositoryGraphRelationQuery, WorktreeAlias};
    use std::error::Error;
    use std::fmt::Debug;
    use std::process::Command as StdCommand;

    #[test]
    fn guarded_reset_restores_owned_files_or_retains_them_on_namespace_change()
    -> Result<(), Box<dyn Error>> {
        for replace_namespace in [false, true] {
            let temp = tempfile::tempdir()?;
            let root = temp.path().canonicalize()?;
            let directory = root.join(".projectatlas");
            fs::create_dir(&directory)?;
            let database = directory.join("projectatlas.db");
            let wal = db_sidecar_path(&database, "wal");
            fs::write(&database, b"original main")?;
            fs::write(&wal, b"original WAL")?;
            let retained = root.join("captured-state");
            let admission = preflight_managed_reset(&database, &root)?;
            let mut injected = false;
            let result =
                reset_index_files_with_revalidation(&database, false, admission.as_ref(), || {
                    if injected || database.exists() {
                        return Ok(());
                    }
                    injected = true;
                    if !replace_namespace {
                        return Err(CliError::InvalidInput(
                            "injected reset lifecycle failure".to_owned(),
                        ));
                    }
                    fs::rename(&directory, &retained)
                        .and_then(|()| fs::create_dir(&directory))
                        .and_then(|()| fs::write(&database, b"foreign main"))
                        .and_then(|()| fs::write(&wal, b"foreign WAL"))
                        .map_err(|source| CliError::Io {
                            path: directory.clone(),
                            source,
                        })
                });
            let error = result
                .err()
                .ok_or_else(|| io::Error::other("injected reset failure was ignored"))?;
            if replace_namespace {
                if !error.to_string().contains("staged reset recovery retained") {
                    return Err(io::Error::other(format!(
                        "namespace failure did not report retention: {error}"
                    ))
                    .into());
                }
                require_eq(
                    &fs::read(&database)?,
                    &b"foreign main".to_vec(),
                    "reset recovery modified replacement main",
                )?;
                require_eq(
                    &fs::read(&wal)?,
                    &b"foreign WAL".to_vec(),
                    "reset recovery modified replacement WAL",
                )?;
                require_eq(
                    &fs::read(retained.join("projectatlas.db-wal"))?,
                    &b"original WAL".to_vec(),
                    "reset lost unstaged WAL",
                )?;
                let recoveries = fs::read_dir(&retained)?.collect::<Result<Vec<_>, _>>()?;
                let recovery = recoveries
                    .iter()
                    .find(|entry| {
                        entry
                            .file_name()
                            .to_string_lossy()
                            .starts_with("reset-recovery-")
                    })
                    .ok_or_else(|| io::Error::other("reset did not retain its staged main"))?;
                let staged_files = fs::read_dir(recovery.path())?.collect::<Result<Vec<_>, _>>()?;
                require_eq(
                    &staged_files.len(),
                    &1,
                    "reset retained unexpected staged files",
                )?;
                require_eq(
                    &fs::read(staged_files[0].path())?,
                    &b"original main".to_vec(),
                    "reset lost staged main",
                )?;
            } else {
                if !error
                    .to_string()
                    .contains("injected reset lifecycle failure")
                {
                    return Err(
                        io::Error::other(format!("reset lost lifecycle failure: {error}")).into(),
                    );
                }
                require_eq(
                    &fs::read(&database)?,
                    &b"original main".to_vec(),
                    "reset did not restore owned main",
                )?;
                require_eq(
                    &fs::read(&wal)?,
                    &b"original WAL".to_vec(),
                    "reset modified unstaged WAL",
                )?;
                if fs::read_dir(&directory)?.count() != 2 {
                    return Err(io::Error::other("restored reset left recovery artifacts").into());
                }
            }
        }
        Ok(())
    }

    /// Managed Windows spellings share one cohort; legacy recovery remains explicit.
    #[cfg(windows)]
    #[test]
    fn windows_managed_database_aliases_preserve_wal_recovery_and_reset()
    -> Result<(), Box<dyn Error>> {
        let short_path = |path: &Path| -> Result<PathBuf, Box<dyn Error>> {
            let output = StdCommand::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", "[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); (New-Object -ComObject Scripting.FileSystemObject).GetFile($env:PROJECTATLAS_TEST_DB_PATH).ShortPath"])
                .env("PROJECTATLAS_TEST_DB_PATH", path).output()?;
            if !output.status.success() {
                return Err(
                    io::Error::other(format!("short database fixture failed: {output:?}")).into(),
                );
            }
            Ok(PathBuf::from(String::from_utf8(output.stdout)?.trim()))
        };
        let mut actual_aliases = 0;
        for sensitive in [false, true] {
            let temp = tempfile::tempdir()?;
            let root = temp.path().canonicalize()?;
            let directory = root.join(".projectatlas");
            fs::create_dir(&directory)?;
            let configured = StdCommand::new("fsutil.exe")
                .current_dir(&directory)
                .args([
                    "file",
                    "setCaseSensitiveInfo",
                    ".",
                    if sensitive { "enable" } else { "disable" },
                ])
                .output()?;
            if !configured.status.success() {
                return Err(io::Error::other(format!(
                    "database case fixture failed: {configured:?}"
                ))
                .into());
            }
            let database = directory.join("projectatlas.db");
            let normal_database = temp.path().join(".projectatlas/projectatlas.db");
            let config = directory.join("config.toml");
            fs::write(&config, "[project]\nroot = \".\"\n")?;
            // Admission must check SQLite's canonical sidecars, not db.-wal/db -wal.
            fs::write(&database, b"admission-only main")?;
            let wal = db_sidecar_path(&database, "wal");
            fs::write(&wal, b"outside WAL owner")?;
            let outside_wal = root.join("admission-outside-wal");
            fs::hard_link(&wal, &outside_wal)?;
            for suffix in [".", " "] {
                let selected = normal_database.with_file_name(format!("projectatlas.db{suffix}"));
                if preflight_managed_database(&selected, &root).is_ok() {
                    return Err(
                        io::Error::other("normal suffix bypassed canonical WAL ownership").into(),
                    );
                }
            }
            fs::remove_file(&wal)?;
            fs::remove_file(&outside_wal)?;
            fs::remove_file(&database)?;
            let mut canonical = open_atlas_store_for_project(&database, &root)?;
            canonical.upsert_scan_nodes(&[projectatlas_core::Node {
                path: "file.rs".to_owned(),
                kind: projectatlas_core::NodeKind::File,
                parent_path: None,
                extension: Some(".rs".to_owned()),
                language: Some("rust".to_owned()),
                size_bytes: Some(1),
                mtime_ns: None,
                content_hash: None,
            }])?;
            canonical.set_purpose(
                "file.rs",
                "canonical purpose",
                projectatlas_core::PurposeSource::Agent,
            )?;
            let identity = canonical.project_instance_id()?;
            let short = short_path(&normal_database)?;
            if short.file_name() == normal_database.file_name() {
                drop(canonical);
                continue;
            }
            actual_aliases += 1;
            let selected = open_existing_atlas_store_for_project(&short, &root)?;
            require_eq(
                &selected.authored_purpose_revision()?,
                &1,
                "alias did not see canonical committed state",
            )?;
            selected.set_purpose(
                "file.rs",
                "shared alias purpose",
                projectatlas_core::PurposeSource::Agent,
            )?;
            require_eq(
                &canonical.authored_purpose_revision()?,
                &2,
                "new managed opens formed separate WAL cohorts",
            )?;
            drop(selected);
            drop(canonical);
            let short_wal = db_sidecar_path(&short, "wal");
            let short_shm = db_sidecar_path(&short, "shm");
            if short_wal.exists() || short_shm.exists() {
                return Err(io::Error::other("managed alias created short sidecars").into());
            }

            // A predecessor/operator cohort contains committed state not yet in main.
            let legacy = rusqlite::Connection::open(&short)?;
            legacy.execute_batch("PRAGMA wal_autocheckpoint=0; BEGIN IMMEDIATE; UPDATE metadata SET value='9' WHERE key='purpose.authored_revision'; UPDATE purposes SET purpose='pending legacy purpose'; COMMIT;")?;
            let main_before = fs::read(&database)?;
            let wal_before = fs::read(&short_wal)?;
            let shm_before = fs::read(&short_shm)?;
            for path in [&database, &short] {
                if open_atlas_store_for_project(path, &root).is_ok()
                    || open_existing_atlas_store_for_project(path, &root).is_ok()
                    || open_atlas_store_read_only_for_project(path, &root).is_ok()
                    || preflight_existing_project_binding(path, &root).is_ok()
                    || build_settings_report(path, Some(&config), OutputFormat::Json).is_ok()
                    || crate::build_root_report(path, Some(&config)).is_ok()
                    || run_init_bootstrap(
                        &root,
                        path,
                        Some(&config),
                        &InitBootstrapOptions {
                            no_scan: true,
                            force_rescan: false,
                            text_index_max_bytes: None,
                        },
                    )
                    .is_ok()
                {
                    return Err(io::Error::other(
                        "pending short cohort was silently opened or retargeted",
                    )
                    .into());
                }
            }
            require_eq(
                &fs::read(&database)?,
                &main_before,
                "refusal changed the main database",
            )?;
            require_eq(
                &fs::read(&short_wal)?,
                &wal_before,
                "refusal changed committed short WAL",
            )?;
            require_eq(
                &fs::read(&short_shm)?,
                &shm_before,
                "refusal changed short SHM",
            )?;
            // This models the error's external-tool recovery, using the original spelling.
            legacy.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
            drop(legacy);
            let recovered = open_existing_atlas_store_for_project(&short, &root)?;
            require_eq(
                &recovered.authored_purpose_revision()?,
                &9,
                "checkpointed authored state was lost",
            )?;
            require_eq(
                &recovered.project_instance_id()?,
                &identity,
                "cohort recovery changed project identity",
            )?;
            drop(recovered);

            // Restore an owned consistent triplet to model crash-pending state with no live handles.
            let legacy = rusqlite::Connection::open(&short)?;
            legacy.execute_batch("PRAGMA wal_autocheckpoint=0; UPDATE metadata SET value='10' WHERE key='purpose.authored_revision';")?;
            let crash_main = fs::read(&database)?;
            let crash_wal = fs::read(&short_wal)?;
            let crash_shm = fs::read(&short_shm)?;
            drop(legacy);
            fs::write(&database, &crash_main)?;
            fs::write(&short_wal, &crash_wal)?;
            fs::write(&short_shm, &crash_shm)?;
            let outside_main = root.join("reset-outside-main");
            fs::hard_link(&database, &outside_main)?;
            let outside_wal = root.join("reset-outside-wal");
            fs::hard_link(&short_wal, &outside_wal)?;
            let admission = preflight_managed_reset(&short, &root)?;
            let preview = reset_index_files(&short, false, true, false, admission.as_ref())?;
            let alternate_leaf = short
                .file_name()
                .ok_or_else(|| io::Error::other("short database has no leaf"))?;
            let canonical_parent_wal = db_sidecar_path(&directory.join(alternate_leaf), "wal");
            if !preview
                .files
                .iter()
                .any(|file| file.path == lossless_native_path_display(&canonical_parent_wal))
                || !same_file::is_same_file(&canonical_parent_wal, &short_wal)?
            {
                return Err(io::Error::other(
                    "reset preview omitted proven alternate recovery state",
                )
                .into());
            }
            require_eq(
                &fs::read(&short_wal)?,
                &crash_wal,
                "reset preview changed pending state",
            )?;
            reset_index_files(&short, true, false, false, admission.as_ref())?;
            if database.exists() || short_wal.exists() || short_shm.exists() {
                return Err(
                    io::Error::other("explicit reset left a database cohort behind").into(),
                );
            }
            require_eq(
                &fs::read(&outside_main)?,
                &crash_main,
                "reset modified the outside main hardlink",
            )?;
            require_eq(
                &fs::read(&outside_wal)?,
                &crash_wal,
                "reset modified the outside WAL hardlink",
            )?;
            drop(admission);

            // Identity repair must not create a short cohort ahead of the shared opener.
            let fresh = open_atlas_store_for_project(&database, &root)?;
            let identity = fresh.project_instance_id()?;
            drop(fresh);
            let repair = rusqlite::Connection::open(&database)?;
            repair.execute("DELETE FROM project_root_identity", [])?;
            drop(repair);
            let short = short_path(&normal_database)?;
            let observer = rusqlite::Connection::open(&database)?;
            let _: i64 =
                observer.query_row("SELECT count(*) FROM project_root_identity", [], |row| {
                    row.get(0)
                })?;
            run_init_bootstrap(
                &root,
                &short,
                Some(&config),
                &InitBootstrapOptions {
                    no_scan: true,
                    force_rescan: false,
                    text_index_max_bytes: None,
                },
            )?;
            if db_sidecar_path(&short, "wal").exists() || db_sidecar_path(&short, "shm").exists() {
                return Err(io::Error::other("identity repair created a short-name cohort").into());
            }
            require_eq(
                &open_existing_atlas_store_for_project(&short, &root)?.project_instance_id()?,
                &identity,
                "alias identity repair changed the instance",
            )?;
            drop(observer);
        }
        if actual_aliases == 0 && std::env::var_os("CI").is_some() {
            return Err(io::Error::other(
                "native Windows proof did not exercise a real 8.3 DB alias",
            )
            .into());
        }
        Ok(())
    }

    fn run_git_fixture(command: &mut StdCommand) -> Result<(), Box<dyn Error>> {
        let output = command.output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "Git fixture command failed: {}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ))
            .into());
        }
        Ok(())
    }

    /// Downgrade a current fixture to the released schema-19 worktree shape.
    fn drop_native_worktree_identity_schema(
        connection: &rusqlite::Connection,
    ) -> rusqlite::Result<()> {
        crate::memory::drop_fixture_schema(connection)?;
        connection.execute_batch(
            "DROP INDEX IF EXISTS idx_worktree_registrations_active_native_administrative_directory;
             DROP INDEX IF EXISTS idx_worktree_registrations_active_native_root;
             ALTER TABLE worktree_registrations DROP COLUMN git_common_directory_identity;
             ALTER TABLE worktree_registrations DROP COLUMN git_administrative_directory_identity;
             ALTER TABLE worktree_registrations DROP COLUMN last_root_identity;",
        )
    }

    #[test]
    fn synchronization_control_identity_rejects_replacement_without_caller_identity()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("control");
        let state = root.join(".projectatlas");
        let database = state.join("projectatlas.db");
        fs::create_dir_all(&state)?;
        let original = AtlasStore::open_for_project(&database, &root)?;
        let captured = require_synchronization_control_identity(&original, None)?;
        require_eq(
            &require_synchronization_control_identity(&original, Some(captured))?,
            &captured,
            "stable control identity",
        )?;
        drop(original);

        fs::rename(&state, root.join(".projectatlas-captured-control"))?;
        fs::create_dir(&state)?;
        let replacement = AtlasStore::open_for_project(&database, &root)?;
        let rejected = require_synchronization_control_identity(&replacement, Some(captured));
        require_eq(
            &rejected
                .as_ref()
                .is_err_and(|error| error.to_string().contains("control atlas identity changed")),
            &true,
            "replacement control identity rejection",
        )
    }

    /// Native discovery skips legacy reads while explicit configuration retains its guard.
    #[test]
    fn current_root_discovery_skips_legacy_reads_and_keeps_config_guards()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("source");
        fs::create_dir(&root)?;
        #[cfg(unix)]
        let root = {
            let alias = temp.path().join("source-alias");
            std::os::unix::fs::symlink(&root, &alias)?;
            alias
        };
        fs::create_dir(root.join(".projectatlas"))?;
        let database = root.join(".projectatlas/projectatlas.db");
        drop(AtlasStore::open_for_project(&database, &root)?);
        let expected = canonical_source_project_root(&root)?;
        let before = LEGACY_ROOT_CANDIDATE_READS.with(std::cell::Cell::get);
        require_eq(
            &default_cli_project_root(&database, None, false)?,
            &expected,
            "current CLI root discovery",
        )?;
        require_eq(
            &default_mcp_project_root(&database, None)?,
            &expected,
            "current MCP root discovery",
        )?;
        require_eq(
            &resolved_mcp_config_path(&database, None)?,
            &None,
            "current root without configuration",
        )?;
        let config = root.join("projectatlas.toml");
        fs::write(&config, "[project]\nroot = \".\"\n")?;
        require_eq(
            &resolved_mcp_config_path(&database, None)?
                .map(fs::canonicalize)
                .transpose()?,
            &Some(fs::canonicalize(&config)?),
            "current flat configuration discovery",
        )?;
        require_eq(
            &LEGACY_ROOT_CANDIDATE_READS.with(std::cell::Cell::get),
            &before,
            "current discovery performed an unnecessary legacy read",
        )?;
        require_eq(
            &default_mcp_project_root(&database, Some(&config))?,
            &expected,
            "explicit configuration root",
        )?;
        require_eq(
            &resolved_mcp_config_path(&database, Some(&config))?,
            &Some(absolute_path(&config)?),
            "explicit configuration selection",
        )?;
        require_eq(
            &LEGACY_ROOT_CANDIDATE_READS.with(std::cell::Cell::get),
            &before.saturating_add(2),
            "explicit configuration lost its predecessor-authority checks",
        )?;
        Ok(())
    }

    #[test]
    fn native_predecessor_discovery_reaches_the_read_only_migration_handoff()
    -> Result<(), Box<dyn Error>> {
        const NATIVE_WORKTREE_SCHEMA: i64 = 23;
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("native-predecessor-root");
        let project_dir = root.join(".projectatlas");
        fs::create_dir_all(&project_dir)?;
        let database = project_dir.join("projectatlas.db");
        let config = project_dir.join("config.toml");
        fs::write(&config, "[project]\nroot = \".\"\n")?;
        drop(AtlasStore::open_for_project(&database, &root)?);
        {
            let connection = rusqlite::Connection::open(&database)?;
            crate::memory::drop_fixture_schema(&connection)?;
            connection.execute(
                "UPDATE metadata SET value = ?1 WHERE key = 'schema_version'",
                [NATIVE_WORKTREE_SCHEMA.to_string()],
            )?;
        }
        let before = fs::read(&database)?;
        let wal = db_sidecar_path(&database, "wal");
        let wal_before = fs::read(&wal).unwrap_or_default();
        let expected = canonical_source_project_root(&root)?;
        for explicit_config in [None, Some(config.as_path())] {
            for selected in [
                default_cli_project_root(&database, explicit_config, false)?,
                default_mcp_project_root(&database, explicit_config)?,
            ] {
                require_eq(&selected, &expected, "native predecessor root")?;
                require_eq(
                    &matches!(
                        open_atlas_store_read_only_for_project(&database, &selected),
                        Err(CliError::Db(DbError::SchemaVersion { found, expected }))
                        if found == NATIVE_WORKTREE_SCHEMA
                            && expected == projectatlas_db::CURRENT_SCHEMA_VERSION
                    ),
                    &true,
                    "native predecessor did not report the supported read-only migration",
                )?;
            }
            require_eq(
                &resolved_mcp_config_path(&database, explicit_config)?
                    .map(fs::canonicalize)
                    .transpose()?,
                &Some(fs::canonicalize(&config)?),
                "native predecessor MCP configuration",
            )?;
        }
        require_eq(
            &(fs::read(&database)? == before && fs::read(wal).unwrap_or_default() == wal_before),
            &true,
            "read-only predecessor discovery changed database bytes or wrote WAL frames",
        )?;
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn default_mcp_project_root_recovers_custom_predecessor_candidate() -> Result<(), Box<dyn Error>>
    {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("legacy-project");
        let database = temp.path().join("custom-projectatlas.db");
        fs::create_dir(&root)?;
        drop(AtlasStore::open_for_project(&database, &root)?);
        {
            let connection = rusqlite::Connection::open(&database)?;
            drop_native_worktree_identity_schema(&connection)?;
            connection.execute_batch(
                "DROP TABLE project_root_identity;
                 DROP TABLE IF EXISTS graph_identity_rejections;
                 UPDATE metadata SET value = '19' WHERE key = 'schema_version';",
            )?;
        }

        let resolved = default_mcp_project_root(&database, None)?;
        require_eq(
            &resolved,
            &canonical_source_project_root(&root)?,
            "custom predecessor root recovery",
        )?;
        drop(AtlasStore::open_for_project(&database, &root)?);
        Ok(())
    }

    #[test]
    fn init_rejects_current_wrong_root_before_project_writes() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let selected_root = temp.path().join("selected-root");
        let bound_root = temp.path().join("bound-root");
        let database = temp.path().join("external-projectatlas.db");
        let config_path = selected_root.join("external-config/config.toml");
        fs::create_dir_all(&selected_root)?;
        fs::create_dir_all(&bound_root)?;
        let persisted_identity = {
            let store = AtlasStore::open_for_project(&database, &bound_root)?;
            store.project_root_identity()?
        };
        drop(AtlasStore::open_read_only_for_project(
            &database,
            &bound_root,
        )?);
        let _ = read_project_root_identity_read_only(&database)?;
        let database_before = fs::read(&database)?;
        let sidecars_before = ["wal", "shm", "journal"]
            .map(|suffix| fs::read(db_sidecar_path(&database, suffix)).ok());
        let selected_project_dir = selected_root.join(".projectatlas");
        let config_parent = config_path
            .parent()
            .ok_or_else(|| io::Error::other("selected config has no parent"))?;

        let result = run_init_bootstrap(
            &selected_root,
            &database,
            Some(&config_path),
            &InitBootstrapOptions {
                no_scan: true,
                force_rescan: false,
                text_index_max_bytes: None,
            },
        );
        require_eq(
            &matches!(result, Err(CliError::ProjectMismatch(_))),
            &true,
            "current wrong-root init did not return a typed project mismatch",
        )?;
        require_eq(
            &(!selected_project_dir.exists() && !config_parent.exists() && !config_path.exists()),
            &true,
            "current wrong-root init created selected project or config state",
        )?;
        require_eq(
            &(fs::read(&database)? == database_before
                && ["wal", "shm", "journal"]
                    .map(|suffix| fs::read(db_sidecar_path(&database, suffix)).ok())
                    == sidecars_before),
            &true,
            "current wrong-root init changed database or sidecar state",
        )?;
        let reopened = AtlasStore::open_read_only_for_project(&database, &bound_root)?;
        require_eq(
            &reopened.project_root_identity()?,
            &persisted_identity,
            "current binding after wrong-root init",
        )?;
        Ok(())
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn init_admits_legacy_config_before_repairing_missing_root_identity()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("legacy-admission-root");
        let database = temp.path().join("legacy-admission.db");
        let outside = temp.path().join("missing-legacy-target.toml");
        fs::create_dir(&root)?;
        let original_identity = {
            let store = AtlasStore::open_for_project(&database, &root)?;
            store.project_instance_id()?
        };
        let connection = rusqlite::Connection::open(&database)?;
        connection.execute("DELETE FROM project_root_identity", [])?;
        drop(connection);
        let config = root.join("projectatlas.toml");
        if !create_document_target_symlink(&outside, &config)? {
            return Ok(());
        }
        let database_before = fs::read(&database)?;
        let sidecars_before = ["wal", "shm", "journal"]
            .map(|suffix| fs::read(db_sidecar_path(&database, suffix)).ok());
        let result = run_init_bootstrap(
            &root,
            &database,
            Some(&config),
            &InitBootstrapOptions {
                no_scan: true,
                force_rescan: false,
                text_index_max_bytes: None,
            },
        );
        require_eq(
            &result.is_err(),
            &true,
            "dangling managed legacy config was admitted",
        )?;
        require_eq(
            &(fs::read(&database)? == database_before),
            &true,
            "config refusal happened after database identity repair",
        )?;
        require_eq(
            &["wal", "shm", "journal"]
                .map(|suffix| fs::read(db_sidecar_path(&database, suffix)).ok()),
            &sidecars_before,
            "config refusal changed SQLite sidecars",
        )?;
        require_eq(
            &(!outside.exists() && !root.join(".projectatlas").exists()),
            &true,
            "config refusal created generated state",
        )?;
        fs::remove_file(&config)?;
        let retry = run_init_bootstrap(
            &root,
            &database,
            Some(&config),
            &InitBootstrapOptions {
                no_scan: true,
                force_rescan: false,
                text_index_max_bytes: None,
            },
        )?;
        let reopened = AtlasStore::open_for_project(&database, &root)?;
        require_eq(
            &(retry.ok && config.is_file()),
            &true,
            "restored legacy config could not initialize",
        )?;
        require_eq(
            &reopened.project_instance_id()?,
            &original_identity,
            "supported retry changed the project identity",
        )?;
        require_eq(
            &reopened.project_root_identity()?.is_some(),
            &true,
            "supported retry did not repair the native root identity",
        )?;
        Ok(())
    }

    #[test]
    fn init_repairs_current_missing_root_identity_from_bound_metadata() -> Result<(), Box<dyn Error>>
    {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("incomplete-binding-root");
        let database = temp.path().join("incomplete-binding.db");
        fs::create_dir(&root)?;
        let project_instance_id = {
            let store = AtlasStore::open_for_project(&database, &root)?;
            store
                .project_instance_id()?
                .ok_or_else(|| io::Error::other("incomplete binding project identity is missing"))?
        };
        let connection = rusqlite::Connection::open(&database)?;
        connection.execute("DELETE FROM project_root_identity", [])?;
        drop(connection);

        let ordinary_error = AtlasStore::open_for_project(&database, &root)
            .err()
            .ok_or_else(|| io::Error::other("ordinary open repaired incomplete binding"))?;
        require_eq(
            &matches!(ordinary_error, DbError::ProjectRootIdentityMissing),
            &true,
            "ordinary open returned the wrong incomplete-binding error",
        )?;

        let wrong_root = temp.path().join("incomplete-binding-wrong-root");
        fs::create_dir(&wrong_root)?;
        let database_before = fs::read(&database)?;
        let sidecars_before = ["wal", "shm", "journal"]
            .map(|suffix| fs::read(db_sidecar_path(&database, suffix)).ok());
        let wrong_result = run_init_bootstrap(
            &wrong_root,
            &database,
            None,
            &InitBootstrapOptions {
                no_scan: true,
                force_rescan: false,
                text_index_max_bytes: None,
            },
        );
        require_eq(
            &matches!(wrong_result, Err(CliError::ProjectMismatch(_))),
            &true,
            "incomplete-binding init accepted a different root",
        )?;
        require_eq(
            &fs::read(&database)?,
            &database_before,
            "wrong-root incomplete-binding init changed database bytes",
        )?;
        require_eq(
            &["wal", "shm", "journal"]
                .map(|suffix| fs::read(db_sidecar_path(&database, suffix)).ok()),
            &sidecars_before,
            "wrong-root incomplete-binding init changed SQLite sidecars",
        )?;

        let report = run_init_bootstrap(
            &root,
            &database,
            None,
            &InitBootstrapOptions {
                no_scan: true,
                force_rescan: false,
                text_index_max_bytes: None,
            },
        )?;
        require_eq(
            &report.ok,
            &true,
            "explicit init did not repair the incomplete binding",
        )?;

        let reopened = AtlasStore::open_for_project(&database, &root)?;
        require_eq(
            &reopened.project_instance_id()?,
            &Some(project_instance_id),
            "explicit init changed the project identity while repairing the root",
        )?;
        require_eq(
            &reopened.project_root_identity()?,
            &Some(projectatlas_core::CanonicalProjectRoot::from_path(&root)?),
            "explicit init did not restore the native root identity",
        )?;
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn init_rejects_predecessor_wrong_root_before_project_writes() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let selected_root = temp.path().join("selected-predecessor-root");
        let bound_root = temp.path().join("bound-predecessor-root");
        let database = temp.path().join("external-predecessor.db");
        let config_path = selected_root.join("external-config/config.toml");
        fs::create_dir_all(&selected_root)?;
        fs::create_dir_all(&bound_root)?;
        drop(AtlasStore::open_for_project(&database, &bound_root)?);
        {
            let connection = rusqlite::Connection::open(&database)?;
            drop_native_worktree_identity_schema(&connection)?;
            connection.execute_batch(
                "DROP TABLE project_root_identity;
                 DROP TABLE IF EXISTS graph_identity_rejections;
                 UPDATE metadata SET value = '19' WHERE key = 'schema_version';",
            )?;
        }
        read_legacy_project_root_candidate_read_only(&database)?;
        let database_before = fs::read(&database)?;
        let sidecars_before = ["wal", "shm", "journal"]
            .map(|suffix| fs::read(db_sidecar_path(&database, suffix)).ok());
        let selected_project_dir = selected_root.join(".projectatlas");
        let config_parent = config_path
            .parent()
            .ok_or_else(|| io::Error::other("selected predecessor config has no parent"))?;

        let result = run_init_bootstrap(
            &selected_root,
            &database,
            Some(&config_path),
            &InitBootstrapOptions {
                no_scan: true,
                force_rescan: false,
                text_index_max_bytes: None,
            },
        );
        require_eq(
            &matches!(result, Err(CliError::ProjectMismatch(_))),
            &true,
            "predecessor wrong-root init did not return a typed project mismatch",
        )?;
        require_eq(
            &(!selected_project_dir.exists() && !config_parent.exists() && !config_path.exists()),
            &true,
            "predecessor wrong-root init created selected project or config state",
        )?;
        require_eq(
            &(fs::read(&database)? == database_before
                && ["wal", "shm", "journal"]
                    .map(|suffix| fs::read(db_sidecar_path(&database, suffix)).ok())
                    == sidecars_before),
            &true,
            "predecessor wrong-root init changed database or sidecar state",
        )?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn runtime_rejects_non_authoritative_predecessor_before_config_discovery()
    -> Result<(), Box<dyn Error>> {
        fn is_ambiguous_predecessor(error: &CliError) -> bool {
            matches!(error, CliError::Db(DbError::ProjectRootIdentityMissing))
        }

        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let temp = tempfile::tempdir()?;
        let raw_root = temp
            .path()
            .join(OsString::from_vec(b"runtime-repo\\name".to_vec()));
        let replacement_root = temp.path().join("runtime-repo/name");
        let database = temp.path().join("runtime-custom-predecessor.db");
        fs::create_dir_all(&raw_root)?;
        drop(AtlasStore::open_for_project(&database, &raw_root)?);
        {
            let connection = rusqlite::Connection::open(&database)?;
            drop_native_worktree_identity_schema(&connection)?;
            connection.execute_batch(
                "DROP TABLE project_root_identity;
                 DROP TABLE IF EXISTS graph_identity_rejections;
                 UPDATE metadata SET value = '19' WHERE key = 'schema_version';",
            )?;
            connection.execute(
                "INSERT INTO metadata(key, value) VALUES('project_root', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [replacement_root.to_string_lossy().into_owned()],
            )?;
        }
        let replacement_config = replacement_root.join(".projectatlas/config.toml");
        fs::create_dir_all(
            replacement_config
                .parent()
                .ok_or_else(|| io::Error::other("replacement config has no parent"))?,
        )?;
        fs::write(
            &replacement_config,
            format!(
                "[project]\nroot = {}\n",
                serde_json::to_string(&replacement_root.to_string_lossy())?
            ),
        )?;
        let replacement_config_before = fs::read(&replacement_config)?;
        require_condition(
            matches!(
                read_legacy_project_root_candidate_read_only(&database),
                Err(DbError::ProjectRootIdentityMissing)
            ),
            "non-authoritative predecessor candidate was exposed",
        )?;
        let database_before = fs::read(&database)?;
        let sidecars_before = ["wal", "shm", "journal"]
            .map(|suffix| fs::read(db_sidecar_path(&database, suffix)).ok());

        require_condition(
            default_mcp_project_root(&database, None)
                .is_err_and(|error| is_ambiguous_predecessor(&error)),
            "default MCP discovery admitted an ambiguous predecessor",
        )?;
        require_condition(
            default_cli_project_root(&database, None, false)
                .is_err_and(|error| is_ambiguous_predecessor(&error)),
            "default CLI discovery admitted an ambiguous predecessor",
        )?;
        require_condition(
            resolved_mcp_config_path(&database, None)
                .is_err_and(|error| is_ambiguous_predecessor(&error)),
            "MCP config discovery admitted an ambiguous predecessor",
        )?;
        require_condition(
            resolved_mcp_config_path(&database, Some(&replacement_config))
                .is_err_and(|error| is_ambiguous_predecessor(&error)),
            "explicit MCP config bypassed ambiguous predecessor admission",
        )?;
        require_condition(
            crate::build_harness_mcp_config_report(
                crate::HarnessConfig::McpJson,
                "ambiguous-predecessor",
                &database,
                None,
                false,
            )
            .is_err_and(|error| is_ambiguous_predecessor(&error)),
            "generated MCP config admitted an ambiguous predecessor",
        )?;
        require_condition(
            build_settings_report(&database, None, OutputFormat::Json)
                .is_err_and(|error| is_ambiguous_predecessor(&error)),
            "settings discovery admitted an ambiguous predecessor",
        )?;
        require_condition(
            fs::read(&replacement_config)? == replacement_config_before,
            "ambiguous predecessor discovery changed the replacement config",
        )?;
        require_condition(
            fs::read(&database)? == database_before
                && ["wal", "shm", "journal"]
                    .map(|suffix| fs::read(db_sidecar_path(&database, suffix)).ok())
                    == sidecars_before,
            "ambiguous predecessor discovery changed database or sidecars",
        )?;
        Ok(())
    }

    #[test]
    fn synchronized_repository_read_holds_catalog_writer_exclusion() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("control");
        let database = root.join(".projectatlas/projectatlas.db");
        fs::create_dir_all(
            database
                .parent()
                .ok_or_else(|| io::Error::other("control database has no parent"))?,
        )?;
        let control = AtlasStore::open_for_project(&database, &root)?;
        let control_project = control
            .project_instance_id()?
            .ok_or(DbError::ProjectInstanceIdentityMissing)?;
        let writer_blocked = std::cell::Cell::new(false);

        let overview = synchronize_registered_worktree_usage_with_catalog_validation(
            &database,
            &root,
            Some(control_project),
            None,
            |_, _| Ok(()),
            || Ok(()),
            |reader| {
                let contender = rusqlite::Connection::open(&database).map_err(DbError::from)?;
                contender
                    .busy_timeout(Duration::ZERO)
                    .map_err(DbError::from)?;
                match contender.execute_batch("BEGIN IMMEDIATE") {
                    Err(rusqlite::Error::SqliteFailure(code, _))
                        if matches!(
                            code.code,
                            rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                        ) =>
                    {
                        writer_blocked.set(true);
                    }
                    Ok(()) => contender.execute_batch("ROLLBACK").map_err(DbError::from)?,
                    Err(error) => return Err(DbError::from(error)),
                }
                reader.repository_token_overview()
            },
        )?;
        require_eq(
            &writer_blocked.get(),
            &true,
            "repository aggregate read writer exclusion",
        )?;
        require_eq(&overview.calls, &0, "empty synchronized repository report")
    }

    #[test]
    fn synchronization_rejects_a_registration_committed_after_catalog_capture()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("control");
        let database = root.join(".projectatlas/projectatlas.db");
        let common = temp.path().join("common.git");
        let admin = common.join("worktrees/added");
        let target = temp.path().join("added");
        for path in [&root, &admin, &target] {
            fs::create_dir_all(path)?;
        }
        fs::create_dir_all(
            database
                .parent()
                .ok_or_else(|| io::Error::other("control database has no parent"))?,
        )?;
        let control = AtlasStore::open_for_project(&database, &root)?;
        let control_project = control
            .project_instance_id()?
            .ok_or(DbError::ProjectInstanceIdentityMissing)?;
        let alias = WorktreeAlias::parse("added")?;

        let result = synchronize_registered_worktree_usage_with_catalog_validation(
            &database,
            &root,
            Some(control_project),
            None,
            |_, _| Ok(()),
            || {
                control.register_worktree(
                    &alias,
                    &common,
                    &admin,
                    &"01".repeat(32),
                    &target,
                    None,
                    1,
                )?;
                Ok(())
            },
            |_| Ok(()),
        );
        require_eq(
            &result.as_ref().is_err_and(|error| {
                error
                    .to_string()
                    .contains("catalog changed during aggregate synchronization")
            }),
            &true,
            "concurrent registration catalog rejection",
        )?;
        require_eq(
            &control.worktree_registration(&alias)?.registration_id,
            &1,
            "concurrently committed registration",
        )
    }

    #[test]
    fn unbound_worktree_synchronization_revalidates_git_lifecycle_before_binding()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let primary = temp.path().join("primary");
        let linked = temp.path().join("linked");
        fs::create_dir(&primary)?;
        run_git_fixture(StdCommand::new("git").current_dir(&primary).arg("init"))?;
        for (key, value) in [
            ("user.name", "ProjectAtlas Test"),
            ("user.email", "projectatlas@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            run_git_fixture(
                StdCommand::new("git")
                    .current_dir(&primary)
                    .args(["config", key, value]),
            )?;
        }
        fs::write(primary.join("lib.rs"), "pub fn primary() {}\n")?;
        run_git_fixture(
            StdCommand::new("git")
                .current_dir(&primary)
                .args(["add", "."]),
        )?;
        run_git_fixture(
            StdCommand::new("git")
                .current_dir(&primary)
                .args(["commit", "-m", "fixture"]),
        )?;
        run_git_fixture(
            StdCommand::new("git")
                .current_dir(&primary)
                .args(["worktree", "add", "-b", "captured"])
                .arg(&linked),
        )?;

        let RepositoryStructure::Git(repository) =
            projectatlas_fs::worktree::discover_repository_structure(&primary)?
        else {
            return Err(io::Error::other("Git fixture was not discovered").into());
        };
        let root = linked.canonicalize()?;
        let entry = repository
            .worktrees
            .iter()
            .find(|entry| match &entry.state {
                GitWorktreeState::Active {
                    root: candidate, ..
                } => candidate == &root,
                GitWorktreeState::Missing { .. } | GitWorktreeState::Invalid { .. } => false,
            })
            .ok_or_else(|| io::Error::other("linked fixture was not discovered"))?;
        let administrative_directory = entry.administrative_directory.clone();
        let administrative_identity = git_administrative_identity(&administrative_directory)?;
        let alias = WorktreeAlias::parse("captured")?;
        let control_database = primary.join(".projectatlas/projectatlas.db");
        fs::create_dir_all(primary.join(".projectatlas"))?;
        let control = AtlasStore::open_for_project(&control_database, &primary)?;
        let registration = control.register_worktree(
            &alias,
            &repository.common_directory,
            &administrative_directory,
            &administrative_identity,
            &root,
            None,
            1,
        )?;
        require_registered_worktree_lifecycle(&registration, &root)?;

        let target_database = root.join(".projectatlas/projectatlas.db");
        fs::create_dir_all(root.join(".projectatlas"))?;
        let target = AtlasStore::open_for_project(&target_database, &root)?;
        target.record_usage(&usage_from_text(
            "captured",
            "atlas_overview",
            None,
            None,
            "pub fn captured() {}",
            "repository overview",
        ))?;
        let snapshot = target.export_worktree_usage_snapshot()?;
        drop(target);

        let preserved_target = root.join(".projectatlas-snapshot-race");
        let replacement_project = std::cell::Cell::new(None);
        let replaced_database = synchronize_registered_worktree_usage_with_catalog_validation(
            &control_database,
            &primary,
            control.project_instance_id()?,
            None,
            |captured, captured_root| {
                require_eq(
                    &captured.registration_id,
                    &registration.registration_id,
                    "snapshot-race registration",
                )
                .map_err(|error| CliError::InvalidInput(error.to_string()))?;
                if captured_root != root.as_path() {
                    return Err(CliError::InvalidInput(
                        "snapshot-race root changed".to_string(),
                    ));
                }
                fs::rename(root.join(".projectatlas"), &preserved_target)?;
                fs::create_dir(root.join(".projectatlas"))?;
                let replacement = AtlasStore::open_for_project(&target_database, &root)?;
                replacement_project.set(replacement.project_instance_id()?);
                Ok(())
            },
            || Ok(()),
            |_| Ok(()),
        );
        require_eq(
            &replaced_database.as_ref().is_err_and(|error| {
                error
                    .to_string()
                    .contains("atlas changed after its usage snapshot was captured")
            }),
            &true,
            "same-lifecycle database replacement rejection",
        )?;
        require_eq(
            &(replacement_project.get().is_some()
                && replacement_project.get() != Some(snapshot.project_instance_id())),
            &true,
            "snapshot-race replacement identity",
        )?;
        let stored = control.worktree_registration(&alias)?;
        require_eq(
            &(stored.project_instance_id.is_none()
                && stored.accepted_telemetry_revision == 0
                && control.registered_worktree_token_overview(&alias)?.calls == 0),
            &true,
            "database replacement rollback state",
        )?;
        fs::remove_dir_all(root.join(".projectatlas"))?;
        fs::rename(&preserved_target, root.join(".projectatlas"))?;

        run_git_fixture(
            StdCommand::new("git")
                .current_dir(&primary)
                .args(["worktree", "remove", "--force"])
                .arg(&linked),
        )?;
        run_git_fixture(
            StdCommand::new("git")
                .current_dir(&primary)
                .args(["worktree", "add", "-b", "replacement"])
                .arg(&linked),
        )?;
        fs::create_dir_all(root.join(".projectatlas"))?;
        let replacement = AtlasStore::open_for_project(&target_database, &root)?;
        let replacement_project = replacement
            .project_instance_id()?
            .ok_or(DbError::ProjectInstanceIdentityMissing)?;
        require_eq(
            &(replacement_project != snapshot.project_instance_id()),
            &true,
            "replacement worktree atlas identity",
        )?;
        drop(replacement);

        let rejected = require_registered_worktree_lifecycle(&registration, &root);
        require_eq(
            &rejected.as_ref().is_err_and(|error| {
                error
                    .to_string()
                    .contains("administrative lifecycle changed")
            }),
            &true,
            "replacement Git lifecycle rejection",
        )?;
        let stored = control.worktree_registration(&alias)?;
        require_eq(
            &stored.project_instance_id,
            &None,
            "failed revalidation project binding",
        )?;
        require_eq(
            &stored.accepted_telemetry_revision,
            &0,
            "failed revalidation telemetry revision",
        )?;
        require_eq(
            &control.registered_worktree_token_overview(&alias)?.calls,
            &0,
            "failed revalidation token totals",
        )?;

        control.retire_worktree(registration.registration_id, &alias, 2)?;
        let RepositoryStructure::Git(replacement_repository) =
            projectatlas_fs::worktree::discover_repository_structure(&primary)?
        else {
            return Err(io::Error::other("replacement Git fixture was not discovered").into());
        };
        let replacement_entry = replacement_repository
            .worktrees
            .iter()
            .find(|entry| match &entry.state {
                GitWorktreeState::Active {
                    root: candidate, ..
                } => candidate == &root,
                GitWorktreeState::Missing { .. } | GitWorktreeState::Invalid { .. } => false,
            })
            .ok_or_else(|| io::Error::other("replacement worktree was not discovered"))?;
        let replacement_alias = WorktreeAlias::parse("replacement")?;
        let replacement_registration = control.register_worktree(
            &replacement_alias,
            &replacement_repository.common_directory,
            &replacement_entry.administrative_directory,
            &git_administrative_identity(&replacement_entry.administrative_directory)?,
            &root,
            None,
            3,
        )?;
        let preserved_target = root.join(".projectatlas-concurrent-binding");
        fs::rename(root.join(".projectatlas"), &preserved_target)?;
        let concurrent_binding = synchronize_registered_worktree_usage_with_catalog_validation(
            &control_database,
            &primary,
            control.project_instance_id()?,
            None,
            |_, _| Ok(()),
            || {
                fs::rename(&preserved_target, root.join(".projectatlas"))?;
                control.bind_worktree_project(
                    replacement_registration.registration_id,
                    &replacement_alias,
                    &root,
                    replacement_project,
                )?;
                Ok(())
            },
            |_| Ok(()),
        );
        require_eq(
            &concurrent_binding.as_ref().is_err_and(|error| {
                error
                    .to_string()
                    .contains("catalog changed during aggregate synchronization")
            }),
            &true,
            "concurrent unbound-to-bound catalog rejection",
        )?;
        require_eq(
            &control
                .worktree_registration(&replacement_alias)?
                .project_instance_id,
            &Some(replacement_project),
            "concurrently committed project binding",
        )?;

        let target = AtlasStore::open_for_project(&target_database, &root)?;
        target.record_usage(&usage_from_text(
            "replacement",
            "atlas_overview",
            None,
            None,
            "pub fn example() {}",
            "overview",
        ))?;
        drop(target);
        let identity = control
            .session_database_file_identity()
            .ok_or_else(|| io::Error::other("missing control file identity"))?;
        let budget = standalone_index_work_control();
        let project = control.project_instance_id()?;
        let captures = std::sync::atomic::AtomicUsize::new(0);
        let read = || -> Result<_, CliError> {
            let mut session = LiveTokenRead {
                identity: &identity,
                budget: &budget,
                missing: Vec::new(),
            };
            let report = synchronize_registered_worktree_usage_with_catalog_validation(
                &control_database,
                &primary,
                project,
                Some(&mut session),
                |_, _| {
                    captures.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    Ok(())
                },
                || Ok(()),
                AtlasStore::repository_token_overview,
            )?;
            Ok((report.calls, session.missing))
        };
        let start = std::sync::Barrier::new(2);
        let concurrent = || {
            start.wait();
            read()
        };
        let (first, second) = std::thread::scope(|scope| {
            let peer = scope.spawn(concurrent);
            (concurrent(), peer.join())
        });
        require_eq(&first?, &(1, vec![]), "first live import")?;
        let second = second.map_err(|_panic| io::Error::other("second reader panicked"))??;
        require_eq(&second, &(1, vec![]), "second window")?;
        fs::rename(root.join(".projectatlas"), &preserved_target)?;
        require_eq(
            &read()?,
            &(1, vec![replacement_alias.to_string()]),
            "missing origin",
        )?;
        fs::rename(&preserved_target, root.join(".projectatlas"))?;
        require_eq(&read()?, &(1, vec![]), "reconnected origin")?;
        require_eq(
            &captures.load(std::sync::atomic::Ordering::Relaxed),
            &1,
            "one snapshot for one revision",
        )?;
        budget.cancel();
        require_eq(&read().is_err(), &true, "cancelled live import")
    }

    #[test]
    fn worker_pools_respect_work_cardinality_and_runtime_ceiling() {
        for (work_items, max_workers, expected) in [
            (0, 16, 0),
            (1, 16, 1),
            (8, 16, 8),
            (64, 16, 16),
            (64, usize::MAX, INDEX_WORKER_SAFE_CEILING),
            (8, 0, 1),
        ] {
            assert_eq!(
                worker_count_for_work(work_items, max_workers),
                expected,
                "work_items={work_items}, max_workers={max_workers}"
            );
        }
    }

    #[test]
    fn staged_classifications_prefer_registry_then_bounded_text_evidence() {
        let file = |path: &str, language: Option<&str>| Node {
            path: path.to_string(),
            kind: NodeKind::File,
            parent_path: None,
            extension: None,
            language: language.map(str::to_string),
            size_bytes: Some(1),
            mtime_ns: Some(1),
            content_hash: Some("hash".to_string()),
        };
        let nodes = vec![
            file("docs/guide.md", Some("markdown")),
            file("notes", None),
            file("blob", None),
        ];
        let rows = vec![
            TextIndexRow {
                document: None,
                path: "docs/guide.md".to_string(),
                text: None,
                reason: TextIndexSkipReason::BinaryOrNonUtf8,
            },
            TextIndexRow {
                document: None,
                path: "notes".to_string(),
                text: Some(IndexedFileText {
                    path: "notes".to_string(),
                    content_hash: Some("hash".to_string()),
                    byte_count: 1,
                    line_count: 1,
                    content: "x".to_string(),
                }),
                reason: TextIndexSkipReason::Indexed,
            },
            TextIndexRow {
                document: None,
                path: "blob".to_string(),
                text: None,
                reason: TextIndexSkipReason::BinaryOrNonUtf8,
            },
        ];

        assert_eq!(
            stage_file_content_classifications(&nodes, &rows),
            vec![
                FileContentClassification {
                    path: "docs/guide.md".to_string(),
                    classification:
                        projectatlas_core::language::ContentClassification::Documentation,
                },
                FileContentClassification {
                    path: "notes".to_string(),
                    classification: projectatlas_core::language::ContentClassification::OtherText,
                },
                FileContentClassification {
                    path: "blob".to_string(),
                    classification: projectatlas_core::language::ContentClassification::Opaque,
                },
            ]
        );
    }

    #[test]
    fn classified_navigation_capability_is_closed_and_directional() {
        let report = classified_navigation_capabilities();
        assert_eq!(
            report.classifications,
            [
                ContentClassification::Source,
                ContentClassification::Documentation,
                ContentClassification::ConfigurationData,
                ContentClassification::OtherText,
                ContentClassification::Opaque,
            ]
        );
        assert_eq!(
            report.selections,
            [
                ContentSelection::Source,
                ContentSelection::Documentation,
                ContentSelection::Both,
            ]
        );
        assert_eq!(report.document_relation, "extended:documents");
        assert_eq!(report.inbound_document_view, "documented_by");
    }

    #[test]
    fn settings_publication_identity_rejects_mixed_snapshots() {
        let fingerprint = "a".repeat(64);
        let diagnostic = DatabasePublicationReport {
            state: IndexPublicationState::Complete,
            contract_fingerprint: Some(fingerprint.clone()),
            contract_fingerprint_state: DatabasePublicationContractState::Valid,
            generation: IndexGeneration::new(4),
        };
        let matching = IndexPublication {
            state: IndexPublicationState::Complete,
            contract_fingerprint: Some(fingerprint),
            generation: IndexGeneration::new(4),
        };
        assert!(settings_publication_matches(
            Some(&diagnostic),
            Some(&matching)
        ));

        let next_generation = IndexPublication {
            generation: IndexGeneration::new(5),
            ..matching.clone()
        };
        assert!(!settings_publication_matches(
            Some(&diagnostic),
            Some(&next_generation)
        ));

        let invalid = DatabasePublicationReport {
            contract_fingerprint: None,
            contract_fingerprint_state: DatabasePublicationContractState::Invalid,
            ..diagnostic
        };
        assert!(!settings_publication_matches(
            Some(&invalid),
            Some(&matching)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn settings_report_uses_native_db_identity_when_display_is_unavailable()
    -> Result<(), Box<dyn Error>> {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let temp = tempfile::tempdir()?;
        let raw_name = OsString::from_vec(vec![b'r', b'o', b'o', b't', 0x80]);
        let root = temp.path().join(&raw_name);
        let database = root.join(".projectatlas/projectatlas.db");
        fs::create_dir_all(
            database
                .parent()
                .ok_or_else(|| io::Error::other("raw-root database has no parent"))?,
        )?;
        drop(AtlasStore::open_for_project(&database, &root)?);

        let report = build_settings_report(&database, None, OutputFormat::Json)?;
        require_eq(
            &report.root_detection_source,
            &"db".to_string(),
            "native database root detection source",
        )?;
        require_eq(
            &report.repo_root,
            &None,
            "unavailable native database root display",
        )?;
        let serialized = serde_json::to_string(&report)?;
        require_eq(
            &serialized.contains('\u{fffd}'),
            &false,
            "serialized settings fabricated a replacement root",
        )?;
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn lossless_native_path_display_preserves_absolute_volume_guid_paths()
    -> Result<(), Box<dyn Error>> {
        let volume = r"\\?\Volume{01234567-89ab-cdef-0123-456789abcdef}\repo\file";
        let volume_display = lossless_native_path_display(Path::new(volume))
            .ok_or_else(|| io::Error::other("volume-GUID path was not UTF-8"))?;
        require_eq(
            &volume_display,
            &volume.to_string(),
            "lossless volume-GUID display",
        )?;
        require_eq(
            &Path::new(&volume_display).is_absolute(),
            &true,
            "volume-GUID display remained absolute",
        )?;

        let drive = lossless_native_path_display(Path::new(r"\\?\C:\repo\file"))
            .ok_or_else(|| io::Error::other("extended drive path was not UTF-8"))?;
        require_eq(
            &drive,
            &"C:/repo/file".to_string(),
            "normalized extended drive display",
        )?;
        require_eq(
            &Path::new(&drive).is_absolute(),
            &true,
            "extended drive display remained absolute",
        )?;

        let unc = lossless_native_path_display(Path::new(r"\\?\UNC\server\share\repo\file"))
            .ok_or_else(|| io::Error::other("extended UNC path was not UTF-8"))?;
        require_eq(
            &unc,
            &"//server/share/repo/file".to_string(),
            "normalized extended UNC display",
        )?;
        require_eq(
            &Path::new(&unc).is_absolute(),
            &true,
            "extended UNC display remained absolute",
        )?;
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn settings_report_preserves_verbatim_native_root_projection() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let base = temp
            .path()
            .to_str()
            .ok_or("temporary directory was not UTF-8")?;
        let long_component = "a".repeat(220);
        let root = PathBuf::from(format!(r"\\?\{base}\{long_component}"));
        fs::create_dir(&root)?;
        let database = root.join(".projectatlas/projectatlas.db");
        fs::create_dir_all(
            database
                .parent()
                .ok_or("verbatim settings database has no parent")?,
        )?;
        drop(AtlasStore::open_for_project(&database, &root)?);

        let config = temp.path().join("verbatim-settings-config.toml");
        fs::write(
            &config,
            format!(
                "[project]\nroot = {}\n",
                serde_json::to_string(
                    &root
                        .to_str()
                        .ok_or("verbatim root was not UTF-8")?
                        .to_owned()
                )?
            ),
        )?;
        let expected = CanonicalProjectRoot::from_path(&root)?.display_string()?;
        if !expected.starts_with(r"\\?\") {
            return Err("verbatim root lost its extended prefix".into());
        }

        let report = build_settings_report(&database, Some(&config), OutputFormat::Json)?;
        require_eq(
            &report.repo_root,
            &Some(expected.clone()),
            "JSON settings verbatim root",
        )?;
        let json = serde_json::to_value(&report)?;
        require_eq(
            &json.get("repo_root"),
            &Some(&Value::String(expected.clone())),
            "JSON settings verbatim root field",
        )?;
        let toon = crate::render_settings_report(&report);
        let toon_value: Value = toon_format::decode_default(&toon)?;
        require_eq(
            &toon_value.pointer("/settings/repo_root"),
            &Some(&Value::String(expected)),
            "TOON settings verbatim root field",
        )?;
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn settings_report_accepts_case_only_root_rename() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let original = temp.path().join("CaseOnlyRoot");
        let staging = temp.path().join("CaseOnlyRootStaging");
        let renamed = temp.path().join("caseonlyroot");
        fs::create_dir(&original)?;
        let database = original.join(".projectatlas/projectatlas.db");
        fs::create_dir_all(
            database
                .parent()
                .ok_or_else(|| io::Error::other("case-only database has no parent"))?,
        )?;
        drop(AtlasStore::open_for_project(&database, &original)?);

        fs::rename(&original, &staging)?;
        fs::rename(&staging, &renamed)?;
        let renamed_database = renamed.join(".projectatlas/projectatlas.db");
        let config = temp.path().join("case-only-config.toml");
        fs::write(
            &config,
            format!(
                "[project]\nroot = {}\n",
                serde_json::to_string(&renamed.to_string_lossy())?
            ),
        )?;

        let report = build_settings_report(&renamed_database, Some(&config), OutputFormat::Json)?;
        require_eq(
            &report.root_verified,
            &true,
            "settings accepted case-only root rename",
        )?;
        require_eq(
            &report.root_mismatches.is_empty(),
            &true,
            "case-only root rename mismatch diagnostics",
        )?;
        let json = serde_json::to_value(&report)?;
        require_eq(
            &json.get("root_verified"),
            &Some(&Value::Bool(true)),
            "JSON settings root verification",
        )?;
        let toon = crate::render_settings_report(&report);
        let toon_value: Value = toon_format::decode_default(&toon)?;
        require_eq(
            &toon_value.pointer("/settings/root_verified"),
            &Some(&Value::Bool(true)),
            "TOON settings root verification",
        )?;
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn settings_report_rejects_case_sensitive_sibling() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let parent = temp.path().join("case-sensitive-parent");
        fs::create_dir(&parent)?;
        let enabled = StdCommand::new("fsutil")
            .args(["file", "SetCaseSensitiveInfo"])
            .arg(&parent)
            .arg("enable")
            .status()
            .is_ok_and(|status| status.success());
        if !enabled {
            return Ok(());
        }

        let stored_root = parent.join("Repo");
        let selected_root = parent.join("repo");
        fs::create_dir(&stored_root)?;
        fs::create_dir(&selected_root)?;
        let database = stored_root.join(".projectatlas/projectatlas.db");
        fs::create_dir_all(
            database
                .parent()
                .ok_or_else(|| io::Error::other("case-sensitive database has no parent"))?,
        )?;
        drop(AtlasStore::open_for_project(&database, &stored_root)?);
        let config = temp.path().join("case-sensitive-config.toml");
        fs::write(
            &config,
            format!(
                "[project]\nroot = {}\n",
                serde_json::to_string(&selected_root.to_string_lossy())?
            ),
        )?;

        let report = build_settings_report(&database, Some(&config), OutputFormat::Json)?;
        require_eq(
            &report.root_verified,
            &false,
            "settings rejected case-sensitive sibling",
        )?;
        require_eq(
            &report.root_mismatches.is_empty(),
            &false,
            "case-sensitive sibling mismatch diagnostics",
        )?;
        let json = serde_json::to_value(&report)?;
        require_eq(
            &json.get("root_verified"),
            &Some(&Value::Bool(false)),
            "JSON case-sensitive sibling verification",
        )?;
        let toon = crate::render_settings_report(&report);
        let toon_value: Value = toon_format::decode_default(&toon)?;
        require_eq(
            &toon_value.pointer("/settings/root_verified"),
            &Some(&Value::Bool(false)),
            "TOON case-sensitive sibling verification",
        )?;
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn freshness_and_symbol_build_revalidate_case_only_root_without_sibling_mutation()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let original = temp.path().join("CaseOnlyRuntimeRoot");
        let staging = temp.path().join("CaseOnlyRuntimeRootStaging");
        let renamed = temp.path().join("caseonlyruntimeroot");
        fs::create_dir(&original)?;
        fs::write(original.join("lib.rs"), "pub fn runtime_root() {}\n")?;
        let database = original.join(".projectatlas/projectatlas.db");
        fs::create_dir_all(
            database
                .parent()
                .ok_or_else(|| io::Error::other("case-only runtime database has no parent"))?,
        )?;
        let original_plan = ScanRuntimePlan::for_path(None, &original, None)?;
        let symbol_options = SymbolBuildOptions::new(1_024, Some(1), None);
        let mut original_store = open_atlas_store_for_project(&database, &original)?;
        run_scan_pipeline(&mut original_store, &original_plan, &symbol_options)?;
        let initial_project = original_store
            .project_instance_id()?
            .ok_or_else(|| io::Error::other("case-only runtime project identity is missing"))?;
        drop(original_store);

        fs::rename(&original, &staging)?;
        fs::rename(&staging, &renamed)?;
        let renamed_database = renamed.join(".projectatlas/projectatlas.db");
        let fresh = open_fresh_atlas_store_for_project(&renamed_database, &renamed, None)?;
        require_eq(
            &fresh.project_instance_id()?,
            &Some(initial_project),
            "fresh read after case-only root rename",
        )?;
        drop(fresh);

        let renamed_plan = ScanRuntimePlan::for_path(None, &renamed, None)?;
        let mut renamed_store = open_atlas_store_for_project(&renamed_database, &renamed)?;
        run_symbol_build_pipeline(&mut renamed_store, &renamed_plan, &symbol_options, None)?;
        require_eq(
            &renamed_store.project_instance_id()?,
            &Some(initial_project),
            "symbol build after case-only root rename",
        )?;
        drop(renamed_store);

        let case_sensitive_parent = temp.path().join("runtime-case-sensitive-parent");
        fs::create_dir(&case_sensitive_parent)?;
        let enabled = StdCommand::new("fsutil")
            .args(["file", "SetCaseSensitiveInfo"])
            .arg(&case_sensitive_parent)
            .arg("enable")
            .status()
            .is_ok_and(|status| status.success());
        if !enabled {
            return Ok(());
        }
        let stored_root = case_sensitive_parent.join("Repo");
        let selected_root = case_sensitive_parent.join("repo");
        fs::create_dir(&stored_root)?;
        fs::create_dir(&selected_root)?;
        fs::write(stored_root.join("lib.rs"), "pub fn stored_root() {}\n")?;
        let sibling_database = stored_root.join(".projectatlas/projectatlas.db");
        fs::create_dir_all(
            sibling_database
                .parent()
                .ok_or_else(|| io::Error::other("case-sensitive runtime database has no parent"))?,
        )?;
        let sibling_plan = ScanRuntimePlan::for_path(None, &stored_root, None)?;
        let mut sibling_store = open_atlas_store_for_project(&sibling_database, &stored_root)?;
        run_scan_pipeline(&mut sibling_store, &sibling_plan, &symbol_options)?;
        drop(sibling_store);

        let sidecar_bytes = |path: &Path| -> Result<Vec<Option<Vec<u8>>>, Box<dyn Error>> {
            [
                path.to_path_buf(),
                db_sidecar_path(path, "wal"),
                db_sidecar_path(path, "shm"),
                db_sidecar_path(path, "journal"),
            ]
            .into_iter()
            .map(|candidate| match fs::read(candidate) {
                Ok(bytes) => Ok(Some(bytes)),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(error.into()),
            })
            .collect()
        };
        let durable_state = |path: &Path| -> Result<
            (
                Option<CanonicalProjectRoot>,
                Option<ProjectInstanceId>,
                Option<IndexPublication>,
            ),
            Box<dyn Error>,
        > {
            let store = AtlasStore::open_read_only(path)?;
            Ok((
                store.project_root_identity()?,
                store.project_instance_id()?,
                store.index_publication()?,
            ))
        };

        drop(AtlasStore::open_read_only(&sibling_database)?);
        let before_sidecars = sidecar_bytes(&sibling_database)?;
        let before_state = durable_state(&sibling_database)?;
        let Err(CliError::ProjectMismatch(_)) =
            open_fresh_atlas_store_for_project(&sibling_database, &selected_root, None)
        else {
            return Err(io::Error::other("case-sensitive sibling was admitted").into());
        };
        let after_sidecars = sidecar_bytes(&sibling_database)?;
        let after_state = durable_state(&sibling_database)?;
        require_eq(
            &after_sidecars,
            &before_sidecars,
            "case-sensitive sibling sidecar state",
        )?;
        require_eq(
            &after_state,
            &before_state,
            "case-sensitive sibling durable state",
        )?;
        Ok(())
    }

    #[test]
    fn registered_embedded_hosts_admit_native_symbol_work() {
        for capability in projectatlas_core::language::language_documentation_rows()
            .iter()
            .filter(|capability| capability.embedded_language.is_some())
        {
            assert!(
                is_symbol_candidate("selected.host", Some(capability.id)),
                "{}",
                capability.id
            );
        }
        for path in [
            "page.html",
            "page.htm",
            "page.HTML",
            "View.vue",
            "View.svelte",
        ] {
            assert!(is_symbol_candidate(path, None), "{path}");
            assert!(
                !is_symbol_candidate(path, Some("toon")),
                "explicit language overrides host extension"
            );
        }
        assert!(!is_symbol_candidate("page.css", Some("css")));
        assert!(!is_symbol_candidate("page.xml", Some("xml")));
    }

    #[test]
    fn supplied_language_controls_symbol_candidate_owner() {
        for path in ["Cargo.toml", "src/App.vue", "scripts/Get-Atlas.ps1"] {
            assert!(!is_symbol_candidate(path, Some("toon")), "{path}");
        }
        assert!(is_symbol_candidate("data/report.toon", Some("rust")));
        assert!(is_symbol_candidate(
            "data/report.toon",
            Some("cargo-manifest")
        ));
        assert!(is_symbol_candidate("data/report.toon", Some("vue")));
        assert!(is_symbol_candidate("data/report.toon", Some("powershell")));
        assert!(!is_symbol_candidate("data/report.toon", Some("toon")));
    }

    #[test]
    fn optional_catalog_symbol_work_requires_effective_admission() {
        assert!(is_symbol_candidate("scripts/report.awk", Some("awk")));
        assert!(!is_symbol_candidate_for_admission(
            "scripts/report.awk",
            Some("awk"),
            false,
        ));
        assert!(is_symbol_candidate_for_admission(
            "scripts/report.awk",
            Some("awk"),
            true,
        ));
        assert!(is_symbol_candidate_for_admission(
            "src/lib.rs",
            Some("rust"),
            false,
        ));
    }

    #[test]
    fn missing_language_preserves_specialized_symbol_candidate_inference() {
        for path in [
            "Cargo.toml",
            "Cargo.lock",
            "src/App.vue",
            "src/App.VUE",
            "scripts/Get-Atlas.ps1",
            "scripts/Atlas.psm1",
            "scripts/Atlas.psd1",
        ] {
            assert!(is_symbol_candidate(path, None), "{path}");
        }
        assert!(!is_symbol_candidate("data/report.toon", None));
    }

    #[test]
    fn rejected_database_location_does_not_create_or_change_database() -> Result<(), Box<dyn Error>>
    {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("repository");
        fs::create_dir_all(&root)?;

        for uncertain in [false, true] {
            let database_parent = temp
                .path()
                .join(if uncertain {
                    "uncertain"
                } else {
                    "unsupported"
                })
                .join("nested");
            let database = database_parent.join("projectatlas.db");
            let rejected_path = database.clone();
            let result = open_atlas_store_for_project_with_location_validator(
                &database,
                &root,
                move |_path| {
                    if uncertain {
                        Err(projectatlas_db::DbError::DatabaseFilesystemUncertain {
                            path: rejected_path,
                            mount_point: None,
                            filesystem_type: None,
                            reason: "injected filesystem uncertainty".to_string(),
                        })
                    } else {
                        Err(projectatlas_db::DbError::DatabaseFilesystemUnsupported {
                            path: rejected_path,
                            mount_point: None,
                            filesystem_type: Some("nfs".to_string()),
                        })
                    }
                },
            );
            let rejected = matches!(
                result,
                Err(CliError::Db(
                    projectatlas_db::DbError::DatabaseFilesystemUnsupported { .. }
                        | projectatlas_db::DbError::DatabaseFilesystemUncertain { .. }
                ))
            );
            require_eq(&rejected, &true, "typed location rejection")?;
            require_eq(
                &database_parent.exists(),
                &false,
                "rejected database parent absence",
            )?;
            require_eq(&database.exists(), &false, "rejected database absence")?;

            let existing_database = temp.path().join(if uncertain {
                "uncertain-existing.db"
            } else {
                "unsupported-existing.db"
            });
            let original_bytes = b"existing database bytes stay untouched";
            fs::write(&existing_database, original_bytes)?;
            let rejected_path = existing_database.clone();
            let existing_result = open_atlas_store_for_project_with_location_validator(
                &existing_database,
                &root,
                move |_path| {
                    if uncertain {
                        Err(projectatlas_db::DbError::DatabaseFilesystemUncertain {
                            path: rejected_path,
                            mount_point: None,
                            filesystem_type: None,
                            reason: "injected filesystem uncertainty".to_string(),
                        })
                    } else {
                        Err(projectatlas_db::DbError::DatabaseFilesystemUnsupported {
                            path: rejected_path,
                            mount_point: None,
                            filesystem_type: Some("nfs".to_string()),
                        })
                    }
                },
            );
            require_eq(
                &matches!(
                    existing_result,
                    Err(CliError::Db(
                        projectatlas_db::DbError::DatabaseFilesystemUnsupported { .. }
                            | projectatlas_db::DbError::DatabaseFilesystemUncertain { .. }
                    ))
                ),
                &true,
                "typed existing location rejection",
            )?;
            require_eq(
                &fs::read(&existing_database)?,
                &original_bytes.to_vec(),
                "rejected existing database bytes",
            )?;
        }
        Ok(())
    }

    #[test]
    fn automatic_budget_survives_staging_and_refuses_late_publication() -> Result<(), Box<dyn Error>>
    {
        let temp = tempfile::tempdir()?;
        fs::write(temp.path().join("lib.rs"), "pub fn first() {}\n")?;
        let plan = ScanRuntimePlan::for_path(None, temp.path(), None)?;
        let options = SymbolBuildOptions::new(1_024, Some(1), None);
        let mut store = AtlasStore::in_memory()?;
        store.set_project_root(&plan.root)?;
        let control = index_work_control(&options);
        let initial =
            stage_full_index_publication(&store, &plan, &options, false, false, &control)?;
        require_eq(
            &initial.automatic_timeout,
            &MAX_INDEX_WORK_TIMEOUT,
            "unknown initial fallback",
        )?;
        publish_index_batch(&mut store, initial, &plan.scan_options, &control)?;
        let publication = store.index_publication()?;
        let identity = store.captured_project_binding()?;
        let mut batch =
            stage_full_index_publication(&store, &plan, &options, true, false, &control)?;
        require_eq(
            &(batch.automatic_timeout < MAX_INDEX_WORK_TIMEOUT),
            &true,
            "known full-work selection",
        )?;
        let unknown_prior =
            stage_full_index_publication(&store, &plan, &options, false, false, &control)?;
        require_eq(
            &unknown_prior.automatic_timeout,
            &MAX_INDEX_WORK_TIMEOUT,
            "replacement without prior work evidence retains fallback",
        )?;
        fs::remove_file(temp.path().join("lib.rs"))?;
        let removed = stage_full_index_publication(&store, &plan, &options, true, false, &control)?;
        require_eq(
            &removed.automatic_timeout,
            &MAX_INDEX_WORK_TIMEOUT,
            "shrinking replacement retains deletion headroom",
        )?;
        fs::write(temp.path().join("lib.rs"), "pub fn first() {}\n")?;
        let explicit = SymbolBuildOptions::new(1_024, Some(1), Some(1_800));
        let explicit_batch =
            stage_full_index_publication(&store, &plan, &explicit, false, false, &control)?;
        require_eq(
            &explicit_batch.automatic_timeout,
            &MAX_INDEX_WORK_TIMEOUT,
            "explicit ceiling bypasses estimation",
        )?;
        // Inject exhaustion after preparation; publication must retain the selected bound.
        batch.automatic_timeout = Duration::ZERO;
        require_eq(
            &matches!(
                publish_index_batch(&mut store, batch, &plan.scan_options, &control),
                Err(CliError::IndexWork(
                    IndexWorkFailure::DeadlineExceeded { .. }
                ))
            ),
            &true,
            "staged deadline still protects publication",
        )?;
        require_eq(
            &store.index_publication()?,
            &publication,
            "publication preserved on deadline",
        )?;
        require_eq(
            &store.captured_project_binding()?,
            &identity,
            "identity preserved on deadline",
        )?;
        run_scan_pipeline_controlled(&mut store, &plan, &options, &control)?;
        require_eq(
            &store.load_symbols(Some("lib.rs"), None, 10)?.len(),
            &1,
            "adequate retry succeeds",
        )?;
        Ok(())
    }

    #[test]
    fn operation_deadline_preserves_default_ceiling_and_fail_closed_bounds() {
        for (timeout_seconds, expected) in [
            (None, MAX_INDEX_WORK_TIMEOUT),
            (Some(0), Duration::ZERO),
            (Some(1), Duration::from_secs(1)),
            (
                Some(MAX_INDEX_WORK_TIMEOUT.as_secs() + 1),
                MAX_INDEX_WORK_TIMEOUT,
            ),
            (Some(u64::MAX), Duration::ZERO),
        ] {
            let options = SymbolBuildOptions::new(1_024, Some(1), timeout_seconds);
            let control = index_work_control(&options);
            assert_eq!(
                control
                    .deadline()
                    .map(|deadline| deadline.duration_since(control.started_at())),
                Some(expected)
            );
        }
    }

    #[test]
    fn oversized_source_delta_retains_exact_counts_without_partial_refresh_paths()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let mut delta = SourceDelta::default();
        for index in 0..=MAX_INCREMENTAL_CHANGED_PATHS {
            delta.record(
                Some(&Node {
                    path: format!("file_{index:08}.rs"),
                    kind: NodeKind::File,
                    parent_path: None,
                    extension: None,
                    language: None,
                    size_bytes: Some(1),
                    mtime_ns: None,
                    content_hash: None,
                }),
                None,
            );
        }
        require_eq(
            &delta.paths.len(),
            &MAX_INCREMENTAL_CHANGED_PATHS,
            "bounded retained paths",
        )?;
        let plan = delta
            .finish(temp.path())
            .ok_or_else(|| io::Error::other("oversized change set disappeared"))?;
        require_eq(
            &plan.report.changed,
            &(MAX_INCREMENTAL_CHANGED_PATHS + 1),
            "complete change count",
        )?;
        require_eq(
            &plan.report.added,
            &plan.report.changed,
            "complete addition count",
        )?;
        require_eq(
            &plan.report.sample_paths.len(),
            &INDEX_FRESHNESS_SAMPLE_LIMIT,
            "bounded ordered sample",
        )?;
        require_eq(
            &plan.paths_complete,
            &false,
            "incomplete path retention is explicit",
        )?;
        require_eq(
            &plan.requires_full_scan,
            &true,
            "complete discovery selected",
        )?;
        require_eq(
            &plan.paths.is_empty(),
            &true,
            "partial delta cannot be used for publication",
        )?;
        Ok(())
    }

    #[test]
    fn normal_read_refresh_delta_enforces_path_and_byte_budgets() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let node = |path: String, size_bytes: u64| Node {
            path,
            kind: NodeKind::File,
            parent_path: None,
            extension: Some(".rs".to_string()),
            language: Some("rust".to_string()),
            size_bytes: Some(size_bytes),
            mtime_ns: Some(1),
            content_hash: Some("current-content".to_string()),
        };
        let path_bounded_nodes = (0..=NORMAL_READ_REFRESH_MAX_PATHS)
            .map(|index| node(format!("src/file_{index}.rs"), 1))
            .collect::<Vec<_>>();
        let path_delta = source_node_delta(temp.path(), &path_bounded_nodes, &[])
            .ok_or_else(|| io::Error::other("path-bounded freshness delta was missing"))?;
        require_eq(
            &path_delta.report.scope,
            &IndexRefreshScope::Full,
            "path-bounded refresh scope",
        )?;
        require_eq(
            &path_delta.report.changed,
            &(NORMAL_READ_REFRESH_MAX_PATHS + 1),
            "path-bounded change count",
        )?;
        require_eq(
            &path_delta.report.sample_paths.len(),
            &INDEX_FRESHNESS_SAMPLE_LIMIT,
            "bounded freshness sample",
        )?;

        let byte_bounded_nodes = vec![node(
            "src/large.rs".to_string(),
            NORMAL_READ_REFRESH_MAX_BYTES + 1,
        )];
        let byte_delta = source_node_delta(temp.path(), &byte_bounded_nodes, &[])
            .ok_or_else(|| io::Error::other("byte-bounded freshness delta was missing"))?;
        require_eq(
            &byte_delta.report.scope,
            &IndexRefreshScope::Full,
            "byte-bounded refresh scope",
        )?;
        Ok(())
    }

    #[test]
    fn controlled_freshness_plan_uses_the_callers_cancellation() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("repo");
        fs::create_dir(&root)?;
        fs::write(root.join("lib.rs"), "pub fn indexed() {}\n")?;
        let db_path = root.join(".projectatlas").join("projectatlas.db");
        let plan = ScanRuntimePlan::for_path(None, &root, None)?;
        let symbol_options = SymbolBuildOptions::new(1_024, Some(1), None);
        let mut store = open_atlas_store_for_project(&db_path, &plan.root)?;
        run_scan_pipeline(&mut store, &plan, &symbol_options)?;
        drop(store);

        let invalid_config = root.join("invalid-config.toml");
        fs::write(&invalid_config, "[invalid")?;
        let control = IndexWorkControl::new(IndexCancellation::new(), None);
        control.cancel();
        let result = open_fresh_atlas_store_for_project_controlled(
            &db_path,
            &root,
            Some(&invalid_config),
            &control,
        );
        if !matches!(
            result,
            Err(CliError::IndexWork(IndexWorkFailure::Cancelled {
                stage: IndexWorkStage::Publication,
            }))
        ) {
            return Err(io::Error::other(
                "controlled freshness parsed policy outside the caller cancellation boundary",
            )
            .into());
        }
        Ok(())
    }

    #[test]
    fn bound_observer_refuses_replaced_writer() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("repo");
        fs::create_dir(&root)?;
        let file = root.join("lib.rs");
        let before = "pub fn before() {}\n";
        fs::write(&file, before)?;
        let db = root.join(".projectatlas/projectatlas.db");
        let plan = ScanRuntimePlan::for_path(None, &root, None)?;
        let mut initial = open_atlas_store_for_project(&db, &plan.root)?;
        run_scan_pipeline(
            &mut initial,
            &plan,
            &SymbolBuildOptions::new(MAX_SYMBOL_FILE_BYTES, None, None),
        )?;
        let generation = initial.repository_graph_generation()?;
        drop(initial);
        fs::write(&file, "pub fn after() {}\n")?;
        let observed = SourceObservationRegistry::default();
        let checks = std::cell::Cell::new(0);
        // Model retirement between assessment and opening the writer.
        let result = observed.with_bound_read(
            &db,
            &plan.root,
            None,
            &standalone_index_work_control(),
            BoundRepair {
                verify: &|store| {
                    checks.set(checks.get() + 1);
                    if store.is_read_only() {
                        Ok(())
                    } else {
                        Err(CliError::InvalidInput("retired".into()))
                    }
                },
                commit: &|commit| commit(),
            },
            |_, _| Ok(()),
        );
        if !matches!(result,Err(CliError::InvalidInput(ref message)) if message=="retired")
            || checks.get() != 2
        {
            return Err(io::Error::other("writer skipped the final route check").into());
        }
        let late = observed.with_bound_read(
            &db,
            &plan.root,
            None,
            &standalone_index_work_control(),
            BoundRepair {
                verify: &|_| Ok(()),
                commit: &|_| Err(CliError::InvalidInput("late retirement".into())),
            },
            |_, _| Ok(()),
        );
        if !matches!(late,Err(CliError::InvalidInput(ref message)) if message=="late retirement") {
            return Err(io::Error::other("staged batch skipped registration exclusion").into());
        }
        let unchanged = open_atlas_store_read_only_for_project(&db, &plan.root)?;
        require_eq(
            &unchanged.repository_graph_generation()?,
            &generation,
            "refused writer generation",
        )?;
        require_eq(
            &unchanged.load_file_text("lib.rs")?.map(|t| t.content),
            &Some(before.to_string()),
            "refused writer content",
        )?;
        drop(unchanged);
        let refreshed = observed.with_bound_read(
            &db,
            &plan.root,
            None,
            &standalone_index_work_control(),
            BoundRepair {
                verify: &|_| Ok(()),
                commit: &|commit| commit(),
            },
            |store, _| Ok(store.repository_graph_generation()?),
        )?;
        if refreshed.value == generation {
            return Err(io::Error::other("admitted writer did not repair changed source").into());
        }
        Ok(())
    }

    #[test]
    fn automatic_read_refresh_returns_typed_state_when_writer_is_unavailable()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("repo");
        fs::create_dir(&root)?;
        let source_path = root.join("lib.rs");
        let indexed_source = "pub fn indexed() {}\n";
        let current_source = "pub fn current() {}\n";
        fs::write(&source_path, indexed_source)?;
        let db_path = root.join(".projectatlas").join("projectatlas.db");
        let plan = ScanRuntimePlan::for_path(None, &root, None)?;
        let symbol_options = SymbolBuildOptions::new(1_024, Some(1), None);
        let mut initial_store = open_atlas_store_for_project(&db_path, &plan.root)?;
        run_scan_pipeline(&mut initial_store, &plan, &symbol_options)?;
        let initial_generation = initial_store
            .index_publication()?
            .ok_or_else(|| io::Error::other("initial publication missing"))?
            .generation;
        drop(initial_store);

        fs::write(&source_path, current_source)?;
        let mut blocking_writer = open_atlas_store_for_project(&db_path, &plan.root)?;
        let publication =
            blocking_writer.begin_index_publication(&plan.publication_contract_fingerprint())?;
        let refresh = open_fresh_atlas_store_for_project(&db_path, &plan.root, None);
        let Err(CliError::RefreshRequired(report)) = refresh else {
            return Err(io::Error::other(
                "contended automatic refresh did not return typed refresh_required",
            )
            .into());
        };
        require_eq(
            &report.scope,
            &IndexRefreshScope::Incremental,
            "contended automatic refresh scope",
        )?;
        require_eq(
            &report.reason,
            &IndexRefreshReason::SourceChanged,
            "contended automatic refresh reason",
        )?;

        let last_valid = open_atlas_store_read_only_for_project(&db_path, &plan.root)?;
        require_eq(
            &last_valid
                .index_publication()?
                .ok_or_else(|| io::Error::other("last-valid publication missing"))?
                .generation,
            &initial_generation,
            "last-valid generation during contention",
        )?;
        require_eq(
            &last_valid
                .load_file_text("lib.rs")?
                .ok_or_else(|| io::Error::other("last-valid source text missing"))?
                .content,
            &indexed_source.to_string(),
            "last-valid source during contention",
        )?;
        drop(last_valid);
        drop(publication);

        let repaired = open_fresh_atlas_store_for_project(&db_path, &plan.root, None)?;
        require_eq(
            &repaired
                .index_publication()?
                .ok_or_else(|| io::Error::other("repaired publication missing"))?
                .generation,
            &initial_generation
                .checked_next()
                .ok_or_else(|| io::Error::other("test generation overflow"))?,
            "repaired generation after contention",
        )?;
        require_eq(
            &repaired
                .load_file_text("lib.rs")?
                .ok_or_else(|| io::Error::other("repaired source text missing"))?
                .content,
            &current_source.to_string(),
            "current source after contention",
        )?;
        Ok(())
    }

    #[test]
    fn fallback_retains_actual_source_provenance() -> Result<(), Box<dyn Error>> {
        for (language, content, parser) in [
            ("rust", "fn recovered() {}", ParserKind::TreeSitter),
            ("rust", "def recovered(): pass", ParserKind::Fallback),
            (
                "php",
                "<?php function recovered() {}",
                ParserKind::TreeSitter,
            ),
            ("php", "<?php\ndef recovered(): pass", ParserKind::Fallback),
        ] {
            let job = SymbolParseJob {
                path: format!("src/recovered.{language}"),
                native_path: PathBuf::new(),
                expected_content_hash: String::new(),
                language: Some(language.to_string()),
                fallback_summary: None,
                purpose_needs_suggestion: false,
            };
            let SymbolParseOutcome::Parsed(parsed) = parse_admitted_symbol_job(
                &job,
                content,
                None,
                &SymbolBuildOptions::new(1_024, Some(1), None),
                &standalone_index_work_control(),
            ) else {
                return Err(io::Error::other("source provenance fixture did not parse").into());
            };
            require_eq(&parsed.graph.parser, &parser, "observed fact parser")?;
            require_eq(&parsed.source_parser, &parser, "observed source parser")?;
            require_eq(
                &parsed
                    .graph
                    .symbols
                    .iter()
                    .any(|symbol| symbol.name == "recovered"),
                &true,
                "recovered declaration",
            )?;
        }
        Ok(())
    }

    #[test]
    fn partial_php_facts_keep_tree_sitter_source_provenance() -> Result<(), Box<dyn Error>> {
        let content = "<?php function run(): void { $callable(); helper(); }";
        let job = SymbolParseJob {
            path: "src/dynamic.php".to_string(),
            native_path: PathBuf::new(),
            expected_content_hash: String::new(),
            language: Some("php".to_string()),
            fallback_summary: None,
            purpose_needs_suggestion: false,
        };
        let SymbolParseOutcome::Parsed(parsed) = parse_admitted_symbol_job(
            &job,
            content,
            None,
            &SymbolBuildOptions::new(1_024, Some(1), None),
            &standalone_index_work_control(),
        ) else {
            return Err(io::Error::other("partial PHP fixture did not parse").into());
        };
        require_eq(
            &parsed.graph.parser,
            &ParserKind::Fallback,
            "partial PHP fact parser",
        )?;
        require_eq(
            &parsed.source_parser,
            &ParserKind::TreeSitter,
            "partial PHP source parser",
        )?;
        require_eq(
            &parsed
                .graph
                .symbols
                .iter()
                .any(|symbol| symbol.name == "run"),
            &true,
            "partial PHP recovered symbol",
        )?;
        require_eq(
            &parsed.graph.relations.iter().any(|relation| {
                relation.kind == RelationKind::Calls && relation.target_name == "helper"
            }),
            &true,
            "partial PHP known call",
        )?;
        require_eq(
            &parsed.graph.relations.iter().all(|relation| {
                relation.kind != RelationKind::Calls || relation.target_name != "$callable"
            }),
            &true,
            "partial PHP dynamic call abstention",
        )?;
        Ok(())
    }

    #[test]
    fn staged_plain_text_preserves_parser_bytes_and_avoids_a_second_read()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let options = SymbolBuildOptions::new(4_096, Some(1), None);
        let control = standalone_index_work_control();
        for (path, language, content) in [
            (
                "lib.rs",
                "rust",
                "\u{feff}// Comment\r\npub fn entry() { helper(); }\r\nfn helper() {}\r\n",
            ),
            (
                "guide.md",
                "markdown",
                "\u{feff}# Guide\r\n\r\n[Library](lib.rs)\r\n",
            ),
        ] {
            let native_path = temp.path().join(path);
            fs::write(&native_path, content)?;
            let hash = blake3::hash(content.as_bytes()).to_hex().to_string();
            let node = Node {
                path: path.to_string(),
                kind: NodeKind::File,
                parent_path: None,
                extension: None,
                language: Some(language.to_string()),
                size_bytes: Some(content.len() as u64),
                mtime_ns: None,
                content_hash: Some(hash.clone()),
            };
            let rows =
                indexed_file_texts_for_nodes(temp.path(), &[node], TextIndexOptions::new(4_096))?;
            let text = rows
                .first()
                .and_then(|row| row.text.as_ref())
                .ok_or_else(|| io::Error::other("verified staged text missing"))?;
            require_eq(
                &text.content.as_str(),
                &content,
                "raw BOM and CRLF bytes preserved",
            )?;
            let job = SymbolParseJob {
                path: path.to_string(),
                native_path: native_path.clone(),
                expected_content_hash: hash,
                language: Some(language.to_string()),
                fallback_summary: None,
                purpose_needs_suggestion: false,
            };
            let SymbolParseOutcome::Parsed(expected) =
                parse_symbol_job_controlled(&job, &options, &control)
            else {
                return Err(io::Error::other("original source did not parse").into());
            };
            fs::remove_file(&native_path)?;
            let SymbolParseOutcome::Parsed(actual) = parse_symbol_job_with_staged_text_controlled(
                &job,
                &options,
                &control,
                Some((text, None)),
            ) else {
                return Err(
                    io::Error::other("verified text was reopened instead of borrowed").into(),
                );
            };
            require_eq(
                &serde_json::to_value(&actual.graph)?,
                &serde_json::to_value(&expected.graph)?,
                "borrowed and independently read parser facts",
            )?;
            require_eq(
                &actual.summary,
                &expected.summary,
                "borrowed source summary",
            )?;
            require_eq(
                &actual.source_parser,
                &expected.source_parser,
                "borrowed parser provenance",
            )?;
            let smaller = SymbolBuildOptions::new((content.len() - 1) as u64, Some(1), None);
            require_eq(
                &matches!(
                    parse_symbol_job_with_staged_text_controlled(
                        &job,
                        &smaller,
                        &control,
                        Some((text, None))
                    ),
                    SymbolParseOutcome::Io { .. }
                ),
                &true,
                "different parser byte cap uses bounded read",
            )?;
            let mut mismatched = text.clone();
            mismatched.content_hash = Some("different".to_string());
            require_eq(
                &matches!(
                    parse_symbol_job_with_staged_text_controlled(
                        &job,
                        &options,
                        &control,
                        Some((&mismatched, None))
                    ),
                    SymbolParseOutcome::Io { .. }
                ),
                &true,
                "unmatched source hash uses independent read",
            )?;
            let mut document = job;
            document.path = "document.pdf".to_string();
            document.language = Some("pdf".to_string());
            mismatched.path = document.path.clone();
            mismatched.content_hash = Some(document.expected_content_hash.clone());
            require_eq(
                &matches!(
                    parse_symbol_job_with_staged_text_controlled(
                        &document,
                        &options,
                        &control,
                        Some((&mismatched, None))
                    ),
                    SymbolParseOutcome::Io { .. }
                ),
                &true,
                "extracted document text never replaces source bytes",
            )?;
        }
        Ok(())
    }

    #[test]
    fn derived_source_readers_reject_bytes_outside_staged_hash() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("lib.rs");
        let staged_source = "fn first() {}\n";
        let changed_source = "fn other() {}\n";
        fs::write(&path, staged_source)?;
        let expected_content_hash = blake3::hash(staged_source.as_bytes()).to_hex().to_string();
        let node = Node {
            path: "lib.rs".to_string(),
            kind: NodeKind::File,
            parent_path: None,
            extension: Some(".rs".to_string()),
            language: Some("rust".to_string()),
            size_bytes: Some(staged_source.len() as u64),
            mtime_ns: Some(1),
            content_hash: Some(expected_content_hash.clone()),
        };
        fs::write(&path, changed_source)?;

        let text_result = indexed_file_texts_for_nodes(
            temp.path(),
            std::slice::from_ref(&node),
            TextIndexOptions::new(1_024),
        );
        let Err(CliError::RefreshRequired(details)) = text_result else {
            return Err(io::Error::other("text derivation accepted changed source bytes").into());
        };
        require_eq(
            &details.reason,
            &IndexRefreshReason::SourceChanged,
            "text source-change reason",
        )?;
        require_eq(
            &details.sample_paths,
            &vec!["lib.rs".to_string()],
            "text source-change paths",
        )?;

        let symbol_outcome = parse_symbol_job(
            &SymbolParseJob {
                path: node.path,
                native_path: path,
                expected_content_hash,
                language: node.language,
                fallback_summary: None,
                purpose_needs_suggestion: false,
            },
            &SymbolBuildOptions::new(1_024, Some(1), None),
            Instant::now(),
        );
        if !matches!(
            symbol_outcome,
            SymbolParseOutcome::SourceChanged { path } if path == "lib.rs"
        ) {
            return Err(io::Error::other("symbol derivation accepted changed source bytes").into());
        }

        let bounded_path = temp.path().join("bounded.txt");
        fs::write(&bounded_path, "four")?;
        let bounded_node = Node {
            path: "bounded.txt".to_string(),
            kind: NodeKind::File,
            parent_path: None,
            extension: Some(".txt".to_string()),
            language: Some("text".to_string()),
            size_bytes: Some(4),
            mtime_ns: Some(1),
            content_hash: Some(blake3::hash(b"four").to_hex().to_string()),
        };
        let bounded_control = standalone_index_work_control();
        let bounded_result = indexed_file_texts_for_nodes_with_limit(
            temp.path(),
            &[bounded_node],
            TextIndexOptions::new(1_024),
            3,
            &bounded_control,
        );
        if !matches!(
            bounded_result,
            Err(CliError::IndexWork(
                IndexWorkFailure::ResourceLimitExceeded {
                    stage: IndexWorkStage::TextIndex,
                    resource: IndexWorkResource::TextBytes,
                    limit: 3,
                    observed: 4,
                }
            ))
        ) {
            return Err(io::Error::other("text staging accepted bytes beyond its limit").into());
        }

        let bounded_symbol = parse_symbol_job(
            &SymbolParseJob {
                path: "bounded.txt".to_string(),
                native_path: bounded_path,
                expected_content_hash: blake3::hash(b"four").to_hex().to_string(),
                language: Some("text".to_string()),
                fallback_summary: None,
                purpose_needs_suggestion: false,
            },
            &SymbolBuildOptions::new(3, Some(1), None),
            Instant::now(),
        );
        if !matches!(
            bounded_symbol,
            SymbolParseOutcome::IndexWork(IndexWorkFailure::ResourceLimitExceeded {
                stage: IndexWorkStage::SymbolParsing,
                resource: IndexWorkResource::SourceBytes,
                limit: 3,
                observed: 4,
            })
        ) {
            return Err(io::Error::other("symbol read accepted bytes beyond its limit").into());
        }
        Ok(())
    }

    #[test]
    fn parser_workers_reuse_structural_summaries_without_touching_approved_purpose()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("package.json");
        let content =
            r#"{"name":"demo","scripts":{"test":"vitest"},"dependencies":{"react":"1.0.0"}}"#;
        fs::write(&path, content)?;
        let node = Node {
            path: "package.json".to_string(),
            kind: NodeKind::File,
            parent_path: None,
            extension: Some(".json".to_string()),
            language: Some("json".to_string()),
            size_bytes: Some(content.len() as u64),
            mtime_ns: Some(1),
            content_hash: Some(blake3::hash(content.as_bytes()).to_hex().to_string()),
        };
        let mut store = AtlasStore::in_memory()?;
        store.replace_scan(std::slice::from_ref(&node))?;
        store.set_purpose(
            "package.json",
            "Own the JavaScript package manifest.",
            PurposeSource::Agent,
        )?;
        let text = refresh_text_index_for_nodes_with_rows(
            &mut store,
            temp.path(),
            std::slice::from_ref(&node),
            TextIndexOptions::new(1_024),
        )?;
        let SymbolParseOutcome::Parsed(parsed) = parse_symbol_job(
            &SymbolParseJob {
                path: node.path.clone(),
                native_path: path,
                expected_content_hash: node
                    .content_hash
                    .clone()
                    .ok_or_else(|| io::Error::other("fixture hash missing"))?,
                language: node.language.clone(),
                fallback_summary: None,
                purpose_needs_suggestion: false,
            },
            &SymbolBuildOptions::new(1_024, Some(1), None),
            Instant::now(),
        ) else {
            return Err(io::Error::other("package manifest did not parse").into());
        };
        require_eq(
            &parsed.summary_is_structural,
            &true,
            "parser-owned structural summary",
        )?;
        require_eq(
            &parsed.summary.as_str(),
            &"package manifest for demo with scripts test and 1 dependencies.",
            "structural content summary",
        )?;
        require_eq(
            &parsed.purpose_suggestion.is_none(),
            &true,
            "approved-purpose suggestion suppression",
        )?;
        let retained_bytes = symbol_parse_output_bytes(&parsed);
        let mut symbols = SymbolBuildStage {
            report: empty_symbol_build_report(),
            changes: vec![SymbolProjectionChange::Parsed(parsed)],
            retained_bytes,
            identity_admission: graph_projection::GraphIdentityAdmission::default(),
        };
        let protected_purpose_paths = HashSet::from(["package.json".to_string()]);
        let control = standalone_index_work_control();
        let structural = stage_structural_summaries_for_nodes_controlled(
            &store,
            std::slice::from_ref(&node),
            &text.rows,
            Some(&symbols),
            &protected_purpose_paths,
            1,
            &control,
        )?;
        require_eq(
            &structural.report.summarized,
            &1,
            "structural summary report",
        )?;
        require_eq(
            &structural.report.purpose_suggestions,
            &0,
            "structural purpose-suggestion report",
        )?;
        require_eq(
            &structural.changes.is_empty(),
            &true,
            "duplicate structural mutations",
        )?;

        apply_symbol_build_stage(&mut store, &mut symbols, &control)?;
        apply_structural_summary_stage(&mut store, &structural, &control)?;
        let indexed = store
            .load_node_by_path("package.json")?
            .ok_or_else(|| io::Error::other("indexed package manifest missing"))?;
        require_eq(
            &indexed.summary.as_deref(),
            &Some("package manifest for demo with scripts test and 1 dependencies."),
            "persisted structural content summary",
        )?;
        require_eq(
            &indexed.purpose.purpose.as_deref(),
            &Some("Own the JavaScript package manifest."),
            "approved purpose text",
        )?;
        require_eq(
            &indexed.purpose.status,
            &PurposeStatus::Approved,
            "approved purpose status",
        )?;
        Ok(())
    }

    #[test]
    fn symbol_build_clamps_file_bytes_and_bounds_all_published_output() -> Result<(), Box<dyn Error>>
    {
        let temp = tempfile::tempdir()?;
        fs::write(
            temp.path().join("lib.rs"),
            "pub fn first() { second(); }\nfn second() {}\n",
        )?;
        let nodes = scan_repo(temp.path(), &ScanOptions::default())?;
        let mut store = AtlasStore::in_memory()?;
        store.replace_scan(&nodes)?;
        let options = SymbolBuildOptions::new(u64::MAX, Some(INDEX_WORKER_SAFE_CEILING), None);
        require_eq(
            &options.max_bytes,
            &MAX_SYMBOL_FILE_BYTES,
            "effective CLI/MCP symbol file limit",
        )?;
        let control = standalone_index_work_control();
        for resource in [
            IndexWorkResource::SymbolRows,
            IndexWorkResource::RelationRows,
            IndexWorkResource::OutputBytes,
        ] {
            if !matches!(
                checked_symbol_publication_usage(1, 1, 1, resource),
                Err(CliError::IndexWork(
                    IndexWorkFailure::ResourceLimitExceeded { observed: 2, .. }
                ))
            ) {
                return Err(io::Error::other(format!(
                    "symbol publication did not accumulate {resource}"
                ))
                .into());
            }
        }
        let cases = [
            (
                SymbolPublicationLimits {
                    symbol_rows: 0,
                    relation_rows: u64::MAX,
                    output_bytes: u64::MAX,
                },
                IndexWorkResource::SymbolRows,
            ),
            (
                SymbolPublicationLimits {
                    symbol_rows: u64::MAX,
                    relation_rows: 0,
                    output_bytes: u64::MAX,
                },
                IndexWorkResource::RelationRows,
            ),
            (
                SymbolPublicationLimits {
                    symbol_rows: u64::MAX,
                    relation_rows: u64::MAX,
                    output_bytes: 0,
                },
                IndexWorkResource::OutputBytes,
            ),
        ];
        for (limits, expected_resource) in cases {
            let result = build_symbols_for_paths_with_limits(
                &mut store,
                temp.path(),
                &options,
                None,
                None,
                &control,
                limits,
            );
            if !matches!(
                result,
                Err(CliError::IndexWork(IndexWorkFailure::ResourceLimitExceeded {
                    stage: IndexWorkStage::SymbolParsing,
                    resource,
                    ..
                })) if resource == expected_resource
            ) {
                return Err(io::Error::other(format!(
                    "symbol publication did not enforce {expected_resource}"
                ))
                .into());
            }
            require_eq(
                &store.symbol_count_for_path("lib.rs")?,
                &0,
                "no over-limit symbol output persisted",
            )?;
        }

        let mut oversized_node = nodes
            .iter()
            .find(|node| node.path == "lib.rs")
            .cloned()
            .ok_or_else(|| io::Error::other("oversized symbol fixture node missing"))?;
        oversized_node.size_bytes = Some(4);
        let clear_bytes = oversized_node.path.len() as u64
            + oversized_node.language.as_ref().map_or(0, String::len) as u64;
        let clear_options = SymbolBuildOptions::new(3, Some(1), None);
        let clear_limits = SymbolPublicationLimits {
            symbol_rows: u64::MAX,
            relation_rows: u64::MAX,
            output_bytes: clear_bytes.saturating_sub(1),
        };
        let clear_result = stage_symbols_for_nodes_with_limits(
            &store,
            temp.path(),
            #[cfg(feature = "optional-parser-supervisor")]
            &OptionalParserPackProjectSelection::Inactive,
            std::slice::from_ref(&oversized_node),
            &clear_options,
            None,
            None,
            &[],
            &HashSet::new(),
            &control,
            clear_limits,
        );
        if !matches!(
            clear_result,
            Err(CliError::IndexWork(IndexWorkFailure::ResourceLimitExceeded {
                stage: IndexWorkStage::SymbolParsing,
                resource: IndexWorkResource::OutputBytes,
                limit,
                observed,
            })) if limit == clear_bytes.saturating_sub(1) && observed == clear_bytes
        ) {
            return Err(
                io::Error::other("symbol clear output bypassed its retained-byte limit").into(),
            );
        }
        let clear_stage = stage_symbols_for_nodes_with_limits(
            &store,
            temp.path(),
            #[cfg(feature = "optional-parser-supervisor")]
            &OptionalParserPackProjectSelection::Inactive,
            std::slice::from_ref(&oversized_node),
            &clear_options,
            None,
            None,
            &[],
            &HashSet::new(),
            &control,
            SymbolPublicationLimits {
                output_bytes: clear_bytes,
                ..SymbolPublicationLimits::STANDARD
            },
        )?;
        require_eq(
            &clear_stage.retained_bytes,
            &clear_bytes,
            "retained symbol clear bytes",
        )?;
        if !matches!(
            clear_stage.changes.as_slice(),
            [SymbolProjectionChange::Clear { path, language }]
                if path == "lib.rs" && language.as_deref() == Some("rust")
        ) {
            return Err(
                io::Error::other("oversized symbol output did not retain one clear").into(),
            );
        }

        let report = build_symbols_for_paths_with_limits(
            &mut store,
            temp.path(),
            &options,
            None,
            None,
            &control,
            SymbolPublicationLimits::STANDARD,
        )?;
        require_eq(&report.parsed, &1, "compatible bounded symbol build")?;
        require_eq(&report.max_workers, &1, "single-job symbol worker count")?;
        if report.symbols == 0 || report.relations == 0 {
            return Err(io::Error::other("bounded symbol build omitted parser output").into());
        }
        Ok(())
    }

    #[test]
    fn markdown_parse_budget_counts_enclosing_heading_identity() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("guide.md");
        let content = "# Guide\n\n[target](target.md)\n";
        fs::write(&path, content)?;
        let SymbolParseOutcome::Parsed(mut parsed) = parse_symbol_job(
            &SymbolParseJob {
                path: "guide.md".to_string(),
                native_path: path,
                expected_content_hash: blake3::hash(content.as_bytes()).to_hex().to_string(),
                language: Some("markdown".to_string()),
                fallback_summary: None,
                purpose_needs_suggestion: false,
            },
            &SymbolBuildOptions::new(1_024, Some(1), None),
            Instant::now(),
        ) else {
            return Err(io::Error::other("Markdown fixture did not parse").into());
        };
        let enclosing_heading_bytes = parsed
            .markdown_facts
            .as_ref()
            .ok_or_else(|| io::Error::other("Markdown facts missing"))?
            .link_candidates
            .iter()
            .map(|candidate| candidate.enclosing_heading.as_ref().map_or(0, String::len) as u64)
            .sum::<u64>();
        let retained_with_heading_owners = symbol_parse_output_bytes(&parsed);
        for candidate in &mut parsed
            .markdown_facts
            .as_mut()
            .ok_or_else(|| io::Error::other("Markdown facts missing"))?
            .link_candidates
        {
            candidate.enclosing_heading = None;
        }
        require_eq(
            &retained_with_heading_owners.saturating_sub(symbol_parse_output_bytes(&parsed)),
            &enclosing_heading_bytes,
            "parser output enclosing-heading bytes",
        )?;
        Ok(())
    }

    #[test]
    fn purpose_import_skips_non_utf8_source_headers_but_keeps_authored_inputs_strict()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let config_path = init_config_path(temp.path(), None);
        init_project_with_config(temp.path(), Some(&config_path))?;
        let config = load_atlas_config(Some(&config_path))?;
        fs::write(
            temp.path().join("binary.txt"),
            b"// Purpose: Must not be imported from binary source.\n\xff",
        )?;
        let plan = ScanRuntimePlan::for_path(None, temp.path(), None)?;
        let nodes = scan_repo(&plan.root, &plan.scan_options)?;
        if !nodes.iter().any(|node| node.path == "binary.txt") {
            return Err(io::Error::other("binary source fixture was not scanned").into());
        }
        let snapshot =
            plan.purpose_import_snapshot_controlled(&nodes, &standalone_index_work_control())?;
        if snapshot
            .records
            .iter()
            .any(|record| record.path == "binary.txt")
        {
            return Err(io::Error::other("non-UTF-8 source header imported a purpose").into());
        }

        fs::write(&config.map_path, [0xff])?;
        let strict =
            plan.purpose_import_snapshot_controlled(&nodes, &standalone_index_work_control());
        if !matches!(
            strict,
            Err(CliError::InvalidInput(message))
                if message.contains("purpose input is not valid UTF-8")
        ) {
            return Err(
                io::Error::other("non-UTF-8 authored purpose input was not rejected").into(),
            );
        }
        Ok(())
    }

    #[test]
    fn purpose_import_inputs_observe_cancellation_limits_and_rollback() -> Result<(), Box<dyn Error>>
    {
        struct CancelAfterFirstRead {
            bytes: io::Cursor<Vec<u8>>,
            cancellation: IndexCancellation,
            reads: usize,
        }

        impl Read for CancelAfterFirstRead {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                let read = self.bytes.read(buffer)?;
                self.reads += 1;
                if self.reads == 1 {
                    self.cancellation.cancel();
                }
                Ok(read)
            }
        }

        let temp = tempfile::tempdir()?;
        let config_path = init_config_path(temp.path(), None);
        init_project_with_config(temp.path(), Some(&config_path))?;
        let fixture_config = load_atlas_config(Some(&config_path))?;
        fs::write(temp.path().join("lib.rs"), "fn imported() {}\n")?;
        fs::write(
            &fixture_config.map_path,
            "folders[1]:\n  .,Controlled imported repository purpose\n",
        )?;
        let plan = ScanRuntimePlan::for_path(None, temp.path(), None)?;
        let nodes = scan_repo(&plan.root, &plan.scan_options)?;
        let symbol_options = SymbolBuildOptions::new(1_024, Some(1), None);
        let mut store = AtlasStore::in_memory()?;
        store.set_project_root(&plan.root)?;
        run_scan_pipeline(&mut store, &plan, &symbol_options)?;
        let publication_before = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("controlled import publication missing"))?;
        let root_before = store
            .load_node_by_path(".")?
            .ok_or_else(|| io::Error::other("controlled import root missing"))?;
        let text_before = store
            .load_file_text("lib.rs")?
            .ok_or_else(|| io::Error::other("controlled import text missing"))?;
        let symbol_count_before = store.symbol_count()?;
        let relation_count_before = store.symbol_relation_count()?;

        let config_bytes = fs::metadata(&config_path)?.len();
        let map_bytes = fs::metadata(&fixture_config.map_path)?.len();
        let nonsource_bytes = fs::metadata(&fixture_config.nonsource_files_path)?.len();
        let source_bytes = fs::metadata(temp.path().join("lib.rs"))?.len();
        let staged_input_bytes = config_bytes
            .saturating_add(map_bytes)
            .saturating_add(nonsource_bytes)
            .saturating_add(source_bytes);
        let complete_operation_bytes = config_bytes
            .saturating_add(staged_input_bytes)
            .saturating_add(config_bytes)
            .saturating_add(staged_input_bytes);
        let largest_complete_input = config_bytes.max(map_bytes).max(nonsource_bytes);
        let aggregate_limits = PurposeImportLimits {
            total_bytes: complete_operation_bytes,
            complete_file_bytes: largest_complete_input,
            header_bytes: source_bytes,
            records: 100,
        };
        let aggregate_control = standalone_index_work_control();
        let aggregate_plan = ScanRuntimePlan::for_path_controlled_with_limits(
            None,
            temp.path(),
            None,
            &aggregate_control,
            aggregate_limits,
        )?;
        let aggregate_nodes = scan_repo(&aggregate_plan.root, &aggregate_plan.scan_options)?;
        let aggregate_snapshot = aggregate_plan.purpose_import_snapshot_controlled_with_limits(
            &aggregate_nodes,
            &aggregate_control,
            aggregate_limits,
        )?;
        revalidate_index_publication_inputs_controlled_with_limits(
            &store,
            &aggregate_plan,
            Some(&aggregate_snapshot.fingerprint),
            &aggregate_control,
            aggregate_limits,
        )?;

        let cumulative_limit = complete_operation_bytes.saturating_sub(1);
        let cumulative_limits = PurposeImportLimits {
            total_bytes: cumulative_limit,
            ..aggregate_limits
        };
        let cumulative_control = standalone_index_work_control();
        let cumulative_plan = ScanRuntimePlan::for_path_controlled_with_limits(
            None,
            temp.path(),
            None,
            &cumulative_control,
            cumulative_limits,
        )?;
        let cumulative_nodes = scan_repo(&cumulative_plan.root, &cumulative_plan.scan_options)?;
        let cumulative_snapshot = cumulative_plan.purpose_import_snapshot_controlled_with_limits(
            &cumulative_nodes,
            &cumulative_control,
            cumulative_limits,
        )?;
        let cumulative_result = revalidate_index_publication_inputs_controlled_with_limits(
            &store,
            &cumulative_plan,
            Some(&cumulative_snapshot.fingerprint),
            &cumulative_control.with_timeout_ceiling(MAX_INDEX_WORK_TIMEOUT),
            cumulative_limits,
        );
        if !matches!(
            cumulative_result,
            Err(CliError::IndexWork(
                IndexWorkFailure::ResourceLimitExceeded {
                    stage: IndexWorkStage::Publication,
                    resource: IndexWorkResource::PurposeBytes,
                    limit,
                    observed,
                }
            )) if limit == cumulative_limit && observed > limit
        ) {
            return Err(io::Error::other(
                "plan, staging, and revalidation readers did not share one purpose-byte budget",
            )
            .into());
        }

        let control = standalone_index_work_control();
        let staged_snapshot = plan.purpose_import_snapshot_controlled(&nodes, &control)?;
        let small_limits = PurposeImportLimits {
            total_bytes: 64,
            complete_file_bytes: 64,
            header_bytes: 64,
            records: 100,
        };
        let initial_limit_control = standalone_index_work_control();
        let initial_limited = plan.purpose_import_snapshot_controlled_with_limits(
            &nodes,
            &initial_limit_control,
            small_limits,
        );
        if !matches!(
            initial_limited,
            Err(CliError::IndexWork(
                IndexWorkFailure::ResourceLimitExceeded {
                    stage: IndexWorkStage::Publication,
                    resource: IndexWorkResource::PurposeBytes,
                    limit: 64,
                    observed: 65,
                }
            ))
        ) {
            return Err(io::Error::other(
                "initial purpose snapshot exceeded limits without a typed failure",
            )
            .into());
        }
        let initial_cancel = IndexWorkControl::new(IndexCancellation::new(), None);
        initial_cancel.cancel();
        if !matches!(
            plan.purpose_import_snapshot_controlled(&nodes, &initial_cancel),
            Err(CliError::IndexWork(IndexWorkFailure::Cancelled {
                stage: IndexWorkStage::Publication,
            }))
        ) {
            return Err(io::Error::other(
                "initial purpose snapshot ignored operation cancellation",
            )
            .into());
        }

        let contract_fingerprint = plan.publication_contract_fingerprint();
        let mut publication = store.begin_index_publication(&contract_fingerprint)?;
        publication.set_project_root(&plan.root)?;
        publication.replace_scan(&nodes)?;
        publication.set_purpose(".", "Uncommitted purpose input", PurposeSource::Imported)?;
        let publication_limit_control = standalone_index_work_control();
        let limited = revalidate_index_publication_inputs_controlled_with_limits(
            &publication,
            &plan,
            Some(&staged_snapshot.fingerprint),
            &publication_limit_control,
            small_limits,
        );
        if !matches!(
            limited,
            Err(CliError::IndexWork(
                IndexWorkFailure::ResourceLimitExceeded {
                    stage: IndexWorkStage::Publication,
                    resource: IndexWorkResource::PurposeBytes,
                    limit: 64,
                    observed: 65,
                }
            ))
        ) {
            return Err(io::Error::other(
                "publication purpose inputs exceeded limits without a typed failure",
            )
            .into());
        }
        drop(publication);
        require_eq(
            &store.index_publication()?,
            &Some(publication_before.clone()),
            "publication after bounded purpose-input rollback",
        )?;
        require_eq(
            &store.load_node_by_path(".")?,
            &Some(root_before.clone()),
            "authored purpose after bounded input rollback",
        )?;
        require_eq(
            &store.load_file_text("lib.rs")?,
            &Some(text_before.clone()),
            "indexed text after bounded input rollback",
        )?;
        require_eq(
            &store.symbol_count()?,
            &symbol_count_before,
            "symbols after bounded input rollback",
        )?;
        require_eq(
            &store.symbol_relation_count()?,
            &relation_count_before,
            "relations after bounded input rollback",
        )?;

        let mut canceled_publication = store.begin_index_publication(&contract_fingerprint)?;
        canceled_publication.set_project_root(&plan.root)?;
        canceled_publication.replace_scan(&nodes)?;
        canceled_publication.set_purpose(
            ".",
            "Canceled uncommitted purpose input",
            PurposeSource::Imported,
        )?;
        let late_cancel = IndexWorkControl::new(IndexCancellation::new(), None);
        late_cancel.cancel();
        let canceled = revalidate_index_publication_inputs_controlled(
            &canceled_publication,
            &plan,
            Some(&staged_snapshot.fingerprint),
            &late_cancel,
        );
        if !matches!(
            canceled,
            Err(CliError::IndexWork(IndexWorkFailure::Cancelled {
                stage: IndexWorkStage::Publication,
            }))
        ) {
            return Err(io::Error::other(
                "late purpose-input revalidation ignored operation cancellation",
            )
            .into());
        }
        drop(canceled_publication);
        require_eq(
            &store.index_publication()?,
            &Some(publication_before),
            "publication after canceled purpose-input rollback",
        )?;
        require_eq(
            &store.load_node_by_path(".")?,
            &Some(root_before),
            "authored purpose after canceled input rollback",
        )?;
        require_eq(
            &store.load_file_text("lib.rs")?,
            &Some(text_before),
            "indexed text after canceled input rollback",
        )?;
        require_eq(
            &store.symbol_count()?,
            &symbol_count_before,
            "symbols after canceled input rollback",
        )?;
        require_eq(
            &store.symbol_relation_count()?,
            &relation_count_before,
            "relations after canceled input rollback",
        )?;

        let record_limited = plan.purpose_import_snapshot_controlled_with_limits(
            &nodes,
            &control,
            PurposeImportLimits {
                records: 0,
                ..PurposeImportLimits::default()
            },
        );
        if !matches!(
            record_limited,
            Err(CliError::IndexWork(
                IndexWorkFailure::ResourceLimitExceeded {
                    stage: IndexWorkStage::Publication,
                    resource: IndexWorkResource::PurposeRecords,
                    limit: 0,
                    observed,
                }
            )) if observed > 0
        ) {
            return Err(io::Error::other("purpose record limit was not enforced").into());
        }

        let cancellation = IndexCancellation::new();
        let cancel_control = IndexWorkControl::new(cancellation.clone(), None);
        let mut reader =
            PurposeInputReader::new(&plan, &cancel_control, PurposeImportLimits::default());
        let mut input = CancelAfterFirstRead {
            bytes: io::Cursor::new(vec![b'x'; CONTROLLED_SOURCE_READ_BUFFER_BYTES * 2]),
            cancellation,
            reads: 0,
        };
        let canceled = reader.read_bytes(
            Path::new("controlled-purpose-input"),
            &mut input,
            u64::try_from(CONTROLLED_SOURCE_READ_BUFFER_BYTES * 2).unwrap_or(u64::MAX),
            true,
        );
        if !matches!(
            canceled,
            Err(CliError::IndexWork(IndexWorkFailure::Cancelled {
                stage: IndexWorkStage::Publication,
            }))
        ) {
            return Err(io::Error::other(
                "purpose input did not observe cancellation between chunks",
            )
            .into());
        }
        Ok(())
    }

    #[test]
    fn publication_revalidation_rejects_source_policy_and_import_drift()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let config_dir = temp.path().join(".projectatlas");
        fs::create_dir_all(&config_dir)?;
        let source_path = temp.path().join("lib.rs");
        let staged_source = "fn first() {}\n";
        fs::write(&source_path, staged_source)?;
        let plan = ScanRuntimePlan::for_path(None, temp.path(), None)?;
        let symbol_options = SymbolBuildOptions::new(1_024, Some(1), None);
        let db_path = config_dir.join("projectatlas.db");
        let mut store = open_atlas_store_for_project(&db_path, &plan.root)?;
        run_scan_pipeline(&mut store, &plan, &symbol_options)?;
        let control = standalone_index_work_control();
        let generation_before_contention = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("initial publication missing"))?
            .generation;
        let contract_fingerprint = plan.publication_contract_fingerprint();
        store.probe_index_publication_writer()?;
        let contended_batch =
            stage_full_index_publication(&store, &plan, &symbol_options, true, false, &control)?;
        revalidate_staged_publication_inputs_controlled(
            &plan,
            contended_batch.nodes.expected_nodes(),
            None,
            &control,
        )?;
        let writer_blocker = rusqlite::Connection::open(&db_path)?;
        writer_blocker.execute_batch("BEGIN IMMEDIATE")?;
        let source_after_contention = "fn later() {}\n";
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel(1);
        let (publish_tx, publish_rx) = std::sync::mpsc::sync_channel(1);
        let (result_tx, result_rx) = std::sync::mpsc::sync_channel(1);
        let publication_options = plan.scan_options.clone();
        let publisher = std::thread::spawn(move || {
            if ready_tx.send(()).is_err() || publish_rx.recv().is_err() {
                return;
            }
            let publication_control = standalone_index_work_control();
            let result = publish_index_batch(
                &mut store,
                contended_batch,
                &publication_options,
                &publication_control,
            );
            drop(result_tx.send((store, result)));
        });
        ready_rx
            .recv_timeout(Duration::from_secs(1))
            .map_err(|source| {
                io::Error::other(format!("publisher did not become ready: {source}"))
            })?;
        fs::write(&source_path, source_after_contention)?;
        publish_tx
            .send(())
            .map_err(|source| io::Error::other(format!("publisher stopped early: {source}")))?;
        let timely_result = result_rx.recv_timeout(Duration::from_millis(500));
        writer_blocker.execute_batch("ROLLBACK")?;
        let (returned_store, contention_result) = match timely_result {
            Ok(result) => result,
            Err(source) => {
                publisher
                    .join()
                    .map_err(|_panic| io::Error::other("publication thread panicked"))?;
                return Err(io::Error::other(format!(
                    "publication waited for a contending writer instead of failing fast: {source}"
                ))
                .into());
            }
        };
        publisher
            .join()
            .map_err(|_panic| io::Error::other("publication thread panicked"))?;
        store = returned_store;
        let Err(CliError::Db(contention)) = contention_result else {
            return Err(io::Error::other(
                "publication waited through contention and accepted stale staged source",
            )
            .into());
        };
        if !contention.is_write_unavailable() {
            return Err(io::Error::other(
                "publication contention did not return typed write-unavailable state",
            )
            .into());
        }
        require_eq(
            &store
                .index_publication()?
                .ok_or_else(|| io::Error::other("publication missing after contention"))?
                .generation,
            &generation_before_contention,
            "publication generation after contention",
        )?;
        require_eq(
            &store
                .load_file_text("lib.rs")?
                .ok_or_else(|| io::Error::other("indexed text missing after contention"))?
                .content,
            &staged_source.to_string(),
            "indexed text after contention",
        )?;
        run_scan_pipeline(&mut store, &plan, &symbol_options)?;
        require_eq(
            &store
                .load_file_text("lib.rs")?
                .ok_or_else(|| io::Error::other("indexed text missing after retry"))?
                .content,
            &source_after_contention.to_string(),
            "restaged text after contention retry",
        )?;
        let initial_generation = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("retried publication missing"))?
            .generation;
        require_eq(
            &initial_generation,
            &generation_before_contention
                .checked_next()
                .ok_or_else(|| io::Error::other("test generation overflowed"))?,
            "single generation advance after contention retry",
        )?;
        let mut competing_store = open_atlas_store_for_project(&db_path, &plan.root)?;
        let competing_publication = competing_store
            .begin_index_projection_refresh_from(&contract_fingerprint, initial_generation)?;
        competing_publication.set_node_summary("lib.rs", "winning projection")?;
        let generation_conflict_batch =
            stage_full_index_publication(&store, &plan, &symbol_options, true, false, &control)?;
        competing_publication.complete()?;
        let winning_generation = initial_generation
            .checked_next()
            .ok_or_else(|| io::Error::other("test generation overflowed"))?;
        let conflict = publish_index_batch(
            &mut store,
            generation_conflict_batch,
            &plan.scan_options,
            &control,
        );
        if !matches!(
            conflict,
            Err(CliError::Db(
                projectatlas_db::DbError::PublicationBaseGenerationChanged {
                    expected,
                    found,
                }
            )) if expected == initial_generation && found == winning_generation
        ) {
            return Err(io::Error::other(
                "runtime publication did not reject a generation changed after preparation",
            )
            .into());
        }
        let winning_publication = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("winning publication missing"))?;
        require_eq(
            &winning_publication.generation,
            &winning_generation,
            "winning publication generation",
        )?;
        require_eq(
            &winning_publication.state,
            &projectatlas_db::IndexPublicationState::Complete,
            "winning publication state",
        )?;
        require_eq(
            &store
                .load_node_by_path("lib.rs")?
                .and_then(|node| node.summary),
            &Some("winning projection".to_string()),
            "winning publication summary",
        )?;
        let staged_source_batch =
            stage_full_index_publication(&store, &plan, &symbol_options, true, false, &control)?;

        fs::write(&source_path, "fn other() {}\n")?;
        let source_result = revalidate_staged_publication_inputs_controlled(
            &plan,
            staged_source_batch.nodes.expected_nodes(),
            None,
            &control,
        );
        let Err(CliError::RefreshRequired(details)) = source_result else {
            return Err(io::Error::other("publication accepted changed source state").into());
        };
        require_eq(
            &details.reason,
            &IndexRefreshReason::SourceChanged,
            "publication source-change reason",
        )?;
        require_eq(
            &details.sample_paths,
            &vec!["lib.rs".to_string()],
            "publication source-change paths",
        )?;

        fs::write(&source_path, staged_source)?;
        let staged_policy_batch =
            stage_full_index_publication(&store, &plan, &symbol_options, true, false, &control)?;
        let config_path = config_dir.join("config.toml");
        fs::write(
            &config_path,
            r#"[project]
root = "."
map_path = ".projectatlas/projectatlas.toon"
nonsource_files_path = ".projectatlas/projectatlas-nonsource-files.toon"

[scan]
source_extensions = [".rs"]
exclude_dir_names = [".git", ".projectatlas", "target"]
exclude_dir_suffixes = []
exclude_path_prefixes = []
non_source_path_prefixes = []
text_index_max_bytes = 7

[purpose]
default_style = "line-comment"
line_comment_prefixes = ["//"]

[purpose.styles_by_extension]
".rs" = "line-comment"
"#,
        )?;
        let policy_result = revalidate_staged_publication_inputs_controlled(
            &plan,
            staged_policy_batch.nodes.expected_nodes(),
            None,
            &control,
        );
        let Err(CliError::VerificationIncomplete(details)) = policy_result else {
            return Err(io::Error::other("publication accepted changed effective policy").into());
        };
        require_eq(
            &details.reason,
            &IndexVerificationReason::PublicationContractMismatch,
            "publication policy-change reason",
        )?;

        let configured_plan = ScanRuntimePlan::for_path(None, temp.path(), None)?;
        let request_limited_plan = ScanRuntimePlan::for_path(None, temp.path(), Some(1))?;
        require_eq(
            &configured_plan.text_options.max_bytes,
            &7,
            "configured text-index limit",
        )?;
        require_eq(
            &request_limited_plan.text_options.max_bytes,
            &1,
            "request-scoped text-index limit",
        )?;
        require_eq(
            &configured_plan.publication_contract_fingerprint(),
            &request_limited_plan.publication_contract_fingerprint(),
            "request limit excluded from publication contract",
        )?;
        let reloaded_request_plan = request_limited_plan.reload()?;
        require_eq(
            &reloaded_request_plan.text_options.max_bytes,
            &1,
            "request limit retained across operation reload",
        )?;
        require_eq(
            &request_limited_plan.publication_contract_fingerprint(),
            &reloaded_request_plan.publication_contract_fingerprint(),
            "reloaded operation publication contract",
        )?;

        let changed_config = fs::read_to_string(&config_path)?
            .replace("text_index_max_bytes = 7", "text_index_max_bytes = 8");
        fs::write(&config_path, changed_config)?;
        let configured_cap_changed_plan = ScanRuntimePlan::for_path(None, temp.path(), Some(1))?;
        if configured_plan.publication_contract_fingerprint()
            == configured_cap_changed_plan.publication_contract_fingerprint()
        {
            return Err(io::Error::other(
                "configured text-index limit did not change the publication contract",
            )
            .into());
        }

        let import_repo = temp.path().join("import-repo");
        let import_atlas_dir = import_repo.join(".projectatlas");
        fs::create_dir_all(&import_atlas_dir)?;
        fs::write(import_repo.join("lib.rs"), "fn imported() {}\n")?;
        let import_map_path = import_atlas_dir.join("projectatlas.toon");
        fs::write(
            &import_map_path,
            "folders[1]:\n  .,Original imported repository purpose\n",
        )?;
        let external_config_path = temp.path().join("external-config.toml");
        fs::write(
            &external_config_path,
            r#"[project]
root = "import-repo"
map_path = ".projectatlas/projectatlas.toon"
nonsource_files_path = ".projectatlas/projectatlas-nonsource-files.toon"
"#,
        )?;
        let import_plan =
            ScanRuntimePlan::for_path(Some(&external_config_path), &import_repo, Some(1))?;
        let mut import_store = open_atlas_store_for_project(
            &import_atlas_dir.join("projectatlas.db"),
            &import_plan.root,
        )?;
        run_scan_pipeline(&mut import_store, &import_plan, &symbol_options)?;
        verify_index_freshness(&import_store, &import_repo, Some(&external_config_path))?;
        let normal_import_plan =
            ScanRuntimePlan::for_path(Some(&external_config_path), &import_repo, None)?;
        run_symbol_build_pipeline(
            &mut import_store,
            &normal_import_plan,
            &symbol_options,
            None,
        )?;
        verify_index_publication(&import_store, &normal_import_plan)?;
        let publication_before = import_store
            .index_publication()?
            .ok_or_else(|| io::Error::other("initial imported publication missing"))?;
        let root_before = import_store
            .load_node_by_path(".")?
            .ok_or_else(|| io::Error::other("imported root node missing"))?;
        if root_before.purpose.purpose.as_deref() != Some("Original imported repository purpose") {
            return Err(io::Error::other("legacy purpose fixture was not imported").into());
        }

        let import_control = standalone_index_work_control();
        let staged_import_batch = stage_full_index_publication(
            &import_store,
            &import_plan,
            &symbol_options,
            true,
            true,
            &import_control,
        )?;
        let staged_purpose_import = staged_import_batch
            .purpose_import
            .as_ref()
            .ok_or_else(|| io::Error::other("staged purpose import missing"))?;
        if !staged_purpose_import
            .records
            .iter()
            .any(|record| record.summary == "Original imported repository purpose")
        {
            return Err(io::Error::other("legacy purpose fixture was not imported").into());
        }
        fs::write(
            &import_map_path,
            "folders[1]:\n  .,Changed imported repository purpose\n",
        )?;
        let import_result = revalidate_staged_publication_inputs_with_purpose_snapshot(
            &import_plan,
            staged_import_batch.nodes.expected_nodes(),
            Some(staged_purpose_import),
            &import_control,
        );
        let Err(CliError::VerificationIncomplete(details)) = import_result else {
            return Err(io::Error::other(
                "publication accepted changed legacy purpose import inputs",
            )
            .into());
        };
        require_eq(
            &details.reason,
            &IndexVerificationReason::PublicationContractMismatch,
            "publication import-change reason",
        )?;
        require_eq(
            &import_store.index_publication()?,
            &Some(publication_before),
            "publication after purpose-import rollback",
        )?;
        require_eq(
            &import_store.load_node_by_path(".")?,
            &Some(root_before),
            "authored purpose after purpose-import rollback",
        )?;
        Ok(())
    }

    #[test]
    fn projection_contract_revisions_force_full_projection_refresh() -> Result<(), Box<dyn Error>> {
        const PRE_MODULE_CALLBACK_DIGEST: &str =
            "487625adf2f9ec76f98034d4ef5667e707960b6b8afd280b213021cb64a0f10f";
        const PRE_BINDING_OWNERSHIP_DIGEST: &str =
            "70149049f404b00bd7d956adabda377be3509080bea68a8978eac3501fee0929";
        const PRE_OCCURRENCE_PROJECTION_DIGEST: &str =
            "8e0d5f3a34d88507e9d3c64857949a299bdbf516a1eca06adf0cbcd7ca7962a4";
        const STABLE_050_SEMANTIC_DIGEST: &str =
            "deba1bcef2b03869c211b5ba91036bb87e7cdd9c9ebb565ed447d6aea78ca535";
        const PRE_GENERATOR_DECLARATION_DIGEST: &str =
            "4542cd9a22a1df432d3a3d212f2ee5b6c52067411c3f54ca77221566a8f2ab7d";
        const PRE_SOURCE_CONTEXT_DIGEST: &str =
            "784435da80445735c78b112bebab6352f74c660d550399a9617dae87d2df0424";
        const PRE_CARGO_COHORT_DIGEST: &str =
            "77ce9ef63aa9da217f35e41d59470395e7be08d45f167c14b2477eb29309d2ca";
        const PRE_GO_CLAUSE_DIGEST: &str =
            "e0bc8aa6d30d159c0e1eae3b80773fb0f4031398608b01e1bba31b6b8d6cbd04";
        const PRE_COMPREHENSION_ORDER_DIGEST: &str =
            "9d16d41a80b1115f4d0706d7046f1be092fd2bd4a2abc41ba5d78749970d0eb6";
        const PRE_QUALIFIED_OWNER_DIGEST: &str =
            "d662ae01fce4a173b5b0e520a7cf0465d7b7184528b914afa24b9145c3efe8ed";
        const PRE_IDENTITY_NEIGHBOR_DIGEST: &str =
            "79d37888e9dff0e1ac37dfce6970a34b3ee8058b32dc0f973338153a20ac523b";
        const PRE_ACCESSOR_PARAMETER_DIGEST: &str =
            "4c7a58829b2910e38015f4576ad26e458a8192363e3024d732467db2355abac4";
        const PRE_MEMBER_OWNERSHIP_DIGEST: &str =
            "5627189a6bc0d67d2483073582b55ba3d9ea04c55ef3177462ce584361c7c355";
        const PRE_INSTANCE_FIELD_DIGEST: &str =
            "1b695fb9372249524c55c19c6969478f8a10b0414471de4eb8e467249c4baaf1";
        const PRE_REOPENED_CONTAINER_DIGEST: &str =
            "6a6912198f2cc054d76072375eb328f285f5c232710a6dc2d698169b3e7ef65a";
        const PRE_ARROW_CONTEXT_DIGEST: &str =
            "66cab1855f1689308cdc5bb858a63e8d3ed42e825b073d62cada7347383731a7";
        const PRE_FUNCTION_ENVIRONMENT_DIGEST: &str =
            "a1d3ff14480c0efd0dc36ab9abe78ea6ac9423b62ef2ce52b36996436e06b421";
        const PRE_RECOVERY_ADMISSION_DIGEST: &str =
            "7ebce4c0ac31d1a9bb12313ae7777133d6f7c3c712ec3a147a244b2cc0edf7de";
        const PRE_VAR_RESERVATION_DIGEST: &str =
            "a5fd0cc0717afd6c733563637f6f24ba86f08ec447422edc319f26d480f24267";
        const PRE_DIRECTIVE_BINDING_DIGEST: &str =
            "4f50804d1e3b708c7081f654b39287fbca88adaeb4dfbbbb60fb5c708404e626";
        let temp = tempfile::tempdir()?;
        let atlas_dir = temp.path().join(".projectatlas");
        fs::create_dir_all(&atlas_dir)?;
        fs::create_dir_all(temp.path().join("src"))?;
        fs::create_dir_all(temp.path().join("docs"))?;
        fs::write(
            temp.path().join("src/config.rs"),
            "pub fn load_timeout_millis() -> u64 { 250 }\n",
        )?;
        fs::write(
            temp.path().join("src/handler.rs"),
            "use crate::config;\npub fn health_response() { let _ = config::load_timeout_millis(); }\n",
        )?;
        fs::write(
            temp.path().join("src/router.rs"),
            "use crate::handler;\npub fn dispatch(path: &str) -> Option<()> { (path == \"/health\").then(handler::health_response) }\n",
        )?;
        fs::write(
            temp.path().join("docs/guide.md"),
            "# Configuration\n\nSee [the timeout source](../src/config.rs).\n",
        )?;

        let plan = ScanRuntimePlan::for_path(None, temp.path(), None)?;
        let symbol_options = SymbolBuildOptions::new(1_024, Some(1), None);
        let db_path = atlas_dir.join("projectatlas.db");
        let mut store = open_atlas_store_for_project(&db_path, &plan.root)?;
        run_scan_pipeline(&mut store, &plan, &symbol_options)?;
        let current_fingerprint = plan.publication_contract_fingerprint();
        let prior_declaration_order_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "27",
            &semantic_resolution_contract_digest(),
        );
        let prior_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "23",
            PRE_CARGO_COHORT_DIGEST,
        );
        let cargo_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "22",
            PRE_CARGO_COHORT_DIGEST,
        );
        let go_clause_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "21",
            PRE_GO_CLAUSE_DIGEST,
        );
        let comprehension_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "20",
            PRE_COMPREHENSION_ORDER_DIGEST,
        );
        let qualified_owner_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "19",
            PRE_QUALIFIED_OWNER_DIGEST,
        );
        let identity_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "18",
            PRE_IDENTITY_NEIGHBOR_DIGEST,
        );
        let accessor_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "17",
            PRE_ACCESSOR_PARAMETER_DIGEST,
        );
        let member_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "16",
            PRE_MEMBER_OWNERSHIP_DIGEST,
        );
        let instance_field_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "15",
            PRE_INSTANCE_FIELD_DIGEST,
        );
        let container_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "14",
            PRE_REOPENED_CONTAINER_DIGEST,
        );
        let arrow_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "13",
            PRE_ARROW_CONTEXT_DIGEST,
        );
        let source_context_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "12",
            PRE_SOURCE_CONTEXT_DIGEST,
        );
        let generator_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "11",
            PRE_GENERATOR_DECLARATION_DIGEST,
        );
        let function_environment_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "10",
            PRE_FUNCTION_ENVIRONMENT_DIGEST,
        );
        let recovery_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "9",
            PRE_RECOVERY_ADMISSION_DIGEST,
        );
        let var_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "8",
            PRE_VAR_RESERVATION_DIGEST,
        );
        let directive_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "7",
            PRE_DIRECTIVE_BINDING_DIGEST,
        );
        let deferred_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "6",
            PRE_OCCURRENCE_PROJECTION_DIGEST,
        );
        let occurrence_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "5",
            PRE_OCCURRENCE_PROJECTION_DIGEST,
        );
        let binding_projection_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "4",
            PRE_BINDING_OWNERSHIP_DIGEST,
        );
        let prior_semantic_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            INDEX_DERIVATION_CONTRACT_VERSION,
            PRE_MODULE_CALLBACK_DIGEST,
        );
        let binding_semantic_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            INDEX_DERIVATION_CONTRACT_VERSION,
            PRE_BINDING_OWNERSHIP_DIGEST,
        );
        let stable_fingerprint = index_derivation_fingerprint_for_contract(
            &plan.scan_options,
            text_index_options(plan.config.as_ref(), None),
            #[cfg(feature = "optional-parser-supervisor")]
            &plan.optional_parser_selection,
            "3",
            STABLE_050_SEMANTIC_DIGEST,
        );
        if prior_declaration_order_fingerprint == current_fingerprint
            || prior_projection_fingerprint == current_fingerprint
            || cargo_projection_fingerprint == current_fingerprint
            || go_clause_projection_fingerprint == current_fingerprint
            || comprehension_projection_fingerprint == current_fingerprint
            || qualified_owner_projection_fingerprint == current_fingerprint
            || identity_projection_fingerprint == current_fingerprint
            || accessor_projection_fingerprint == current_fingerprint
            || member_projection_fingerprint == current_fingerprint
            || instance_field_projection_fingerprint == current_fingerprint
            || container_projection_fingerprint == current_fingerprint
            || arrow_projection_fingerprint == current_fingerprint
            || source_context_projection_fingerprint == current_fingerprint
            || generator_projection_fingerprint == current_fingerprint
            || function_environment_projection_fingerprint == current_fingerprint
            || recovery_projection_fingerprint == current_fingerprint
            || var_projection_fingerprint == current_fingerprint
            || directive_projection_fingerprint == current_fingerprint
            || deferred_projection_fingerprint == current_fingerprint
            || occurrence_projection_fingerprint == current_fingerprint
            || binding_projection_fingerprint == current_fingerprint
            || prior_semantic_fingerprint == current_fingerprint
            || binding_semantic_fingerprint == current_fingerprint
            || stable_fingerprint == current_fingerprint
        {
            return Err(io::Error::other(
                "projection or semantic contract revision did not change the derivation fingerprint",
            )
            .into());
        }

        let prior_control = standalone_index_work_control();
        let mut prior_batch = stage_full_index_publication(
            &store,
            &plan,
            &symbol_options,
            true,
            false,
            &prior_control,
        )?;
        // Seed a preceding contract through the full native owner so raw and
        // canonical graph generations remain consistent with its publication.
        prior_batch.contract_fingerprint = prior_declaration_order_fingerprint;
        publish_index_batch(&mut store, prior_batch, &plan.scan_options, &prior_control)?;
        if publication_contract_matches(&store, &plan)? {
            return Err(io::Error::other(
                "prior semantic contract unexpectedly matched the current plan",
            )
            .into());
        }
        let Err(CliError::VerificationIncomplete(stale_contract)) =
            verify_index_publication(&store, &plan)
        else {
            return Err(io::Error::other(
                "stale document projection crossed the publication read boundary",
            )
            .into());
        };
        require_eq(
            &stale_contract.reason,
            &IndexVerificationReason::PublicationContractMismatch,
            "stale document projection read reason",
        )?;

        let stale_generation = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("stale publication missing"))?
            .generation;
        let control = standalone_index_work_control();
        let before_repair = store.index_publication()?;
        let before_identity = store.project_instance_id()?;
        let source_paths = vec![
            "src/config.rs".to_string(),
            "src/handler.rs".to_string(),
            "src/router.rs".to_string(),
        ];
        let before_graphs = store.load_symbol_graphs_for_paths(&source_paths)?;
        let call_query = RepositoryGraphRelationQuery::Family {
            relation: GraphRelationKind::Legacy(RelationKind::Calls),
        };
        let before_calls = store
            .repository_graph_relations(call_query.clone(), 100)?
            .rows;
        let repair =
            stage_full_index_publication(&store, &plan, &symbol_options, true, false, &control)?;
        // Cancel after complete repair staging, before the atomic publication owner.
        let cancelled = standalone_index_work_control();
        cancelled.cancel();
        if !matches!(
            publish_index_batch(&mut store, repair, &plan.scan_options, &cancelled),
            Err(CliError::IndexWork(IndexWorkFailure::Cancelled { .. }))
        ) {
            return Err(io::Error::other("cancelled contract repair was not refused").into());
        }
        require_eq(
            &store.index_publication()?,
            &before_repair,
            "cancelled repair publication",
        )?;
        require_eq(
            &store.project_instance_id()?,
            &before_identity,
            "cancelled repair identity",
        )?;
        require_eq(
            &store.load_symbol_graphs_for_paths(&source_paths)?,
            &before_graphs,
            "cancelled repair raw symbol graphs",
        )?;
        require_eq(
            &store.repository_graph_relations(call_query, 100)?.rows,
            &before_calls,
            "cancelled repair canonical calls",
        )?;
        refresh_index_controlled(&mut store, &plan, &symbol_options, &control)?;
        let refreshed = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("refreshed publication missing"))?;
        if refreshed.generation <= stale_generation
            || refreshed.contract_fingerprint.as_deref() != Some(current_fingerprint.as_str())
        {
            return Err(io::Error::other(
                "semantic contract mismatch did not force a current full publication",
            )
            .into());
        }
        let document_relations = store.repository_graph_relations(
            RepositoryGraphRelationQuery::Family {
                relation: GraphRelationKind::Extended(ExtendedRelationKind::Documents),
            },
            10,
        )?;
        let document_source_is_file = document_relations.rows.iter().any(|relation| {
            store
                .repository_graph_entity(relation.source())
                .ok()
                .flatten()
                .is_some_and(|source| {
                    matches!(
                        source.selector(),
                        EntitySelector::File { path } if path.as_str() == "docs/guide.md"
                    )
                })
        });
        if !document_source_is_file {
            return Err(io::Error::other(
                "full contract refresh did not republish the document file as source",
            )
            .into());
        }
        let graphs = store.load_symbol_graphs_for_paths(&["src/router.rs".to_string()])?;
        if !graphs
            .iter()
            .flat_map(|graph| &graph.relations)
            .any(|relation| {
                relation.kind == projectatlas_core::symbols::RelationKind::Calls
                    && relation.target_name == "handler::health_response"
            })
        {
            return Err(io::Error::other(
                "semantic refresh did not publish the comparison-then callback edge",
            )
            .into());
        }
        Ok(())
    }

    #[cfg(feature = "optional-parser-supervisor")]
    #[test]
    fn optional_parser_selection_changes_derivation_and_preserves_prior_generation_on_failure()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let atlas_dir = temp.path().join(".projectatlas");
        fs::create_dir_all(&atlas_dir)?;
        let source_path = temp.path().join("main.awk");
        fs::write(&source_path, "BEGIN { print \"atlas\" }\n")?;
        let inactive_plan = ScanRuntimePlan::for_path(None, temp.path(), Some(1_024))?;
        let symbol_options = SymbolBuildOptions::new(1_024, Some(1), None);
        let db_path = atlas_dir.join("projectatlas.db");
        let mut store = open_atlas_store_for_project(&db_path, &inactive_plan.root)?;
        run_scan_pipeline(&mut store, &inactive_plan, &symbol_options)?;
        if inactive_plan.scan_options.admit_optional_languages {
            return Err(io::Error::other(
                "inactive optional pack admitted catalog languages into the scan policy",
            )
            .into());
        }
        let inactive_optional = store
            .load_node_by_path("main.awk")?
            .ok_or_else(|| io::Error::other("inactive optional source node missing"))?;
        if inactive_optional.node.language.is_some() {
            return Err(io::Error::other(
                "inactive optional extension received a catalog language assignment",
            )
            .into());
        }
        let before = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("initial publication missing"))?;

        let selection_path = temp.path().join(repo_path_to_native(
            OPTIONAL_PARSER_PACK_SELECTION_POLICY_PATH,
        ));
        fs::write(
            &selection_path,
            serde_json::to_vec(&json!({
                "schema_version": 1,
                "pack_id": "broad-parser",
                "selected": {
                    "projectatlas_version": OPTIONAL_PARSER_PACK_PROJECTATLAS_VERSION,
                    "artifact": "a".repeat(64),
                }
            }))?,
        )?;
        let selected_plan = ScanRuntimePlan::for_path(None, temp.path(), Some(1_024))?;
        if !selected_plan.scan_options.admit_optional_languages {
            return Err(io::Error::other(
                "selected optional pack did not enable catalog language admission",
            )
            .into());
        }
        if inactive_plan.publication_contract_fingerprint()
            == selected_plan.publication_contract_fingerprint()
        {
            return Err(io::Error::other(
                "optional parser selection did not change the derivation contract",
            )
            .into());
        }
        if publication_contract_matches(&store, &selected_plan)? {
            return Err(io::Error::other(
                "selected optional artifact unexpectedly matched the inactive publication",
            )
            .into());
        }
        if !watch_path_requires_full_scan(temp.path(), &selection_path) {
            return Err(io::Error::other(
                "optional parser selection event did not require a full refresh",
            )
            .into());
        }

        let mut changes = WatchChangeSet::default();
        changes.paths.insert(source_path);
        let result =
            refresh_index_for_changes(&mut store, &selected_plan, &changes, &symbol_options);
        if !matches!(result, Err(CliError::ParserPack(_))) {
            return Err(io::Error::other(
                "missing selected artifact did not fail before publication",
            )
            .into());
        }
        require_eq(
            &store
                .index_publication()?
                .ok_or_else(|| io::Error::other("publication disappeared after failure"))?
                .generation,
            &before.generation,
            "generation after selected optional artifact failure",
        )?;

        fs::remove_file(selection_path)?;
        let disabled_plan = selected_plan.reload()?;
        if disabled_plan.scan_options.admit_optional_languages {
            return Err(io::Error::other(
                "disabled optional pack retained catalog language admission",
            )
            .into());
        }
        require_eq(
            &disabled_plan.publication_contract_fingerprint(),
            &inactive_plan.publication_contract_fingerprint(),
            "disabled optional parser derivation contract",
        )?;

        let stale_graph = SymbolGraph {
            path: "main.awk".to_string(),
            language: Some("awk".to_string()),
            parser: ParserKind::Fallback,
            symbols: Vec::new(),
            relations: Vec::new(),
        };
        let stale_metadata = SourceParseMetadata {
            path: stale_graph.path.clone(),
            language: stale_graph.language.clone(),
            parser: ParserKind::TreeSitter,
            symbol_count: 0,
            relation_count: 0,
        };
        store.replace_symbol_graph_with_metadata(&stale_graph, &stale_metadata)?;
        let selected_publication = store.begin_index_publication_from(
            &selected_plan.publication_contract_fingerprint(),
            before.generation,
        )?;
        selected_publication.complete()?;

        refresh_index(&mut store, &disabled_plan, &symbol_options)?;
        require_eq(
            &store.load_source_parse_metadata("main.awk")?,
            &None,
            "disabled optional parser metadata",
        )?;
        if !publication_contract_matches(&store, &disabled_plan)? {
            return Err(io::Error::other(
                "disabled optional parser refresh did not publish its derivation contract",
            )
            .into());
        }
        Ok(())
    }

    #[test]
    fn symbol_projection_refresh_republishes_normalized_graph_at_one_generation()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let atlas_dir = temp.path().join(".projectatlas");
        fs::create_dir_all(&atlas_dir)?;
        fs::write(
            temp.path().join("lib.rs"),
            "pub fn caller() { target(); }\npub fn target() {}\n",
        )?;
        let plan = ScanRuntimePlan::for_path(None, temp.path(), Some(1_024))?;
        let mut store =
            open_atlas_store_for_project(&atlas_dir.join("projectatlas.db"), &plan.root)?;
        refresh_index(
            &mut store,
            &plan,
            &SymbolBuildOptions::new(1_024, Some(1), None),
        )?;
        let before = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("initial publication missing"))?;
        let relation_query = RepositoryGraphRelationQuery::Family {
            relation: GraphRelationKind::Legacy(RelationKind::Calls),
        };
        require_eq(
            &store
                .repository_graph_relations(relation_query.clone(), 10)?
                .rows
                .len(),
            &1,
            "initial normalized call relation",
        )?;

        run_symbol_build_pipeline(
            &mut store,
            &plan,
            &SymbolBuildOptions::new(1, Some(1), None),
            None,
        )?;

        let after = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("symbol publication missing"))?;
        require_eq(
            &after.generation,
            &before
                .generation
                .checked_next()
                .ok_or_else(|| io::Error::other("publication generation overflowed"))?,
            "symbol and graph publication generation",
        )?;
        require_eq(
            &store
                .repository_graph_relations(relation_query, 10)?
                .rows
                .len(),
            &0,
            "cleared symbol relation projection",
        )?;
        let project = store
            .project_instance_id()?
            .ok_or_else(|| io::Error::other("project identity missing"))?;
        let path = RepositoryNodePath::new(Path::new("lib.rs"))?;
        let entities = store.repository_graph_entities_by_path(project, &path, 10)?;
        require_eq(
            &entities
                .rows
                .iter()
                .all(|entity| entity.generation() == after.generation),
            &true,
            "symbol refresh normalized graph generation",
        )?;
        Ok(())
    }

    #[test]
    fn unchanged_full_and_incremental_refreshes_do_not_advance_generation()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let atlas_dir = temp.path().join(".projectatlas");
        fs::create_dir_all(&atlas_dir)?;
        let source_path = temp.path().join("lib.rs");
        fs::write(&source_path, "fn stable() {}\n")?;
        let plan = ScanRuntimePlan::for_path(None, temp.path(), Some(1_024))?;
        let symbol_options = SymbolBuildOptions::new(1_024, Some(1), None);
        let mut store =
            open_atlas_store_for_project(&atlas_dir.join("projectatlas.db"), &plan.root)?;
        refresh_index(&mut store, &plan, &symbol_options)?;
        let normal_read_plan = ScanRuntimePlan::for_path(None, temp.path(), None)?;
        verify_index_publication(&store, &normal_read_plan)?;
        let before = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("initial publication missing"))?;
        let project = store
            .project_instance_id()?
            .ok_or_else(|| io::Error::other("project identity missing"))?;
        let abandoned_full_stage = atlas_dir.join("graph-stage-full-noop");
        fs::create_dir(&abandoned_full_stage)?;
        drop(AtlasStore::create_repository_graph_staging(
            &abandoned_full_stage.join("projectatlas.db"),
            &plan.root,
            project,
        )?);
        let full_report = refresh_index(&mut store, &plan, &symbol_options)?;
        let after_full = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("publication missing after full no-op refresh"))?;
        require_eq(
            &after_full.generation,
            &before.generation,
            "full no-op publication generation",
        )?;
        require_eq(
            &full_report.text_index.candidates,
            &0,
            "full no-op text candidates",
        )?;
        require_eq(
            &full_report.structural_summaries.candidates,
            &0,
            "full no-op summary candidates",
        )?;
        require_eq(
            &full_report.symbols.candidates,
            &0,
            "full no-op symbol candidates",
        )?;
        require_eq(
            &full_report.symbols.max_workers,
            &0,
            "full no-op symbol workers",
        )?;
        require_eq(
            &abandoned_full_stage.exists(),
            &false,
            "full no-op abandoned graph stage",
        )?;
        let abandoned_incremental_stage = atlas_dir.join("graph-stage-incremental-noop");
        fs::create_dir(&abandoned_incremental_stage)?;
        drop(AtlasStore::create_repository_graph_staging(
            &abandoned_incremental_stage.join("projectatlas.db"),
            &plan.root,
            project,
        )?);
        let mut changes = WatchChangeSet::default();
        changes.paths.insert(plan.root.join("lib.rs"));

        let report = refresh_index_for_changes(&mut store, &plan, &changes, &symbol_options)?;
        let after = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("publication missing after no-op refresh"))?;

        require_eq(
            &after.generation,
            &before.generation,
            "no-op publication generation",
        )?;
        require_eq(&report.text_index.candidates, &0, "no-op text candidates")?;
        require_eq(
            &report.structural_summaries.candidates,
            &0,
            "no-op summary candidates",
        )?;
        require_eq(&report.symbols.candidates, &0, "no-op symbol candidates")?;
        require_eq(&report.symbols.max_workers, &0, "no-op symbol workers")?;
        require_eq(
            &abandoned_incremental_stage.exists(),
            &false,
            "incremental no-op abandoned graph stage",
        )?;
        Ok(())
    }

    #[test]
    fn full_fallback_consumes_captured_discovery_and_rejects_later_changes()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        fs::write(temp.path().join("lib.rs"), "pub fn baseline() {}\n")?;
        let plan = ScanRuntimePlan::for_path(None, temp.path(), None)?;
        let options = SymbolBuildOptions::new(1_024, Some(1), None);
        let mut store = AtlasStore::in_memory()?;
        store.set_project_root(&plan.root)?;
        run_scan_pipeline(&mut store, &plan, &options)?;
        store.set_purpose(
            "lib.rs",
            "Expose the library entry point",
            PurposeSource::Agent,
        )?;
        let identity = store.project_instance_id()?;
        let publication = store.index_publication()?;
        fs::create_dir(temp.path().join("added"))?;
        fs::write(temp.path().join("added/first.rs"), "pub fn first() {}\n")?;
        let control = standalone_index_work_control();
        let assessment =
            detect_index_freshness_controlled(&store, &plan, ScanLimits::default(), &control)?;
        require_eq(
            &assessment
                .delta
                .as_ref()
                .is_some_and(|delta| delta.requires_full_scan),
            &true,
            "folder change selects full staging",
        )?;
        fs::write(temp.path().join("late.rs"), "pub fn late() {}\n")?;
        // A second discovery here would absorb this edit and wrongly accept the old assessment.
        require_eq(
            &matches!(
                refresh_index_from_assessment_controlled(
                    &mut store, &plan, &options, assessment, &control,
                ),
                Err(CliError::RefreshRequired(report))
                    if report.changed == 1 && report.sample_paths == ["late.rs"]
            ),
            &true,
            "captured full fallback refuses late source",
        )?;
        require_eq(
            &store.index_publication()?,
            &publication,
            "unchanged publication",
        )?;
        require_eq(
            &store.project_instance_id()?,
            &identity,
            "preserved identity",
        )?;
        require_eq(
            &store.load_symbols(Some("late.rs"), None, 10)?.is_empty(),
            &true,
            "late source not published",
        )?;
        let refreshed = refresh_index(&mut store, &plan, &options)?;
        require_eq(
            &refreshed.symbols.parsed,
            &2,
            "retry parses both added sources",
        )?;
        require_eq(
            &refreshed.symbols.unchanged,
            &1,
            "retry reuses baseline source",
        )?;
        require_eq(
            &store.load_symbols(Some("late.rs"), None, 10)?.len(),
            &1,
            "retry publishes late symbol",
        )?;
        require_eq(
            &store.project_instance_id()?,
            &identity,
            "preserved identity",
        )?;
        require_eq(
            &store
                .load_node_by_path("lib.rs")?
                .and_then(|node| node.purpose.purpose),
            &Some("Expose the library entry point".to_string()),
            "preserved purpose",
        )?;
        Ok(())
    }

    #[test]
    fn cold_refresh_applies_mixed_changes_and_preserves_same_metadata_edits()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let changed = root.join("lib.rs");
        fs::write(&changed, "pub fn alpha() {}\n")?;
        fs::write(root.join("stable.rs"), "pub fn stable() {}\n")?;
        fs::write(root.join("removed.rs"), "pub fn removed() {}\n")?;
        fs::write(root.join("moved.rs"), "pub fn moved() {}\n")?;
        let plan = ScanRuntimePlan::for_path(None, root, None)?;
        let options = SymbolBuildOptions::new(1_024, Some(1), None);
        let database = root.join(".projectatlas/projectatlas.db");
        let mut store = open_atlas_store_for_project(&database, root)?;
        run_scan_pipeline(&mut store, &plan, &options)?;
        store.set_purpose(
            "lib.rs",
            "Expose the library entry point",
            PurposeSource::Agent,
        )?;
        let generation = publication_base_generation(&store)?;
        let identity = store.project_instance_id()?;
        drop(store);

        let modified = fs::metadata(&changed)?.modified()?;
        fs::write(&changed, "pub fn omega() {}\n")?;
        fs::File::options()
            .write(true)
            .open(&changed)?
            .set_times(fs::FileTimes::new().set_modified(modified))?;
        fs::remove_file(root.join("removed.rs"))?;
        fs::rename(root.join("moved.rs"), root.join("renamed.rs"))?;
        fs::write(root.join("added.rs"), "pub fn added() {}\n")?;

        // A new store and operation have no in-process history of these edits.
        let mut store = open_atlas_store_for_project(&database, root)?;
        let report = refresh_index(&mut store, &plan, &options)?;
        require_eq(
            &report.symbols.parsed,
            &3,
            "only current changed files parsed",
        )?;
        require_eq(
            &report.text_index.candidates,
            &3,
            "only changed text staged",
        )?;
        require_eq(
            &store.project_instance_id()?,
            &identity,
            "native identity retained",
        )?;
        require_eq(
            &publication_base_generation(&store)?,
            &generation
                .checked_next()
                .ok_or_else(|| io::Error::other("generation overflow"))?,
            "one complete mixed-change publication",
        )?;
        let library = store
            .load_node_by_path("lib.rs")?
            .ok_or_else(|| io::Error::other("updated library missing"))?;
        require_eq(
            &library.purpose.purpose.as_deref(),
            &Some("Expose the library entry point"),
            "approved purpose retained",
        )?;
        require_eq(
            &store.load_file_text("lib.rs")?.map(|text| text.content),
            &Some("pub fn omega() {}\n".to_string()),
            "same-metadata edit indexed",
        )?;
        for path in ["removed.rs", "moved.rs"] {
            require_eq(
                &store.load_node_by_path(path)?.is_none(),
                &true,
                "removed source absent",
            )?;
            require_eq(
                &store.load_file_text(path)?.is_none(),
                &true,
                "removed text absent",
            )?;
        }
        require_eq(
            &store.load_node_by_path("stable.rs")?.is_some(),
            &true,
            "unrelated file retained",
        )?;
        verify_index_freshness(&store, root, None)?;
        Ok(())
    }

    #[test]
    fn source_assessment_rejects_policy_publication_between_capture_and_comparison()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        fs::write(root.join("lib.rs"), "pub fn stable() {}\n")?;
        let database = root.join(".projectatlas/projectatlas.db");
        let plan = ScanRuntimePlan::for_path(None, root, None)?;
        let options = SymbolBuildOptions::new(1_024, Some(1), None);
        let mut store = open_atlas_store_for_project(&database, root)?;
        run_scan_pipeline(&mut store, &plan, &options)?;
        let generation = verify_index_publication(&store, &plan)?;
        // A separate publisher changes only the derivation contract, leaving source identical.
        let mut competing = open_atlas_store_for_project(&database, root)?;
        competing
            .begin_index_publication_from("different-derivation-contract", generation)?
            .complete()?;
        let winning = competing.index_publication()?;
        let result = assess_source_against_publication(
            &store,
            &plan,
            ScanLimits::default(),
            &standalone_index_work_control(),
            generation,
            SourceVerificationWork::default(),
        );
        require_eq(
            &matches!(result, Err(CliError::Db(
            DbError::PublicationBaseGenerationChanged { expected, .. }
        )) if expected == generation),
            &true,
            "concurrent policy publication refused",
        )?;
        require_eq(
            &store.index_publication()?,
            &winning,
            "winning publication untouched",
        )?;
        let repaired = refresh_index(&mut store, &plan, &options)?;
        require_eq(
            &(repaired.text_index.candidates > 0),
            &true,
            "mismatched policy cannot be reported as no-op",
        )?;
        verify_index_publication(&store, &plan)?;
        Ok(())
    }

    #[test]
    fn captured_source_rejects_changed_identity_contract_and_generation()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        fs::write(root.join("lib.rs"), "pub fn initial() {}\n")?;
        let plan = ScanRuntimePlan::for_path(None, root, None)?;
        let options = SymbolBuildOptions::new(1_024, Some(1), None);
        let mut store =
            open_atlas_store_for_project(&root.join(".projectatlas/projectatlas.db"), root)?;
        run_scan_pipeline(&mut store, &plan, &options)?;
        let mut changes = WatchChangeSet::default();
        changes.paths.insert(root.join("lib.rs"));
        fs::write(root.join("lib.rs"), "pub fn updated() {}\n")?;
        let control = standalone_index_work_control();
        for mismatch in ["root", "project", "contract", "generation"] {
            let mut source =
                detect_index_freshness_controlled(&store, &plan, ScanLimits::default(), &control)?
                    .source;
            match mismatch {
                "root" => source.root = root.join("different"),
                "project" => {
                    let alternate = ProjectInstanceId::from_bytes([1; 16])?;
                    source.project_instance_id = if source.project_instance_id == alternate {
                        ProjectInstanceId::from_bytes([2; 16])?
                    } else {
                        alternate
                    };
                }
                "contract" => source.contract_fingerprint.push_str("-different"),
                "generation" => {
                    run_scan_pipeline(&mut store, &plan, &options)?;
                }
                _ => return Err(io::Error::other("unexpected mismatch fixture").into()),
            }
            let before = store.index_publication()?;
            let result = refresh_index_for_changes_from_source_controlled(
                &mut store,
                &plan,
                &changes,
                &options,
                Some(source),
                &control,
            );
            let refused = match mismatch {
                "project" => matches!(result, Err(CliError::InvalidInput(_))),
                "generation" => matches!(
                    result,
                    Err(CliError::Db(
                        DbError::PublicationBaseGenerationChanged { .. }
                    ))
                ),
                _ => matches!(result, Err(CliError::RefreshRequired(_))),
            };
            require_eq(&refused, &true, "captured source identity mismatch refused")?;
            require_eq(
                &store.index_publication()?,
                &before,
                "last publication retained",
            )?;
        }
        Ok(())
    }

    #[test]
    fn captured_source_rejects_late_unrelated_edit_without_publication()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        fs::write(root.join("lib.rs"), "pub fn initial() {}\n")?;
        fs::write(root.join("stable.rs"), "pub fn stable() {}\n")?;
        let plan = ScanRuntimePlan::for_path(None, root, None)?;
        let options = SymbolBuildOptions::new(1_024, Some(1), None);
        let mut store =
            open_atlas_store_for_project(&root.join(".projectatlas/projectatlas.db"), root)?;
        run_scan_pipeline(&mut store, &plan, &options)?;
        store.set_purpose(
            "lib.rs",
            "Expose reviewed library behavior",
            PurposeSource::Agent,
        )?;
        let before = store.index_publication()?;
        let identity = store.project_instance_id()?;
        let library = store.load_node_by_path("lib.rs")?;
        let text = store.load_file_text("lib.rs")?.map(|row| row.content);
        fs::write(root.join("lib.rs"), "pub fn updated() {}\n")?;
        let control = standalone_index_work_control();
        let source =
            detect_index_freshness_controlled(&store, &plan, ScanLimits::default(), &control)?
                .source;
        fs::write(
            root.join("stable.rs"),
            "pub fn changed_after_discovery() {}\n",
        )?;
        let mut changes = WatchChangeSet::default();
        changes.paths.insert(root.join("lib.rs"));
        let result = refresh_index_for_changes_from_source_controlled(
            &mut store,
            &plan,
            &changes,
            &options,
            Some(source),
            &control,
        );
        require_eq(
            &matches!(result, Err(CliError::RefreshRequired(_))),
            &true,
            "late unrelated edit refused",
        )?;
        require_eq(
            &store.index_publication()?,
            &before,
            "last generation retained",
        )?;
        require_eq(
            &store.project_instance_id()?,
            &identity,
            "identity retained",
        )?;
        require_eq(
            &store.load_node_by_path("lib.rs")?,
            &library,
            "source and purpose retained",
        )?;
        require_eq(
            &store.load_file_text("lib.rs")?.map(|row| row.content),
            &text,
            "last valid text retained",
        )?;
        let report = refresh_index(&mut store, &plan, &options)?;
        require_eq(&report.symbols.parsed, &2, "retry reconciles both edits")?;
        verify_index_freshness(&store, root, None)?;
        Ok(())
    }

    #[test]
    fn incremental_attempt_selects_full_before_running_reconciliation() -> Result<(), Box<dyn Error>>
    {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        fs::create_dir(root.join("removed"))?;
        fs::write(root.join("removed/child.rs"), "pub fn retained() {}\n")?;
        let plan = ScanRuntimePlan::for_path(None, root, None)?;
        let options = SymbolBuildOptions::new(1_024, Some(1), None);
        let mut store = AtlasStore::in_memory()?;
        store.set_project_root(&plan.root)?;
        run_scan_pipeline(&mut store, &plan, &options)?;
        let publication = store.index_publication()?;
        let control = index_work_control(&options);
        let full = WatchChangeSet {
            requires_full_scan: true,
            ..WatchChangeSet::default()
        };
        require_eq(
            &attempt_incremental_refresh_controlled(
                &mut store, &plan, &full, &options, None, &control,
            )?
            .is_none(),
            &true,
            "explicit full selection precedes full work",
        )?;
        let mut changed_contract = ScanRuntimePlan::for_path(None, root, None)?;
        changed_contract
            .scan_options
            .exclude_path_prefixes
            .push("different-contract".to_string());
        require_eq(
            &attempt_incremental_refresh_controlled(
                &mut store,
                &changed_contract,
                &WatchChangeSet::default(),
                &options,
                None,
                &control,
            )?
            .is_none(),
            &true,
            "contract mismatch selects full work",
        )?;
        fs::remove_dir_all(root.join("removed"))?;
        let changes = WatchChangeSet {
            paths: HashSet::from([root.join("removed")]),
            ..WatchChangeSet::default()
        };
        require_eq(
            &attempt_incremental_refresh_controlled(
                &mut store, &plan, &changes, &options, None, &control,
            )?
            .is_none(),
            &true,
            "deleted indexed folder selects full work",
        )?;
        require_eq(
            &store.index_publication()?,
            &publication,
            "selection has not attempted full publication",
        )?;
        require_eq(
            &store.load_file_text("removed/child.rs")?.is_some(),
            &true,
            "last-valid source retained before full execution",
        )?;
        Ok(())
    }

    #[test]
    fn oversized_watch_batch_reconciles_complete_state_in_one_publication()
    -> Result<(), Box<dyn Error>> {
        for documents_only in [false, true] {
            let temp = tempfile::tempdir()?;
            let root = temp.path();
            fs::write(root.join("lib.rs"), "pub fn previous() {}\n")?;
            fs::write(root.join("stable.rs"), "pub fn stable() {}\n")?;
            let plan = ScanRuntimePlan::for_path(None, root, None)?;
            let options = SymbolBuildOptions::new(1_024, Some(1), None);
            let mut store =
                open_atlas_store_for_project(&root.join(".projectatlas/projectatlas.db"), root)?;
            run_scan_pipeline(&mut store, &plan, &options)?;
            store.set_purpose(
                "lib.rs",
                "Expose the library entry point",
                PurposeSource::Agent,
            )?;
            let before = publication_base_generation(&store)?;
            let identity = store.project_instance_id()?;
            fs::write(root.join("lib.rs"), "pub fn updated() {}\n")?;
            fs::write(root.join("late.rs"), "pub fn late() {}\n")?;

            // Event overflow requires exact discovery, including a live addition
            // not present in the retained event set. None of these deleted paths
            // should be published, and the known source edit must not be lost.
            let mut changes = WatchChangeSet {
                requires_full_scan: false,
                document_paths: HashSet::new(),
                paths: (0..=MAX_INCREMENTAL_CHANGED_PATHS)
                    .map(|index| root.join(format!("deleted_{index}.rs")))
                    .chain(std::iter::once(root.join("lib.rs")))
                    .collect(),
            };
            if documents_only {
                changes.document_paths = std::mem::take(&mut changes.paths);
            }
            let cancelled = index_work_control(&options);
            cancelled.cancel();
            let expired = IndexWorkControl::new(IndexCancellation::new(), Some(Duration::ZERO));
            for (stopped, deadline) in [(cancelled, false), (expired, true)] {
                let result = refresh_index_for_changes_controlled(
                    &mut store, &plan, &changes, &options, &stopped,
                );
                let stopped_as_requested = if deadline {
                    matches!(
                        result,
                        Err(CliError::IndexWork(
                            IndexWorkFailure::DeadlineExceeded { .. }
                        ))
                    )
                } else {
                    matches!(
                        result,
                        Err(CliError::IndexWork(IndexWorkFailure::Cancelled { .. }))
                    )
                };
                require_eq(
                    &stopped_as_requested,
                    &true,
                    "oversized batch retains caller stop",
                )?;
                require_eq(
                    &publication_base_generation(&store)?,
                    &before,
                    "stopped oversized batch retains publication",
                )?;
            }
            let control = index_work_control(&options);
            let report = refresh_index_for_changes_controlled(
                &mut store, &plan, &changes, &options, &control,
            )?;
            require_eq(
                &report.text_index.candidates,
                &3,
                "full fallback covers every current file",
            )?;
            require_eq(&report.symbols.candidates, &3, "complete symbol inventory")?;
            require_eq(
                &report.symbols.parsed,
                &2,
                "changed and newly discovered sources parsed",
            )?;
            require_eq(
                &report.symbols.unchanged,
                &1,
                "unrelated valid parser facts reused",
            )?;
            require_eq(
                &store.overview()?.files,
                &3,
                "deleted event paths remain absent",
            )?;
            require_eq(
                &store.load_file_text("lib.rs")?.map(|text| text.content),
                &Some("pub fn updated() {}\n".to_string()),
                "retained edit published",
            )?;
            require_eq(
                &store.load_file_text("late.rs")?.is_some(),
                &true,
                "addition outside event set discovered",
            )?;
            require_eq(
                &publication_base_generation(&store)?,
                &before
                    .checked_next()
                    .ok_or_else(|| io::Error::other("generation overflow"))?,
                "fallback publishes exactly one complete generation",
            )?;
            require_eq(
                &store.project_instance_id()?,
                &identity,
                "fallback preserves identity",
            )?;
            require_eq(
                &store
                    .load_node_by_path("lib.rs")?
                    .and_then(|node| node.purpose.purpose),
                &Some("Expose the library entry point".to_string()),
                "fallback preserves approved purpose",
            )?;
            verify_index_freshness(&store, root, None)?;
        }
        Ok(())
    }

    #[test]
    fn full_refresh_preserves_document_changes_without_source_node_changes()
    -> Result<(), Box<dyn Error>> {
        #[derive(Clone, Copy)]
        enum RefreshRoute {
            SourceBatch,
            DocumentBatch,
            Full,
        }
        for route in [
            RefreshRoute::SourceBatch,
            RefreshRoute::DocumentBatch,
            RefreshRoute::Full,
        ] {
            let temp = tempfile::tempdir()?;
            let root = temp.path();
            run_git_fixture(StdCommand::new("git").arg("init").arg("--quiet").arg(root))?;
            let exclusions = root.join(".git/info/exclude");
            fs::write(&exclusions, "ghost.rs\n")?;
            fs::write(root.join("README.md"), "[target](ghost.rs)\n")?;
            fs::write(root.join("lib.rs"), "pub fn stable() {}\n")?;
            let plan = ScanRuntimePlan::for_path(None, root, Some(100_000))?;
            let options = SymbolBuildOptions::new(100_000, Some(1), None);
            let mut store =
                open_atlas_store_for_project(&root.join(".projectatlas/projectatlas.db"), root)?;
            run_scan_pipeline(&mut store, &plan, &options)?;
            store.set_purpose(
                "lib.rs",
                "Keep the reviewed library purpose",
                PurposeSource::Agent,
            )?;
            let identity = store.project_instance_id()?;
            let event_paths = (0..=MAX_INCREMENTAL_CHANGED_PATHS)
                .map(|index| plan.root.join(format!("absent-{index}.rs")))
                .collect();
            let changes = match route {
                RefreshRoute::DocumentBatch => WatchChangeSet {
                    document_paths: event_paths,
                    ..WatchChangeSet::default()
                },
                RefreshRoute::SourceBatch | RefreshRoute::Full => WatchChangeSet {
                    paths: event_paths,
                    ..WatchChangeSet::default()
                },
            };
            let refresh = |store: &mut AtlasStore, control: &IndexWorkControl| match route {
                RefreshRoute::SourceBatch | RefreshRoute::DocumentBatch => {
                    refresh_index_for_changes_controlled(store, &plan, &changes, &options, control)
                }
                RefreshRoute::Full => {
                    refresh_full_index_controlled(store, &plan, &options, true, control)
                }
            };
            let verify_transition =
                |store: &mut AtlasStore, expected| -> Result<(), Box<dyn Error>> {
                    let before = publication_base_generation(store)?;
                    let cancelled = index_work_control(&options);
                    cancelled.cancel();
                    require_eq(
                        &matches!(refresh(store, &cancelled), Err(CliError::IndexWork(_))),
                        &true,
                        "stopped document-only full refresh is refused",
                    )?;
                    require_eq(
                        &publication_base_generation(store)?,
                        &before,
                        "stopped generation",
                    )?;
                    let control = index_work_control(&options);
                    let report = refresh(store, &control)?;
                    let page = store.repository_unresolved_documents_page(None, 10, &control)?;
                    require_eq(&page.rows.len(), &1, "full refresh document count")?;
                    require_eq(
                        &page.rows[0].reason,
                        &expected,
                        "full refresh current document reason",
                    )?;
                    require_eq(
                        &report.symbols.parsed,
                        &0,
                        "document-only refresh reuses parses",
                    )?;
                    require_eq(
                        &publication_base_generation(store)?,
                        &before
                            .checked_next()
                            .ok_or_else(|| io::Error::other("generation overflow"))?,
                        "document-only full refresh publishes once",
                    )?;
                    require_eq(
                        &store.project_instance_id()?,
                        &identity,
                        "document refresh identity",
                    )?;
                    require_eq(
                        &store
                            .load_node_by_path("lib.rs")?
                            .and_then(|node| node.purpose.purpose),
                        &Some("Keep the reviewed library purpose".to_string()),
                        "document refresh approved purpose",
                    )?;
                    let publication = store.index_publication()?;
                    let unchanged = refresh(store, &control)?;
                    require_eq(
                        &unchanged.symbols.parsed,
                        &0,
                        "unchanged full refresh parse count",
                    )?;
                    require_eq(
                        &store.index_publication()?,
                        &publication,
                        "unchanged full refresh publication",
                    )?;
                    Ok(())
                };
            for (rules, expected) in [
                ("", DocumentTargetUnresolvedReason::Missing),
                ("ghost.rs\n", DocumentTargetUnresolvedReason::Ignored),
            ] {
                fs::write(&exclusions, rules)?;
                verify_transition(&mut store, expected)?;
            }
            let outside = tempfile::tempdir()?;
            let outside_target = outside.path().join("target.rs");
            fs::write(&outside_target, "pub fn outside() {}\n")?;
            let target = root.join("ghost.rs");
            if create_document_target_symlink(&outside_target, &target)? {
                verify_transition(&mut store, DocumentTargetUnresolvedReason::OutsideRoot)?;
                fs::remove_file(&target)?;
                verify_transition(&mut store, DocumentTargetUnresolvedReason::Ignored)?;
            }
            if matches!(route, RefreshRoute::Full) {
                let control = index_work_control(&options);
                let assessment = detect_index_freshness_controlled(
                    &store,
                    &plan,
                    ScanLimits::default(),
                    &control,
                )?;
                require_eq(
                    &assessment.source.document_projection_changed,
                    &false,
                    "captured unchanged document policy",
                )?;
                let batch =
                    stage_full_index_publication(&store, &plan, &options, true, false, &control)?;
                let publication = store.index_publication()?;
                let cancelled = index_work_control(&options);
                cancelled.cancel();
                let expired = IndexWorkControl::new(IndexCancellation::new(), Some(Duration::ZERO));
                for stopped in [cancelled, expired] {
                    let result = staged_full_refresh_is_unchanged(
                        &store,
                        &batch,
                        &plan.scan_options,
                        &stopped,
                    );
                    require_eq(
                        &matches!(
                            result,
                            Err(CliError::IndexWork(_) | CliError::Db(DbError::IndexWork(_)))
                        ),
                        &true,
                        &format!("document no-op probe retains original stop control: {result:?}"),
                    )?;
                }
                require_eq(
                    &store.index_publication()?,
                    &publication,
                    "refused document no-op probe retains publication",
                )?;
                drop(batch);
                // A prior false capture is not a policy snapshot: rules may
                // change without changing any of its captured source nodes.
                fs::write(&exclusions, "")?;
                let report = refresh_full_index_from_source_controlled(
                    &mut store,
                    &plan,
                    &options,
                    true,
                    Some(assessment.source),
                    &control,
                )?;
                let page = store.repository_unresolved_documents_page(None, 10, &control)?;
                require_eq(
                    &page.rows[0].reason,
                    &DocumentTargetUnresolvedReason::Missing,
                    "prior false capture does not hide later document drift",
                )?;
                require_eq(
                    &report.symbols.parsed,
                    &0,
                    "captured full refresh reuses parses",
                )?;
            }
        }
        Ok(())
    }

    #[test]
    fn watcher_root_gap_retains_full_scan_and_recursive_coverage() -> Result<(), Box<dyn Error>> {
        for child_first in [false, true] {
            let temp = tempfile::tempdir()?;
            let root = temp.path().join("source-root");
            fs::create_dir(&root)?;
            let root = root.canonicalize()?;
            let selection = policy_watch::PolicyWatchSelection::new(root.clone());
            fs::rename(&root, temp.path().join("retired-root"))?;
            let (sender, receiver) = mpsc::sync_channel(4);
            let path = if child_first {
                root.join("source.rs")
            } else {
                root.clone()
            };
            sender.send(Ok(Event::new(EventKind::Modify(
                notify::event::ModifyKind::Data(notify::event::DataChange::Any),
            ))
            .add_path(path)))?;
            sender.send(Ok(Event::new(EventKind::Create(
                notify::event::CreateKind::File,
            ))
            .add_path(root.join("later.rs"))))?;
            let continuity_lost = AtomicBool::new(true);
            let changes = wait_for_index_event_with_continuity(
                &receiver,
                &root,
                Duration::ZERO,
                &ScanOptions::default(),
                &continuity_lost,
                &policy_watch::PolicyWatchInputs::default(),
                &selection,
            )?;
            require_eq(
                &changes.requires_full_scan,
                &true,
                "root gap remains uncertain",
            )?;
            require_eq(
                &selection.recursive_rebind_pending(),
                &true,
                "root absence invalidates recursive coverage",
            )?;
            require_eq(
                &continuity_lost.load(Ordering::Acquire),
                &false,
                "overflow is consumed into full verification",
            )?;
            require_eq(
                &matches!(
                    RootScanPolicy::discover(
                        &root,
                        &ScanOptions::default(),
                        &standalone_index_work_control(),
                    ),
                    Err(FsError::Io { path, source })
                        if path == root && source.kind() == io::ErrorKind::NotFound
                ),
                &true,
                "persistent root absence is still refused by reconciliation policy",
            )?;
            fs::create_dir(&root)?;
            RootScanPolicy::discover(
                &root,
                &ScanOptions::default(),
                &standalone_index_work_control(),
            )?;
        }
        Ok(())
    }

    #[test]
    fn watcher_root_gap_keeps_native_error_and_disconnect_failures() -> Result<(), Box<dyn Error>> {
        for native_error in [false, true] {
            let temp = tempfile::tempdir()?;
            let root = temp.path().join("source-root");
            fs::create_dir(&root)?;
            let root = root.canonicalize()?;
            fs::rename(&root, temp.path().join("retired-root"))?;
            let (sender, receiver) = mpsc::sync_channel(4);
            sender.send(Ok(Event::new(EventKind::Remove(
                notify::event::RemoveKind::Folder,
            ))
            .add_path(root.clone())))?;
            if native_error {
                sender.send(Err(notify::Error::generic("fixture native failure")))?;
            }
            drop(sender);
            require_eq(
                &matches!(
                    wait_for_index_event_with_continuity(
                        &receiver,
                        &root,
                        Duration::ZERO,
                        &ScanOptions::default(),
                        &AtomicBool::new(false),
                        &policy_watch::PolicyWatchInputs::default(),
                        &policy_watch::PolicyWatchSelection::new(root.clone()),
                    ),
                    Err(CliError::Watcher(_))
                ),
                &true,
                "root uncertainty hid a native error or disconnected channel",
            )?;
        }
        Ok(())
    }

    #[test]
    fn watcher_policy_errors_remain_distinct_from_root_replacement() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let input = root.join(".ignore");
        fs::create_dir(&input)?;
        let selection = policy_watch::PolicyWatchSelection::new(root.clone());
        let options = ScanOptions::default();
        let inputs = policy_watch::PolicyWatchInputs::default();
        let continuity = AtomicBool::new(false);
        let (sender, receiver) = mpsc::sync_channel(2);
        sender.send(Ok(Event::new(EventKind::Create(
            notify::event::CreateKind::File,
        ))
        .add_path(root.join("source.rs"))))?;
        require_eq(
            &matches!(
                wait_for_index_event_with_continuity(
                    &receiver,
                    &root,
                    Duration::ZERO,
                    &options,
                    &continuity,
                    &inputs,
                    &selection,
                ),
                Err(CliError::Fs(FsError::Io { source, .. }))
                    if source.kind() == io::ErrorKind::InvalidInput
            ),
            &true,
            "non-regular policy was treated as a temporary root gap",
        )?;
        require_eq(
            &selection.recursive_rebind_pending(),
            &false,
            "policy failure changed root coverage",
        )?;
        fs::remove_dir(&input)?;
        fs::write(&input, "")?;
        sender.send(Ok(Event::new(EventKind::Create(
            notify::event::CreateKind::File,
        ))
        .add_path(root.join("source.rs"))))?;
        let changes = wait_for_index_event_with_continuity(
            &receiver,
            &root,
            Duration::ZERO,
            &options,
            &continuity,
            &inputs,
            &selection,
        )?;
        require_eq(
            &changes.requires_full_scan,
            &false,
            "ordinary file admission",
        )?;
        require_eq(
            &changes.paths.contains(&root.join("source.rs")),
            &true,
            "regular policy no longer admits the source event",
        )?;
        Ok(())
    }

    #[test]
    fn watcher_preserves_explicit_full_refresh_guidance() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        fs::write(temp.path().join("source.rs"), "pub fn source() {}\n")?;
        let plan = ScanRuntimePlan::for_path(None, temp.path(), Some(1_024))?;
        let symbol_options = SymbolBuildOptions::new(1_024, Some(1), None);
        let database = temp.path().join(".projectatlas/projectatlas.db");
        let mut store = open_atlas_store_for_project(&database, &plan.root)?;
        refresh_index(&mut store, &plan, &symbol_options)?;
        let before = store.index_publication()?;

        let error =
            run_watch_with_polling_fallback(&mut store, &plan, 0, 1, &symbol_options, |_| {
                Err(CliError::RefreshRequired(Box::new(
                    index_policy_refresh_required(&plan.root),
                )))
            })
            .err()
            .ok_or_else(|| {
                io::Error::other("full-refresh guidance was hidden by polling fallback")
            })?;
        let CliError::RefreshRequired(report) = error else {
            return Err(io::Error::other(format!(
                "unexpected watcher error after full-refresh guidance: {error:?}"
            ))
            .into());
        };
        require_eq(
            &report.scope,
            &IndexRefreshScope::Full,
            "watcher full-refresh scope",
        )?;
        require_eq(
            &store.index_publication()?,
            &before,
            "watcher generation after full-refresh guidance",
        )?;
        Ok(())
    }

    #[test]
    fn stopped_watcher_batch_preserves_last_valid_and_retries_one_generation()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        // Watchers register the canonical root even when the temporary directory uses an alias.
        let root = fs::canonicalize(temp.path())?;
        let atlas_dir = root.join(".projectatlas");
        fs::create_dir_all(&atlas_dir)?;
        let reserved_purpose_path = atlas_dir.join("projectatlas-nonsource-files.toon");
        fs::write(&reserved_purpose_path, "nonsource_files[]:\n")?;
        let changed_path = root.join("changed.rs");
        let deleted_path = root.join("deleted.rs");
        let deleted_dir = root.join("deleted");
        let deleted_descendant = deleted_dir.join("descendant.rs");
        fs::create_dir(&deleted_dir)?;
        fs::write(&changed_path, "pub fn before() {}\n")?;
        fs::write(&deleted_path, "pub fn removed() {}\n")?;
        fs::write(&deleted_descendant, "pub fn descendant() {}\n")?;
        let plan = ScanRuntimePlan::for_path(None, temp.path(), Some(1_024))?;
        let symbol_options = SymbolBuildOptions::new(1_024, Some(1), None);
        let db_path = atlas_dir.join("projectatlas.db");
        let mut store = open_atlas_store_for_project(&db_path, &plan.root)?;
        refresh_index(&mut store, &plan, &symbol_options)?;
        let before = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("initial publication missing"))?;
        let before_identity = store
            .project_root_identity()?
            .ok_or_else(|| io::Error::other("initial project identity missing"))?;
        let before_node = store
            .load_node_by_path("changed.rs")?
            .ok_or_else(|| io::Error::other("initial changed node missing"))?;
        let reviewed_reserved_purpose = "Describe reviewed non-source atlas responsibilities.";
        store.set_purpose(
            ".projectatlas/projectatlas-nonsource-files.toon",
            reviewed_reserved_purpose,
            PurposeSource::Agent,
        )?;
        let old_reader = open_atlas_store_read_only_for_project(&db_path, &plan.root)?;
        require_eq(
            &old_reader
                .index_publication()?
                .as_ref()
                .map(|state| state.generation),
            &Some(before.generation),
            "old reader generation before staged publication",
        )?;
        let old_text = old_reader
            .load_file_text("changed.rs")?
            .ok_or_else(|| io::Error::other("old reader text missing"))?;

        fs::write(&changed_path, "pub fn after() {}\n")?;
        fs::remove_file(&deleted_path)?;
        fs::remove_dir_all(&deleted_dir)?;
        fs::write(&reserved_purpose_path, "nonsource_files[]:\n\n")?;
        let expired = IndexWorkControl::new(IndexCancellation::new(), Some(Duration::ZERO));
        if !matches!(
            refresh_index_controlled(&mut store, &plan, &symbol_options, &expired),
            Err(CliError::IndexWork(
                IndexWorkFailure::DeadlineExceeded { .. }
            ))
        ) {
            return Err(io::Error::other("expired refresh did not refuse before parsing").into());
        }
        require_eq(
            &store.index_publication()?.map(|state| state.generation),
            &Some(before.generation),
            "generation after pre-parser deadline refusal",
        )?;
        require_eq(
            &store.project_root_identity()?.as_ref(),
            &Some(&before_identity),
            "project identity after deadline refusal",
        )?;
        require_eq(
            &store.load_node_by_path("changed.rs")?.as_ref(),
            &Some(&before_node),
            "last-valid node after deadline refusal",
        )?;
        let retained_purpose = store
            .load_node_by_path(".projectatlas/projectatlas-nonsource-files.toon")?
            .ok_or_else(|| io::Error::other("reviewed purpose missing after deadline refusal"))?;
        require_eq(
            &retained_purpose.purpose.purpose.as_deref(),
            &Some(reviewed_reserved_purpose),
            "reviewed purpose after deadline refusal",
        )?;
        require_eq(
            &retained_purpose.purpose.status,
            &PurposeStatus::Approved,
            "approved purpose state after deadline refusal",
        )?;
        let preparation_control = standalone_index_work_control();
        let staged_batch = stage_full_index_publication(
            &store,
            &plan,
            &symbol_options,
            true,
            false,
            &preparation_control,
        )?;
        revalidate_staged_publication_inputs_controlled(
            &plan,
            staged_batch.nodes.expected_nodes(),
            None,
            &preparation_control,
        )?;
        let IndexPublicationBatch {
            automatic_timeout: _,
            base_generation,
            contract_fingerprint,
            root,
            nodes,
            purpose_import: _,
            text_paths,
            text,
            content_classifications,
            symbols: _,
            graph: _,
            structural_summaries: _,
        } = staged_batch;
        let mut staged =
            store.begin_index_publication_from(&contract_fingerprint, base_generation)?;
        staged.set_project_root(&root)?;
        let NodePublicationBatch::Full { nodes } = nodes else {
            return Err(io::Error::other("full staging returned an incremental batch").into());
        };
        staged.begin_scan_replacement()?;
        for batch in nodes.chunks(PUBLICATION_NODE_BATCH_SIZE) {
            staged.upsert_scan_node_batch(batch)?;
        }
        apply_file_content_classification_stage(
            &mut staged,
            &content_classifications,
            &preparation_control,
        )?;
        staged.finish_scan_replacement()?;
        let late_cancel = IndexWorkControl::new(IndexCancellation::new(), None);
        late_cancel.cancel();
        let late_result = apply_text_index_stage(&mut staged, &text_paths, &text, &late_cancel);
        if !matches!(
            late_result,
            Err(CliError::IndexWork(IndexWorkFailure::Cancelled {
                stage: IndexWorkStage::Publication,
            }))
        ) {
            return Err(io::Error::other("late cancellation did not stop publication").into());
        }
        drop(staged);
        require_eq(
            &store
                .index_publication()?
                .as_ref()
                .map(|state| state.generation),
            &Some(before.generation),
            "generation after canceled publication",
        )?;
        require_eq(
            &store.load_node_by_path("changed.rs")?,
            &Some(before_node),
            "last-valid node after canceled publication",
        )?;
        let mut changes = WatchChangeSet::default();
        changes.paths.insert(changed_path);
        changes.paths.insert(deleted_path);
        changes.paths.insert(deleted_dir);
        changes.paths.insert(deleted_descendant);
        changes.paths.insert(reserved_purpose_path);
        let fallback_report =
            run_watch_with_polling_fallback(&mut store, &plan, 0, 1, &symbol_options, |store| {
                let canceled = IndexWorkControl::new(IndexCancellation::new(), None);
                canceled.cancel();
                let Err(error) = refresh_index_for_changes_controlled(
                    store,
                    &plan,
                    &changes,
                    &symbol_options,
                    &canceled,
                ) else {
                    return Err(CliError::InvalidInput(
                        "canceled watcher batch unexpectedly succeeded".to_string(),
                    ));
                };
                let generation = store.index_publication()?.map(|state| state.generation);
                if generation != Some(before.generation) {
                    return Err(CliError::InvalidInput(
                        "canceled watcher batch advanced publication before fallback".to_string(),
                    ));
                }
                Err(error)
            });
        if !matches!(
            fallback_report,
            Err(CliError::IndexWork(IndexWorkFailure::Cancelled { .. }))
        ) {
            return Err(io::Error::other(
                "canceled notify batch was retried with a fresh polling budget",
            )
            .into());
        }
        require_eq(
            &store.index_publication()?.map(|state| state.generation),
            &Some(before.generation),
            "cancelled watcher retains the last valid generation",
        )?;
        // Only the caller's explicit retry may acquire another operation budget.
        refresh_index_for_changes(&mut store, &plan, &changes, &symbol_options)?;

        let after = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("incremental publication missing"))?;
        require_eq(
            &after.generation,
            &before
                .generation
                .checked_next()
                .ok_or_else(|| io::Error::other("test generation overflowed"))?,
            "one incremental publication generation",
        )?;
        require_eq(
            &store.load_node_by_path("deleted.rs")?.is_none(),
            &true,
            "deleted path is absent",
        )?;
        require_eq(
            &store
                .load_symbols(Some("deleted.rs"), Some("removed"), 10)?
                .is_empty(),
            &true,
            "deleted symbols are invalidated",
        )?;
        require_eq(
            &store.load_node_by_path("deleted/descendant.rs")?.is_none(),
            &true,
            "deleted descendant path is absent",
        )?;
        require_eq(
            &store
                .load_symbols(Some("deleted/descendant.rs"), Some("descendant"), 10)?
                .is_empty(),
            &true,
            "deleted descendant symbols are invalidated",
        )?;
        require_eq(
            &store
                .load_symbols(Some("changed.rs"), Some("after"), 10)?
                .len(),
            &1,
            "changed symbols are published",
        )?;
        require_eq(
            &store
                .load_symbols(Some("changed.rs"), Some("before"), 10)?
                .is_empty(),
            &true,
            "replaced symbols are invalidated",
        )?;
        let reserved = store
            .load_node_by_path(".projectatlas/projectatlas-nonsource-files.toon")?
            .ok_or_else(|| io::Error::other("reserved metadata node missing"))?;
        require_eq(
            &reserved.purpose.purpose.as_deref(),
            &Some(reviewed_reserved_purpose),
            "stale reviewed built-in purpose text",
        )?;
        require_eq(
            &reserved.purpose.status,
            &PurposeStatus::Approved,
            "reviewed built-in purpose state",
        )?;
        require_eq(
            &old_reader
                .index_publication()?
                .as_ref()
                .map(|state| state.generation),
            &Some(before.generation),
            "old reader remains on the complete prior generation",
        )?;
        require_eq(
            &old_reader
                .load_file_text("changed.rs")?
                .map(|text| text.content),
            &Some(old_text.content),
            "old reader remains on prior source text",
        )?;
        let new_reader = open_atlas_store_read_only_for_project(&db_path, &plan.root)?;
        require_eq(
            &new_reader
                .index_publication()?
                .as_ref()
                .map(|state| state.generation),
            &Some(after.generation),
            "new reader sees the complete replacement generation",
        )?;
        require_eq(
            &new_reader
                .load_file_text("changed.rs")?
                .map(|text| text.content),
            &Some("pub fn after() {}\n".to_string()),
            "new reader sees replacement source text",
        )?;
        new_reader.finish_index_read_snapshot()?;
        old_reader.finish_index_read_snapshot()?;
        Ok(())
    }

    #[test]
    fn one_sided_notify_rename_events_require_full_verification() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let old_path = temp.path().join("old.rs");
        let new_path = temp.path().join("new.rs");
        for (mode, path) in [
            (notify::event::RenameMode::From, old_path),
            (notify::event::RenameMode::To, new_path),
        ] {
            let event =
                Event::new(EventKind::Modify(notify::event::ModifyKind::Name(mode))).add_path(path);
            let changes = notify_event_changes(temp.path(), &ScanOptions::default(), &event);
            require_eq(
                &changes.requires_full_scan,
                &true,
                "one-sided rename full verification",
            )?;
        }
        Ok(())
    }

    #[test]
    fn notify_rescan_and_ignored_policy_events_require_full_verification()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        fs::create_dir_all(temp.path().join(".projectatlas"))?;
        fs::write(temp.path().join(".gitignore"), ".projectatlas/\n")?;
        let config = temp.path().join(".projectatlas/config.toml");
        fs::write(&config, "[project]\nroot = \".\"\n")?;
        let config_event = Event::new(EventKind::Modify(notify::event::ModifyKind::Data(
            notify::event::DataChange::Content,
        )))
        .add_path(config.clone());
        let config_changes =
            notify_event_changes(temp.path(), &ScanOptions::default(), &config_event);
        require_eq(
            &config_changes.requires_full_scan,
            &true,
            "ignored ProjectAtlas config full verification",
        )?;
        require_eq(
            &config_changes.paths.contains(&config),
            &true,
            "ignored ProjectAtlas config event path",
        )?;

        let rescan_event = Event::new(EventKind::Any).set_flag(notify::event::Flag::Rescan);
        let rescan_changes =
            notify_event_changes(temp.path(), &ScanOptions::default(), &rescan_event);
        require_eq(
            &rescan_changes.requires_full_scan,
            &true,
            "backend rescan flag full verification",
        )?;
        Ok(())
    }

    #[test]
    fn document_freshness_checks_late_keyset_pages_and_leaves_source_changes_to_the_delta()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        run_git_fixture(StdCommand::new("git").arg("init").arg("--quiet").arg(root))?;
        let exclusions = root.join(".git/info/exclude");
        fs::write(&exclusions, "")?;
        let mut links = String::new();
        for number in 0..520 {
            writeln!(&mut links, "[target](missing-{number}.rs)")?;
        }
        fs::write(root.join("README.md"), format!("# Guide\n\n{links}"))?;
        let plan = ScanRuntimePlan::for_path(None, root, Some(100_000))?;
        let options = SymbolBuildOptions::new(100_000, Some(1), None);
        let mut store =
            open_atlas_store_for_project(&root.join(".projectatlas/projectatlas.db"), root)?;
        refresh_index(&mut store, &plan, &options)?;
        let control = standalone_index_work_control();
        let probe = |store: &AtlasStore| {
            graph_projection::nonindexed_document_projection_changed(
                store,
                root,
                &scan_repo(root, &plan.scan_options)?,
                &plan.scan_options,
                &control,
            )
        };
        require_eq(
            &probe(&store)?,
            &(false, 6),
            "complete multi-page unchanged document probe",
        )?;
        let initial = store.index_publication()?;
        refresh_index(&mut store, &plan, &options)?;
        require_eq(
            &store.index_publication()?,
            &initial,
            "multi-page unchanged publication",
        )?;
        let rows = store.repository_unresolved_documents_page(None, 1_024, &control)?;
        require_eq(&rows.rows.len(), &520, "document keyset fixture size")?;
        let last = rows
            .rows
            .last()
            .ok_or_else(|| io::Error::other("missing final document"))?;
        fs::write(&exclusions, format!("{}\n", last.reference.as_str()))?;
        require_eq(
            &probe(&store)?,
            &(true, 6),
            "late-page document policy mismatch",
        )?;
        let report = refresh_index(&mut store, &plan, &options)?;
        require_eq(
            &report.symbols.parsed,
            &0,
            "late-page policy source parse count",
        )?;
        require_eq(&probe(&store)?, &(false, 6), "late-page document repair")?;

        let first = rows
            .rows
            .first()
            .ok_or_else(|| io::Error::other("missing initial document"))?;
        fs::write(
            root.join(first.reference.as_str()),
            "pub fn appeared() {}\n",
        )?;
        let delta = detect_index_freshness(&store, &plan)?;
        require_eq(
            &delta.as_ref().map(|delta| delta.report.reason),
            &Some(IndexRefreshReason::PathsChanged),
            "newly indexed document target uses ordinary source delta",
        )?;
        let report = refresh_index(&mut store, &plan, &options)?;
        require_eq(&report.symbols.parsed, &1, "new source target parsed once")?;
        require_eq(
            &probe(&store)?,
            &(false, 6),
            "new source target graph is current",
        )?;
        Ok(())
    }

    #[test]
    fn policy_only_document_changes_during_staging_preserve_last_valid_state()
    -> Result<(), Box<dyn Error>> {
        const CHILD_ROOT: &str = "PROJECTATLAS_TEST_POLICY_PUBLICATION_ROOT";
        const TARGET: &str = "ghost.rs";
        const RULES_FILE: &str = "global.ignore";
        let Some(root) = std::env::var_os(CHILD_ROOT) else {
            // Give the unit's real policy owner an isolated operator environment
            // without mutating process-global environment in parallel tests.
            let temp = tempfile::tempdir()?;
            let root = temp.path().join("repo");
            fs::create_dir(&root)?;
            let rules = temp.path().join(RULES_FILE);
            fs::write(&rules, format!("{TARGET}\n"))?;
            let config = temp.path().join("selected.gitconfig");
            fs::write(&config, format!("[core]\nexcludesFile = {rules:?}\n"))?;
            let output = StdCommand::new(std::env::current_exe()?)
                .args([
                    "--exact",
                    "runtime::tests::policy_only_document_changes_during_staging_preserve_last_valid_state",
                    "--nocapture",
                ])
                .env(CHILD_ROOT, &root)
                .env("GIT_CONFIG_GLOBAL", &config)
                .env("GIT_CONFIG_SYSTEM", "")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .output()?;
            if !output.status.success() {
                return Err(io::Error::other(format!(
                    "isolated policy publication control failed: stdout={} stderr={}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr),
                ))
                .into());
            }
            return Ok(());
        };
        let root = PathBuf::from(root);
        let rules = root
            .parent()
            .ok_or_else(|| io::Error::other("isolated policy root has no parent"))?
            .join(RULES_FILE);
        fs::write(root.join(".gitignore"), ".projectatlas/\n")?;
        fs::write(root.join("README.md"), format!("[ghost]({TARGET})\n"))?;
        let plan = ScanRuntimePlan::for_path(None, &root, Some(100_000))?;
        let options = SymbolBuildOptions::new(100_000, Some(1), None);
        let mut store =
            open_atlas_store_for_project(&root.join(".projectatlas/projectatlas.db"), &root)?;
        refresh_index(&mut store, &plan, &options)?;
        let control = standalone_index_work_control();
        let before = store.index_publication()?;
        let identity = store.project_instance_id()?;
        let initial = store.repository_unresolved_documents_page(None, 10, &control)?;
        require_eq(&initial.rows.len(), &1, "policy publication document count")?;
        require_eq(
            &initial.rows[0].reason,
            &projectatlas_core::graph::DocumentTargetUnresolvedReason::Ignored,
            "initial policy publication reason",
        )?;
        fs::write(&rules, "")?;
        let batch = stage_full_index_publication(&store, &plan, &options, true, false, &control)?;
        fs::write(&rules, format!("{TARGET}\n"))?;
        // This existing source fence succeeds: the target is still absent, and
        // restoring its external exclusion does not change any source node.
        revalidate_staged_publication_inputs_controlled(
            &plan,
            batch.nodes.expected_nodes(),
            None,
            &control,
        )?;
        if !matches!(
            publish_index_batch(&mut store, batch, &plan.scan_options, &control),
            Err(CliError::RefreshRequired(_))
        ) {
            return Err(
                io::Error::other("policy-only change during staging reached publication").into(),
            );
        }
        require_eq(
            &store.index_publication()?,
            &before,
            "last valid policy publication",
        )?;
        require_eq(
            &store.project_instance_id()?,
            &identity,
            "policy publication identity",
        )?;
        refresh_index(&mut store, &plan, &options)?;
        require_eq(
            &store.index_publication()?,
            &before,
            "restored policy no-op",
        )?;
        fs::write(&rules, "")?;
        refresh_index(&mut store, &plan, &options)?;
        let repaired = store.index_publication()?;
        let page = store.repository_unresolved_documents_page(None, 10, &control)?;
        require_eq(
            &page.rows[0].reason,
            &projectatlas_core::graph::DocumentTargetUnresolvedReason::Missing,
            "retried policy-only document reason",
        )?;
        refresh_index(&mut store, &plan, &options)?;
        require_eq(
            &store.index_publication()?,
            &repaired,
            "repaired policy no-op",
        )?;
        Ok(())
    }

    #[test]
    fn policy_only_nonindexed_document_changes_refresh_without_source_reparsing()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let info = root.join(".git/info");
        run_git_fixture(StdCommand::new("git").arg("init").arg("--quiet").arg(root))?;
        let exclusions = info.join("exclude");
        fs::write(&exclusions, "missing-policy.rs\n")?;
        fs::write(
            root.join("README.md"),
            "# Guide\n\n[target](missing-policy.rs)\n",
        )?;
        let plan = ScanRuntimePlan::for_path(None, root, Some(1_024))?;
        let options = SymbolBuildOptions::new(1_024, Some(1), None);
        let mut store =
            open_atlas_store_for_project(&root.join(".projectatlas/projectatlas.db"), root)?;
        refresh_index(&mut store, &plan, &options)?;
        let reason = |store: &AtlasStore| -> Result<_, Box<dyn Error>> {
            let page = store.repository_graph_relation_rows(
                RepositoryGraphRelationQuery::Family {
                    relation: GraphRelationKind::Extended(ExtendedRelationKind::Documents),
                },
                8,
                None,
            )?;
            require_eq(&page.rows.len(), &1, "policy-only document count")?;
            Ok(page.rows[0].document_unresolved_reason)
        };
        require_eq(
            &reason(&store)?,
            &Some(DocumentTargetUnresolvedReason::Ignored),
            "initial policy reason",
        )?;
        let initial = store.index_publication()?;
        fs::write(&exclusions, "")?;
        let assessment = detect_index_freshness_controlled(
            &store,
            &plan,
            ScanLimits::default(),
            &standalone_index_work_control(),
        )?;
        require_eq(
            &assessment.delta.as_ref().map(|delta| delta.report.reason),
            &Some(IndexRefreshReason::PolicyDrift),
            "nonindexed policy freshness",
        )?;
        let cancelled = standalone_index_work_control();
        cancelled.cancel();
        let failure = refresh_index_controlled(&mut store, &plan, &options, &cancelled);
        if !matches!(failure, Err(CliError::IndexWork(_))) {
            return Err(io::Error::other("cancelled document refresh was admitted").into());
        }
        require_eq(
            &store.index_publication()?,
            &initial,
            "failed document publication preserved",
        )?;
        require_eq(
            &reason(&store)?,
            &Some(DocumentTargetUnresolvedReason::Ignored),
            "failed document reason preserved",
        )?;
        let report = refresh_index(&mut store, &plan, &options)?;
        require_eq(
            &report.symbols.parsed,
            &0,
            "policy-only source reparse count",
        )?;
        require_eq(
            &reason(&store)?,
            &Some(DocumentTargetUnresolvedReason::Missing),
            "refreshed document reason",
        )?;
        let after = store.index_publication()?;
        refresh_index(&mut store, &plan, &options)?;
        require_eq(
            &store.index_publication()?,
            &after,
            "current policy no-op publication",
        )?;

        // Offline non-node state changes use the same owning classifier, not policy bytes alone.
        let outside = tempfile::tempdir()?;
        let target = root.join("missing-policy.rs");
        if create_document_target_symlink(&outside.path().join("absent.rs"), &target)? {
            let report = refresh_index(&mut store, &plan, &options)?;
            require_eq(
                &report.symbols.parsed,
                &0,
                "non-node target source reparse count",
            )?;
            require_eq(
                &reason(&store)?,
                &Some(DocumentTargetUnresolvedReason::Unsupported),
                "dangling target reason",
            )?;
            fs::remove_file(&target)?;
            refresh_index(&mut store, &plan, &options)?;
            require_eq(
                &reason(&store)?,
                &Some(DocumentTargetUnresolvedReason::Missing),
                "removed non-node target reason",
            )?;
        }
        Ok(())
    }

    #[test]
    fn nonindexed_document_target_transitions_refresh_the_inbound_closure()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let docs = temp.path().join("docs");
        fs::create_dir_all(&docs)?;
        fs::write(temp.path().join(".gitignore"), "!docs/target.md\n")?;
        fs::write(docs.join("guide.md"), "# Guide\n\n[target](target.md)\n")?;
        let plan = ScanRuntimePlan::for_path(None, temp.path(), Some(1_024))?;
        let symbol_options = SymbolBuildOptions::new(1_024, Some(1), None);
        let mut store = open_atlas_store_for_project(
            &temp.path().join(".projectatlas/projectatlas.db"),
            &plan.root,
        )?;
        refresh_index(&mut store, &plan, &symbol_options)?;
        let documents = GraphRelationKind::Extended(ExtendedRelationKind::Documents);
        let reason = |store: &AtlasStore| -> Result<_, Box<dyn Error>> {
            let page = store.repository_graph_relation_rows(
                RepositoryGraphRelationQuery::Family {
                    relation: documents,
                },
                8,
                None,
            )?;
            require_eq(&page.rows.len(), &1, "document relation count")?;
            Ok(page.rows[0].document_unresolved_reason)
        };
        require_eq(
            &reason(&store)?,
            &Some(DocumentTargetUnresolvedReason::Missing),
            "initial missing document target",
        )?;

        let outside = tempfile::tempdir()?;
        let outside_target = outside.path().join("target.md");
        fs::write(&outside_target, "outside\n")?;
        let target = docs.join("target.md");
        if !create_document_target_symlink(&outside_target, &target)? {
            return Ok(());
        }
        let mut changes = WatchChangeSet::default();
        changes.document_paths.insert(target.clone());
        refresh_index_for_changes(&mut store, &plan, &changes, &symbol_options)?;
        require_eq(
            &reason(&store)?,
            &Some(DocumentTargetUnresolvedReason::OutsideRoot),
            "missing-to-outside-symlink document target",
        )?;

        fs::remove_file(&target)?;
        refresh_index_for_changes(&mut store, &plan, &changes, &symbol_options)?;
        require_eq(
            &reason(&store)?,
            &Some(DocumentTargetUnresolvedReason::Missing),
            "outside-symlink-to-missing document target",
        )?;
        Ok(())
    }

    #[cfg(unix)]
    fn create_document_target_symlink(target: &Path, link: &Path) -> io::Result<bool> {
        std::os::unix::fs::symlink(target, link)?;
        Ok(true)
    }

    #[cfg(windows)]
    fn create_document_target_symlink(target: &Path, link: &Path) -> io::Result<bool> {
        match std::os::windows::fs::symlink_file(target, link) {
            Ok(()) => Ok(true),
            Err(source)
                if source.kind() == io::ErrorKind::PermissionDenied
                    || source.raw_os_error() == Some(1314) =>
            {
                Ok(false)
            }
            Err(source) => Err(source),
        }
    }

    #[test]
    fn watch_root_recovery_retains_identity_admission_failures() -> Result<(), Box<dyn Error>> {
        for temporary_file in [false, true] {
            let temp = tempfile::tempdir()?;
            let root = temp.path().join("repo");
            let retired = temp.path().join("retired");
            let replacement = temp.path().join("replacement");
            fs::create_dir(&root)?;
            fs::create_dir(&replacement)?;
            fs::write(root.join("source.rs"), "pub fn initial() {}\n")?;
            fs::write(
                replacement.join("source.rs"),
                "pub fn replacement_target() {}\n",
            )?;
            let plan = ScanRuntimePlan::for_path(None, &root, None)?;
            let database = temp.path().join("external.db");
            let mut store = open_atlas_store_for_project(&database, &plan.root)?;
            let options = SymbolBuildOptions::new(1_024, Some(1), Some(10));
            refresh_index(&mut store, &plan, &options)?;
            store.set_purpose(
                "source.rs",
                "Retain identity admission responsibility",
                PurposeSource::Agent,
            )?;
            let identity = store.project_instance_id()?;
            let revision = store.authored_purpose_revision()?;
            let publication = store.index_publication()?;
            let control = index_work_control(&options);
            let mut waits = 0;
            reconcile_watch_root_controlled(
                &plan,
                &control,
                Duration::from_secs(1),
                &mut |_| {
                    waits += 1;
                    let sampled = AtlasStore::open_read_only(&database)?;
                    if sampled.index_publication()? != publication {
                        return Err(CliError::InvalidInput(
                            "identity gap changed publication".to_string(),
                        ));
                    }
                    if temporary_file {
                        fs::remove_file(&root).map_err(|source| CliError::Io {
                            path: root.clone(),
                            source,
                        })?;
                    }
                    fs::rename(&replacement, &root).map_err(|source| CliError::Io {
                        path: root.clone(),
                        source,
                    })?;
                    Ok(())
                },
                |retry| {
                    let current_plan = plan.reload_controlled(&control)?;
                    if !retry {
                        fs::rename(&root, &retired).map_err(|source| CliError::Io {
                            path: root.clone(),
                            source,
                        })?;
                        if temporary_file {
                            fs::write(&root, "transient non-directory").map_err(|source| {
                                CliError::Io {
                                    path: root.clone(),
                                    source,
                                }
                            })?;
                        }
                    }
                    // A matching publication enters the real freshness owner,
                    // whose first source check revalidates the selected identity.
                    refresh_index_controlled(&mut store, &current_plan, &options, &control)
                },
            )?;
            require_eq(&waits, &1, "identity admission root recovery")?;
            require_eq(
                &store.project_instance_id()?,
                &identity,
                "identity admission project",
            )?;
            require_eq(
                &store.authored_purpose_revision()?,
                &revision,
                "identity admission authored state",
            )?;
            require_eq(
                &store
                    .load_node_by_path("source.rs")?
                    .and_then(|node| node.purpose.purpose),
                &Some("Retain identity admission responsibility".to_string()),
                "identity admission purpose",
            )?;
            require_eq(
                &store
                    .load_symbols(Some("source.rs"), None, 10)?
                    .iter()
                    .any(|symbol| symbol.name == "replacement_target"),
                &true,
                "identity admission replacement",
            )?;
        }
        Ok(())
    }

    #[test]
    fn watch_root_recovery_preserves_causes_and_strict_errors() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let plan = ScanRuntimePlan::for_path(None, temp.path(), None)?;
        let control = standalone_index_work_control();
        for case in 0..7 {
            let mut attempts = 0;
            let mut waits = 0;
            reconcile_watch_root_controlled(
                &plan,
                &control,
                Duration::from_secs(1),
                &mut |_| {
                    waits += 1;
                    Ok(())
                },
                |retry| {
                    attempts += 1;
                    if retry {
                        return Ok(());
                    }
                    // Already restored roots must retain the cause actually observed.
                    let error = match case {
                        0 => CliError::Fs(FsError::Io {
                            path: plan.root.clone(),
                            source: io::ErrorKind::NotFound.into(),
                        }),
                        1 => source_inspection_error(
                            &plan.root,
                            FsError::Io {
                                path: plan.root.clone(),
                                source: io::ErrorKind::NotFound.into(),
                            },
                        ),
                        2 => CliError::Fs(FsError::RootNotDirectory(plan.root.clone())),
                        3 => source_inspection_error(
                            &plan.root,
                            FsError::Io {
                                path: plan.root.clone(),
                                source: io::ErrorKind::NotADirectory.into(),
                            },
                        ),
                        4 => CliError::Io {
                            path: plan.root.clone(),
                            source: io::ErrorKind::NotADirectory.into(),
                        },
                        5 => CliError::Fs(FsError::RepositoryBoundary {
                            path: plan.root.clone(),
                            source: io::ErrorKind::NotFound.into(),
                        }),
                        _ => source_inspection_error(
                            &plan.root,
                            FsError::RepositoryBoundary {
                                path: plan.root.clone(),
                                source: io::ErrorKind::NotADirectory.into(),
                            },
                        ),
                    };
                    Err(verification_incomplete(
                        &plan.root,
                        IndexVerificationReason::SourceInspectionFailed,
                        &error,
                    ))
                },
            )?;
            require_eq(&(attempts, waits), &(2, 1), "retained root cause")?;
        }
        let child = plan.root.join("missing-config.toml");
        for (path, kind) in [
            (&child, io::ErrorKind::NotFound),
            (&plan.root, io::ErrorKind::PermissionDenied),
        ] {
            let mut waits = 0;
            let result: Result<(), CliError> = reconcile_watch_root_controlled(
                &plan,
                &control,
                Duration::from_secs(1),
                &mut |_| {
                    waits += 1;
                    Ok(())
                },
                |_| {
                    Err(source_inspection_error(
                        &plan.root,
                        FsError::Io {
                            path: path.clone(),
                            source: kind.into(),
                        },
                    ))
                },
            );
            require_eq(&result.is_err(), &true, "unrelated error remains strict")?;
            require_eq(&waits, &0, "unrelated error was retried")?;
            if let Err(CliError::VerificationIncomplete(report)) = result {
                require_eq(
                    &serde_json::to_value(report)?
                        .get("unavailable_source_root")
                        .is_none(),
                    &true,
                    "private witness serialization",
                )?;
            }
        }
        let selected = CanonicalProjectRoot::from_path(&plan.root)?;
        let other = temp.path().join("other");
        fs::create_dir(&other)?;
        let indexed = CanonicalProjectRoot::from_path(&other)?;
        for error in [
            source_inspection_error(
                &plan.root,
                FsError::RepositoryBoundary {
                    path: child.clone(),
                    source: io::ErrorKind::NotFound.into(),
                },
            ),
            source_inspection_error(
                &plan.root,
                FsError::RepositoryBoundary {
                    path: plan.root.clone(),
                    source: io::ErrorKind::PermissionDenied.into(),
                },
            ),
            CliError::ProjectMismatch(Box::new(IndexProjectMismatch::from_native_roots(
                &selected, &indexed,
            ))),
            CliError::Io {
                path: child.clone(),
                source: io::ErrorKind::NotFound.into(),
            },
            CliError::Fs(FsError::RootNotDirectory(child.clone())),
            CliError::Io {
                path: plan.root.clone(),
                source: io::ErrorKind::PermissionDenied.into(),
            },
        ] {
            let expected = error.to_string();
            let mut error = Some(error);
            let mut waits = 0;
            let result: Result<(), CliError> = reconcile_watch_root_controlled(
                &plan,
                &control,
                Duration::from_secs(1),
                &mut |_| {
                    waits += 1;
                    Ok(())
                },
                |_| {
                    Err(error.take().ok_or_else(|| {
                        CliError::InvalidInput("strict failure retried".to_string())
                    })?)
                },
            );
            require_eq(
                &result.err().ok_or("strict failure accepted")?.to_string(),
                &expected,
                "strict typed failure",
            )?;
            require_eq(&waits, &0, "strict failure waited")?;
        }
        let selection = policy_watch::PolicyWatchSelection::new(plan.root.clone());
        let root_error = selection.recursive_watch_error(
            notify::Error::path_not_found().add_path(plan.root.clone()),
            "restore",
        );
        require_eq(
            &error_is_root_unavailable(&root_error, &plan.root),
            &true,
            "typed native root failure",
        )?;
        let child_error = selection
            .recursive_watch_error(notify::Error::path_not_found().add_path(child), "restore");
        require_eq(
            &matches!(child_error, CliError::Watcher(_)),
            &true,
            "native child failure is not a root gap",
        )?;
        for deadline in [false, true] {
            let control = IndexWorkControl::new(
                IndexCancellation::new(),
                deadline.then_some(Duration::from_millis(50)),
            );
            let mut attempts = 0;
            let mut waits = 0;
            let result: Result<(), CliError> = reconcile_watch_root_controlled(
                &plan,
                &control,
                Duration::from_secs(1),
                &mut |_| {
                    waits += 1;
                    if deadline {
                        thread::sleep(Duration::from_millis(60));
                    } else {
                        control.cancel();
                    }
                    Ok(())
                },
                |_| {
                    attempts += 1;
                    Err(CliError::Io {
                        path: plan.root.clone(),
                        source: io::ErrorKind::NotFound.into(),
                    })
                },
            );
            require_eq(
                &matches!(result, Err(CliError::IndexWork(_))),
                &true,
                "original stopped recovery control",
            )?;
            require_eq(&(attempts, waits), &(1, 1), "stopped recovery renewed work")?;
        }
        Ok(())
    }

    #[test]
    fn polling_watch_recovers_root_gaps_and_bounds_absence() -> Result<(), Box<dyn Error>> {
        for phase in [0, 1, 2] {
            let temp = tempfile::tempdir()?;
            let root = temp.path().join("repo");
            fs::create_dir(&root)?;
            fs::write(root.join("source.rs"), "pub fn initial() {}\n")?;
            let plan = ScanRuntimePlan::for_path(None, &root, None)?;
            let database = temp.path().join("external.db");
            let mut store = open_atlas_store_for_project(&database, &plan.root)?;
            let options = SymbolBuildOptions::new(1_024, Some(1), Some(10));
            refresh_index(&mut store, &plan, &options)?;
            store.set_purpose(
                "source.rs",
                "Retain replacement responsibility",
                PurposeSource::Agent,
            )?;
            let identity = store.project_instance_id()?;
            let revision = store.authored_purpose_revision()?;
            let publication = store.index_publication()?;
            let original = store.load_node_by_path("source.rs")?;
            let retired = temp.path().join("retired");
            let replacement = temp.path().join("replacement");
            fs::create_dir(&replacement)?;
            fs::write(
                replacement.join("source.rs"),
                "pub fn replacement_target() {}\n",
            )?;
            if phase != 1 {
                fs::rename(&root, &retired)?;
            }
            let mut waits = 0;
            let result = run_polling_watch_loop_with_wait(
                &mut store,
                &plan,
                1,
                if phase == 1 { 2 } else { 1 },
                &options,
                None,
                &index_work_control(&options),
                &mut |_| {
                    waits += 1;
                    let sampled = AtlasStore::open_read_only(&database)?;
                    if sampled.index_publication()? != publication {
                        return Err(CliError::InvalidInput(
                            "root gap changed publication".to_string(),
                        ));
                    }
                    if phase == 2 {
                        return Ok(());
                    }
                    let (from, to) = if phase == 1 && waits == 1 {
                        (&root, &retired)
                    } else {
                        (&replacement, &root)
                    };
                    fs::rename(from, to).map_err(|source| CliError::Io {
                        path: to.clone(),
                        source,
                    })?;
                    Ok(())
                },
            );
            require_eq(
                &store.project_instance_id()?,
                &identity,
                "polling root identity",
            )?;
            require_eq(
                &store.authored_purpose_revision()?,
                &revision,
                "polling root purposes",
            )?;
            if phase == 2 {
                let error = result.err().ok_or("persistent absence accepted")?;
                require_eq(
                    &error_is_root_unavailable(&error, &plan.root),
                    &true,
                    "typed persistent absence",
                )?;
                require_eq(
                    &waits,
                    &(MAX_WATCH_ROOT_ATTEMPTS - 1),
                    "bounded root recovery",
                )?;
                require_eq(
                    &store.index_publication()?,
                    &publication,
                    "persistent absence publication",
                )?;
                require_eq(
                    &store.load_node_by_path("source.rs")?,
                    &original,
                    "persistent absence source",
                )?;
                require_eq(
                    &run_single_watch_refresh(&mut store, &plan, &options).is_err(),
                    &true,
                    "one-shot remains strict",
                )?;
                fs::rename(&replacement, &root)?;
                run_single_watch_refresh(&mut store, &plan, &options)?;
            } else {
                require_eq(
                    &result?.cycles,
                    &if phase == 1 { 2 } else { 1 },
                    "successful polling cycles",
                )?;
                require_eq(
                    &waits,
                    &if phase == 1 { 2 } else { 1 },
                    "polling recovery waits",
                )?;
            }
            require_eq(
                &store
                    .load_node_by_path("source.rs")?
                    .and_then(|node| node.purpose.purpose),
                &Some("Retain replacement responsibility".to_string()),
                "polling purpose",
            )?;
            require_eq(
                &store
                    .load_symbols(Some("source.rs"), None, 10)?
                    .iter()
                    .any(|symbol| symbol.name == "replacement_target"),
                &true,
                "polling replacement source",
            )?;
        }
        Ok(())
    }

    #[test]
    fn native_watch_preserves_bindings_through_a_root_replacement_gap() -> Result<(), Box<dyn Error>>
    {
        use std::cell::Cell;
        use std::rc::Rc;

        /// Retire the selected source during a real policy-registration batch.
        struct ReplacementWatcher {
            handler: NativeWatchEventHandler,
            root: PathBuf,
            retired: PathBuf,
            uncertain: PathBuf,
            initial: bool,
            batches: Rc<Cell<usize>>,
            closed: Rc<Cell<bool>>,
        }

        struct ReplacementPaths<'a>(&'a mut ReplacementWatcher);

        impl notify::PathsMut for ReplacementPaths<'_> {
            fn add(&mut self, _path: &Path, _mode: RecursiveMode) -> notify::Result<()> {
                Ok(())
            }

            fn remove(&mut self, _path: &Path) -> notify::Result<()> {
                Ok(())
            }

            fn commit(self: Box<Self>) -> notify::Result<()> {
                let batch = self.0.batches.get() + 1;
                self.0.batches.set(batch);
                if batch == 2 {
                    fs::rename(&self.0.root, &self.0.retired).map_err(notify::Error::io)?;
                    (self.0.handler)(Ok(Event::new(EventKind::Modify(
                        notify::event::ModifyKind::Name(notify::event::RenameMode::From),
                    ))
                    .add_path(self.0.root.clone())));
                } else if batch == 1 {
                    let path = if self.0.initial {
                        self.0.uncertain.clone()
                    } else {
                        self.0.root.join("source.rs")
                    };
                    (self.0.handler)(Ok(Event::new(EventKind::Modify(
                        notify::event::ModifyKind::Data(notify::event::DataChange::Any),
                    ))
                    .add_path(path)));
                }
                Ok(())
            }
        }

        impl Watcher for ReplacementWatcher {
            fn new<F: notify::EventHandler>(_handler: F, _config: Config) -> notify::Result<Self> {
                Err(notify::Error::generic(
                    "replacement watcher requires its controlled namespace schedule",
                ))
            }

            fn watch(&mut self, _path: &Path, _mode: RecursiveMode) -> notify::Result<()> {
                Ok(())
            }

            fn unwatch(&mut self, _path: &Path) -> notify::Result<()> {
                Ok(())
            }

            fn paths_mut(&mut self) -> Box<dyn notify::PathsMut + '_> {
                Box::new(ReplacementPaths(self))
            }

            fn kind() -> notify::WatcherKind {
                notify::WatcherKind::NullWatcher
            }
        }

        impl Drop for ReplacementWatcher {
            fn drop(&mut self) {
                self.closed.set(true);
            }
        }

        for initial in [true, false] {
            let temp = tempfile::tempdir()?;
            let base = temp.path().canonicalize()?;
            let root = base.join("repo");
            let replacement = base.join("replacement");
            fs::create_dir(&root)?;
            fs::create_dir(&replacement)?;
            fs::write(root.join("source.rs"), "pub fn initial() {}\n")?;
            fs::write(
                replacement.join("source.rs"),
                "pub fn replacement_target() {}\n",
            )?;
            let config = base.join("selected.toml");
            let root_value =
                toml::Value::String(root.to_str().ok_or("fixture root is not UTF-8")?.to_owned());
            fs::write(&config, format!("[project]\nroot = {root_value}\n"))?;
            let plan = ScanRuntimePlan::for_path(Some(&config), &root, None)?;
            let database = base.join("external.db");
            let mut store = open_atlas_store_for_project(&database, &plan.root)?;
            let options = SymbolBuildOptions::new(1_024, Some(1), Some(10));
            refresh_index(&mut store, &plan, &options)?;
            store.set_purpose(
                "source.rs",
                "Retain authored responsibility across source replacement",
                PurposeSource::Agent,
            )?;
            let identity = store.project_instance_id()?;
            let authored_revision = store.authored_purpose_revision()?;
            let publication = store.index_publication()?;
            let closed = Rc::new(Cell::new(false));
            let backend_closed = Rc::clone(&closed);
            let batches = Rc::new(Cell::new(0));
            let backend_batches = Rc::clone(&batches);
            let selected_root = root.clone();
            let retired = base.join("retired");
            let uncertain = base.join("λ-sibling");
            let mut waits = 0;
            let report = run_notify_watch_loop_with_backend(
                &mut store,
                &database,
                &plan,
                1,
                if initial { 1 } else { 2 },
                &options,
                move |handler| {
                    Ok(ReplacementWatcher {
                        handler,
                        root: selected_root,
                        retired,
                        uncertain,
                        initial,
                        batches: backend_batches,
                        closed: backend_closed,
                    })
                },
                &mut |duration| {
                    if duration != Duration::from_secs(1)
                        || closed.get()
                        || root.exists()
                        || waits != 0
                    {
                        return Err(CliError::InvalidInput(
                            "root recovery must wait once while native coverage remains owned"
                                .to_string(),
                        ));
                    }
                    let sampled = AtlasStore::open_read_only(&database)?;
                    if sampled.index_publication()? != publication {
                        return Err(CliError::InvalidInput(
                            "root gap changed the last complete publication".to_string(),
                        ));
                    }
                    fs::rename(&replacement, &root).map_err(|source| CliError::Io {
                        path: root.clone(),
                        source,
                    })?;
                    waits += 1;
                    Ok(())
                },
            )?;
            require_eq(&waits, &1, "one controlled source-root absence")?;
            require_eq(
                &report.mode.as_str(),
                &WATCH_MODE_NOTIFY,
                "native root recovery",
            )?;
            require_eq(
                &report.cycles,
                &if initial { 1 } else { 2 },
                "root recovery cycles",
            )?;
            require_eq(
                &store.project_instance_id()?,
                &identity,
                "replacement identity",
            )?;
            require_eq(
                &store.authored_purpose_revision()?,
                &authored_revision,
                "replacement authored revision",
            )?;
            let source = store
                .load_node_by_path("source.rs")?
                .ok_or("source disappeared")?;
            require_eq(
                &source.purpose.purpose.as_deref(),
                &Some("Retain authored responsibility across source replacement"),
                "replacement purpose",
            )?;
            require_eq(
                &store
                    .load_symbols(Some("source.rs"), None, 10)?
                    .iter()
                    .any(|symbol| symbol.name == "replacement_target"),
                &true,
                "replacement source publication",
            )?;
        }
        Ok(())
    }

    #[test]
    fn native_policy_overlap_hands_off_initial_and_later_work_through_real_polling()
    -> Result<(), Box<dyn Error>> {
        use std::cell::Cell;
        use std::rc::Rc;

        /// Deliver one callback from each controlled native registration batch.
        struct FenceWatcher {
            /// Actual runtime callback, including classification and bounded ingress.
            handler: NativeWatchEventHandler,
            /// Rechecks reported while each cold reconcile is in progress.
            uncertain: PathBuf,
            /// A queued source event starts the later branch after its quiet first capture.
            source: PathBuf,
            /// Quiet registration batches preceding sustained overlap.
            quiet_batches: usize,
            /// Completed native registration batches across the run.
            batches: Rc<Cell<usize>>,
            /// The polling owner must outlive native observer shutdown.
            closed: Rc<Cell<bool>>,
        }

        /// Canonical batch lifecycle whose commit delivers the controlled event.
        struct FencePaths<'a>(&'a mut FenceWatcher);

        impl notify::PathsMut for FencePaths<'_> {
            fn add(&mut self, _path: &Path, _mode: RecursiveMode) -> notify::Result<()> {
                Ok(())
            }

            fn remove(&mut self, _path: &Path) -> notify::Result<()> {
                Ok(())
            }

            fn commit(self: Box<Self>) -> notify::Result<()> {
                let batch = self.0.batches.get() + 1;
                self.0.batches.set(batch);
                if batch > 4 + self.0.quiet_batches {
                    return Err(notify::Error::generic(
                        "test stopped unbounded native reconciliation",
                    ));
                }
                let path = if batch > self.0.quiet_batches {
                    &self.0.uncertain
                } else {
                    &self.0.source
                };
                (self.0.handler)(Ok(Event::new(EventKind::Modify(
                    notify::event::ModifyKind::Data(notify::event::DataChange::Any),
                ))
                .add_path(path.clone())));
                Ok(())
            }
        }

        impl Watcher for FenceWatcher {
            fn new<F: notify::EventHandler>(_handler: F, _config: Config) -> notify::Result<Self> {
                Err(notify::Error::generic(
                    "controlled watcher requires its explicit event schedule",
                ))
            }

            fn watch(&mut self, _path: &Path, _mode: RecursiveMode) -> notify::Result<()> {
                Ok(())
            }

            fn unwatch(&mut self, _path: &Path) -> notify::Result<()> {
                Ok(())
            }

            fn paths_mut(&mut self) -> Box<dyn notify::PathsMut + '_> {
                Box::new(FencePaths(self))
            }

            fn kind() -> notify::WatcherKind {
                notify::WatcherKind::NullWatcher
            }
        }

        impl Drop for FenceWatcher {
            fn drop(&mut self) {
                self.closed.set(true);
            }
        }

        for initial in [true, false] {
            let temp = tempfile::tempdir()?;
            let base = temp.path().canonicalize()?;
            let root = base.join("repo");
            fs::create_dir(&root)?;
            let source = root.join("source.rs");
            fs::write(&source, "pub fn initial() {}\n")?;
            fs::write(root.join("README.md"), "# Watch responsibility\n")?;
            let root_value =
                toml::Value::String(root.to_str().ok_or("fixture root is not UTF-8")?.to_owned());
            let config = base.join("selected.toml");
            let config_prefix = format!("[project]\nroot = {root_value}\n[scan]\n");
            fs::write(
                &config,
                format!("{config_prefix}exclude_path_prefixes = []\n"),
            )?;
            let plan = ScanRuntimePlan::for_path(Some(&config), &root, Some(1_024))?;
            let database = root.join(".projectatlas/projectatlas.db");
            let mut store = open_atlas_store_for_project(&database, &plan.root)?;
            let options = SymbolBuildOptions::new(1_024, Some(1), None);
            refresh_index(&mut store, &plan, &options)?;
            store.set_purpose(
                "README.md",
                "Retain watch responsibility",
                PurposeSource::Agent,
            )?;
            let identity = store.project_instance_id()?;
            let revision = store.authored_purpose_revision()?;
            fs::write(root.join("ready.rs"), "pub fn ready() {}\n")?;
            let batches = Rc::new(Cell::new(0));
            let closed = Rc::new(Cell::new(false));
            let backend_batches = Rc::clone(&batches);
            let backend_closed = Rc::clone(&closed);
            let uncertain = base.join("λ-sibling");
            let backend_source = source.clone();
            let mut waits = 0;
            let expected_batches = if initial { 4 } else { 5 };
            let report = run_notify_watch_loop_with_backend(
                &mut store,
                &database,
                &plan,
                1,
                4,
                &options,
                move |handler| {
                    Ok(FenceWatcher {
                        handler,
                        uncertain,
                        source: backend_source,
                        quiet_batches: usize::from(!initial),
                        batches: backend_batches,
                        closed: backend_closed,
                    })
                },
                &mut |duration| {
                    if duration != Duration::from_secs(1)
                        || !closed.get()
                        || batches.get() != expected_batches
                    {
                        return Err(CliError::InvalidInput(
                            "polling began before bounded native reconciliation and shutdown"
                                .to_string(),
                        ));
                    }
                    if waits == 0 {
                        let sampled = AtlasStore::open_read_only(&database)?;
                        if sampled.load_node_by_path("ready.rs")?.is_none()
                            || sampled.load_node_by_path("later.rs")?.is_some()
                        {
                            return Err(CliError::InvalidInput(
                                "first polling capture lost pending native work".to_string(),
                            ));
                        }
                        fs::write(
                            &config,
                            format!("{config_prefix}exclude_path_prefixes = [\"source.rs\"]\n"),
                        )
                        .map_err(|source| CliError::Io {
                            path: config.clone(),
                            source,
                        })?;
                        let later = root.join("later.rs");
                        fs::write(&later, "pub fn later() {}\n").map_err(|source| {
                            CliError::Io {
                                path: later,
                                source,
                            }
                        })?;
                    }
                    waits += 1;
                    Ok(())
                },
            )?;
            require_eq(
                &report.mode.as_str(),
                &WATCH_MODE_POLLING,
                "automatic handoff mode",
            )?;
            require_eq(&report.cycles, &4, "automatic handoff total cycle budget")?;
            require_eq(
                &waits,
                &if initial { 3 } else { 2 },
                "remaining polling intervals",
            )?;
            require_eq(
                &report
                    .fallback_reason
                    .as_deref()
                    .is_some_and(|reason| reason.contains("bounded native refresh")),
                &true,
                "automatic handoff retained its bounded-overlap reason",
            )?;
            require_eq(
                &store.project_instance_id()?,
                &identity,
                "handoff project identity",
            )?;
            require_eq(
                &store.authored_purpose_revision()?,
                &revision,
                "handoff authored revision",
            )?;
            require_eq(
                &store.load_node_by_path("source.rs")?.is_none(),
                &true,
                "later policy applied",
            )?;
            require_eq(
                &store.load_node_by_path("later.rs")?.is_some(),
                &true,
                "later source applied",
            )?;
            let guide = store
                .load_node_by_path("README.md")?
                .ok_or("guide disappeared")?;
            require_eq(
                &guide.purpose.status,
                &PurposeStatus::Approved,
                "handoff guide approval",
            )?;
            require_eq(
                &guide.purpose.purpose.as_deref(),
                &Some("Retain watch responsibility"),
                "handoff guide purpose",
            )?;
        }
        Ok(())
    }

    #[test]
    fn polling_handoff_preserves_active_control_and_authored_state() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let source = temp.path().join("source.rs");
        fs::write(&source, "pub fn initial() {}\n")?;
        let plan = ScanRuntimePlan::for_path(None, temp.path(), Some(1_024))?;
        let mut store = open_atlas_store_for_project(
            &temp.path().join(".projectatlas/projectatlas.db"),
            &plan.root,
        )?;
        let options = SymbolBuildOptions::new(1_024, Some(1), None);
        refresh_index(&mut store, &plan, &options)?;
        store.set_purpose(
            "source.rs",
            "Retain source responsibility",
            PurposeSource::Agent,
        )?;
        let publication = store.index_publication()?;
        let identity = store.project_instance_id()?;
        let revision = store.authored_purpose_revision()?;
        let node = store.load_node_by_path("source.rs")?;
        fs::write(&source, "pub fn changed() {}\n")?;
        let cancelled = standalone_index_work_control();
        cancelled.cancel();
        let expired = IndexWorkControl::new(IndexCancellation::new(), Some(Duration::ZERO));
        for control in [cancelled, expired] {
            let result = run_polling_watch_loop_controlled(
                &mut store,
                &plan,
                0,
                1,
                &options,
                Some("native policy observation unavailable".to_string()),
                &control,
            );
            require_eq(
                &matches!(result, Err(CliError::IndexWork(_))),
                &true,
                "first polling sample renewed stopped native work",
            )?;
            require_eq(
                &store.index_publication()?,
                &publication,
                "stopped handoff publication",
            )?;
            require_eq(
                &store.load_node_by_path("source.rs")?,
                &node,
                "stopped handoff source",
            )?;
            require_eq(
                &store.project_instance_id()?,
                &identity,
                "stopped handoff identity",
            )?;
            require_eq(
                &store.authored_purpose_revision()?,
                &revision,
                "stopped handoff purposes",
            )?;
        }
        let report = run_polling_watch_loop_controlled(
            &mut store,
            &plan,
            0,
            1,
            &options,
            Some("native policy observation unavailable".to_string()),
            &standalone_index_work_control(),
        )?;
        require_eq(
            &report.mode.as_str(),
            &WATCH_MODE_POLLING,
            "polling handoff mode",
        )?;
        require_eq(&report.cycles, &1, "polling handoff cycles")?;
        require_eq(
            &store.project_instance_id()?,
            &identity,
            "successful handoff identity",
        )?;
        require_eq(
            &store.authored_purpose_revision()?,
            &revision,
            "successful handoff purposes",
        )?;
        let current = store.load_node_by_path("source.rs")?;
        require_eq(
            &current.as_ref().map(|node| node.purpose.status),
            &Some(PurposeStatus::Approved),
            "successful handoff approved purpose",
        )?;
        let source_changed = current.as_ref().map(|node| &node.node.content_hash)
            != node.as_ref().map(|node| &node.node.content_hash);
        require_eq(
            &source_changed,
            &true,
            "successful handoff did not reconcile source",
        )?;
        Ok(())
    }

    #[test]
    fn watch_work_failure_is_not_retried_with_a_new_polling_budget() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        fs::write(temp.path().join("source.rs"), "fn initial() {}\n")?;
        let plan = ScanRuntimePlan::for_path(None, temp.path(), Some(1_024))?;
        let mut store = open_atlas_store_for_project(
            &temp.path().join(".projectatlas/projectatlas.db"),
            &plan.root,
        )?;
        let options = SymbolBuildOptions::new(1_024, Some(1), None);
        refresh_index(&mut store, &plan, &options)?;
        let before = store.index_publication()?;
        fs::write(temp.path().join("source.rs"), "fn pending() {}\n")?;
        let result = run_watch_with_polling_fallback(&mut store, &plan, 0, 1, &options, |_| {
            Err(projectatlas_core::IndexWorkFailure::DeadlineExceeded {
                stage: IndexWorkStage::RepositoryTraversal,
            }
            .into())
        });
        require_eq(
            &matches!(result, Err(CliError::IndexWork(_))),
            &true,
            "typed deadline must propagate instead of starting polling",
        )?;
        require_eq(
            &store.index_publication()?,
            &before,
            "failure fallback published pending source",
        )?;
        Ok(())
    }

    #[test]
    fn directory_only_deletion_re_resolves_external_inbound_callers() -> Result<(), Box<dyn Error>>
    {
        let temp = tempfile::tempdir()?;
        let atlas_dir = temp.path().join(".projectatlas");
        let source_dir = temp.path().join("src");
        let removed_dir = source_dir.join("removed");
        fs::create_dir_all(&atlas_dir)?;
        fs::create_dir_all(&removed_dir)?;
        fs::write(
            source_dir.join("caller.rs"),
            "use crate::removed::target::target;\npub fn caller() { target(); }\n",
        )?;
        fs::write(removed_dir.join("target.rs"), "pub fn target() {}\n")?;

        let plan = ScanRuntimePlan::for_path(None, temp.path(), Some(1_024))?;
        let symbol_options = SymbolBuildOptions::new(1_024, Some(1), None);
        let mut store =
            open_atlas_store_for_project(&atlas_dir.join("projectatlas.db"), &plan.root)?;
        refresh_index(&mut store, &plan, &symbol_options)?;
        let before = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("initial publication missing"))?;
        require_caller_resolution(
            &store,
            "src/caller.rs",
            |resolution| matches!(resolution, RelationResolution::Resolved { .. }),
            "initial caller resolution",
        )?;

        fs::remove_dir_all(&removed_dir)?;
        let mut changes = WatchChangeSet::default();
        changes.paths.insert(removed_dir);
        refresh_index_for_changes(&mut store, &plan, &changes, &symbol_options)?;

        let after = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("replacement publication missing"))?;
        require_eq(
            &after.generation,
            &before
                .generation
                .checked_next()
                .ok_or_else(|| io::Error::other("test generation overflowed"))?,
            "directory deletion generation",
        )?;
        require_eq(
            &store.load_node_by_path("src/removed/target.rs")?.is_none(),
            &true,
            "deleted descendant node",
        )?;
        require_eq(
            &store
                .load_symbols(Some("src/removed/target.rs"), Some("target"), 10)?
                .is_empty(),
            &true,
            "deleted descendant symbol",
        )?;
        require_caller_resolution(
            &store,
            "src/caller.rs",
            |resolution| matches!(resolution, RelationResolution::Unresolved { .. }),
            "caller resolution after directory deletion",
        )?;
        Ok(())
    }

    fn require_caller_resolution(
        store: &AtlasStore,
        caller_path: &str,
        expected: impl FnOnce(&RelationResolution) -> bool,
        label: &str,
    ) -> Result<(), Box<dyn Error>> {
        let project = store
            .project_instance_id()?
            .ok_or_else(|| io::Error::other("project identity missing"))?;
        let caller_path = RepositoryNodePath::new(Path::new(caller_path))?;
        let caller_entities =
            store.repository_graph_entities_by_path(project, &caller_path, 100)?;
        let relations = store.repository_graph_relations(
            RepositoryGraphRelationQuery::Family {
                relation: GraphRelationKind::Legacy(RelationKind::Calls),
            },
            100,
        )?;
        let mut matching = relations.rows.iter().filter(|relation| {
            caller_entities
                .rows
                .iter()
                .any(|entity| entity.key() == relation.source())
        });
        let relation = matching
            .next()
            .ok_or_else(|| io::Error::other(format!("{label}: caller relation missing")))?;
        if matching.next().is_some() {
            return Err(io::Error::other(format!("{label}: multiple caller relations")).into());
        }
        if !expected(relation.resolution()) {
            return Err(io::Error::other(format!(
                "{label}: unexpected resolution {:?}",
                relation.resolution()
            ))
            .into());
        }
        Ok(())
    }

    #[test]
    fn purpose_curator_handoff_applies_one_stale_safe_batch() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("repository");
        fs::create_dir(&root)?;
        let database = temp.path().join("projectatlas.db");
        let mut store = AtlasStore::open_for_project(&database, &root)?;
        store.replace_scan(&[
            Node {
                path: "src/main.rs".to_string(),
                kind: NodeKind::File,
                parent_path: Some("src".to_string()),
                extension: Some(".rs".to_string()),
                language: Some("rust".to_string()),
                size_bytes: Some(12),
                mtime_ns: Some(10),
                content_hash: Some("hash-main".to_string()),
            },
            Node {
                path: "src/detail.rs".to_string(),
                kind: NodeKind::File,
                parent_path: Some("src".to_string()),
                extension: Some(".rs".to_string()),
                language: Some("rust".to_string()),
                size_bytes: Some(12),
                mtime_ns: Some(10),
                content_hash: Some("hash-detail".to_string()),
            },
        ])?;
        store.set_suggested_purpose("src/detail.rs", "Generated detail suggestion")?;
        let task = "runtime-purpose-curator";
        let page = purpose_curation_page(
            &store,
            &HealthQuery {
                start_index: 0,
                limit: 20,
                category: None,
                severity: Some(Severity::Warning),
                path_prefix: None,
                summary_only: false,
                scope: HealthScope::all(),
            },
            task,
        )?;
        require_eq(&page.actionable, &true, "actionable queue")?;
        require_eq(&page.items.len(), &2, "queue item count")?;
        require_eq(&page.task, &task.to_string(), "queue task")?;
        require_eq(
            &page
                .items
                .iter()
                .all(|item| item.classification == Some(ContentClassification::Opaque)),
            &true,
            "queue file classifications",
        )?;
        let requests = page
            .items
            .iter()
            .map(|item| PurposeReviewRequest {
                path: item.path.clone(),
                purpose: Some(format!("Reviewed purpose for {}", item.path)),
                confirm_existing: false,
                task: Some(page.task.clone()),
                work_key: Some(item.work_key.clone()),
                state_token: Some(item.state_token.clone()),
            })
            .collect::<Vec<_>>();
        let handoff = purpose_curator_handoff(page);
        require_eq(
            &handoff.execution_owner,
            &"agent_host",
            "host-owned execution",
        )?;
        require_eq(
            &handoff.server_started_curator,
            &false,
            "no server-started curator",
        )?;
        require_eq(
            &handoff.recommended_subagent_reasoning,
            &PURPOSE_CURATOR_RECOMMENDED_REASONING,
            "lowest reliable host-supported reasoning",
        )?;
        require_eq(
            &handoff.instructions.first().is_some_and(|instruction| {
                instruction.contains("lowest reliable reasoning and cost tier the host supports")
            }),
            &true,
            "purpose handoff omitted the reliable reasoning and cost qualification",
        )?;
        require_eq(&handoff.main_agent_fallback, &true, "main-agent fallback")?;

        let mixed = vec![
            requests[0].clone(),
            PurposeReviewRequest {
                path: requests[1].path.clone(),
                purpose: Some("Explicit correction must stay separate".to_string()),
                confirm_existing: false,
                task: None,
                work_key: None,
                state_token: None,
            },
        ];
        match review_purposes(&store, &mixed, true) {
            Err(CliError::InvalidInput(_)) => {}
            Err(error) => {
                return Err(io::Error::other(format!(
                    "mixed purpose batch returned the wrong error: {error}"
                ))
                .into());
            }
            Ok(_) => return Err(io::Error::other("mixed purpose batch was accepted").into()),
        }
        let mut partial = requests[1].clone();
        partial.state_token = None;
        match review_purposes(&store, &[requests[0].clone(), partial], true) {
            Err(CliError::InvalidInput(_)) => {}
            Err(error) => {
                return Err(io::Error::other(format!(
                    "partial conditional batch returned the wrong error: {error}"
                ))
                .into());
            }
            Ok(_) => {
                return Err(io::Error::other("partial conditional batch was accepted").into());
            }
        }
        drop(store);
        store = AtlasStore::open_for_project(&database, &root)?;
        let unchanged =
            store.load_nodes_by_paths(&["src/main.rs".to_string(), "src/detail.rs".to_string()])?;
        require_eq(
            &unchanged.iter().all(|node| !node.purpose.agent_reviewed()),
            &true,
            "rejected batch left every purpose unapproved after reopen",
        )?;

        let applied = review_purposes(&store, &requests, true)?;
        require_eq(&applied.changed, &2, "conditional batch changed count")?;
        require_eq(&applied.conflicts, &0, "conditional batch conflicts")?;
        require_eq(
            &applied
                .items
                .iter()
                .all(|item| item.classification == Some(ContentClassification::Opaque)),
            &true,
            "purpose review classifications",
        )?;
        require_eq(
            &applied
                .items
                .iter()
                .all(|item| item.action == PurposeReviewAction::Review),
            &true,
            "conditional batch actions",
        )?;

        let repeated = review_purposes(&store, &requests, true)?;
        require_eq(&repeated.changed, &0, "accepted repeat changed count")?;
        require_eq(&repeated.conflicts, &2, "accepted repeat conflicts")?;
        require_eq(
            &repeated
                .items
                .iter()
                .all(|item| item.action == PurposeReviewAction::Accepted),
            &true,
            "accepted repeat actions",
        )?;
        let empty = purpose_curation_page(
            &store,
            &HealthQuery {
                start_index: 0,
                limit: 20,
                category: None,
                severity: Some(Severity::Warning),
                path_prefix: None,
                summary_only: false,
                scope: HealthScope::all(),
            },
            task,
        )?;
        require_eq(&empty.actionable, &false, "accepted queue is quiet")?;

        let correction = review_purposes(
            &store,
            &[PurposeReviewRequest {
                path: "src/main.rs".to_string(),
                purpose: Some("Explicit corrected purpose".to_string()),
                confirm_existing: false,
                task: None,
                work_key: None,
                state_token: None,
            }],
            true,
        )?;
        require_eq(
            &correction.items[0].action,
            &PurposeReviewAction::Review,
            "explicit correction action",
        )?;
        let corrected = store
            .load_node_by_path("src/main.rs")?
            .ok_or_else(|| io::Error::other("corrected runtime path disappeared"))?;
        require_eq(
            &corrected.purpose.purpose.as_deref(),
            &Some("Explicit corrected purpose"),
            "explicit correction value",
        )?;
        Ok(())
    }

    #[test]
    fn purpose_review_admission_bounds_input_and_prevents_partial_apply()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("repository");
        fs::create_dir(&root)?;
        let database = temp.path().join("projectatlas.db");
        let mut store = AtlasStore::open_for_project(&database, &root)?;
        store.replace_scan(&[
            Node {
                path: "src/first.rs".to_string(),
                kind: NodeKind::File,
                parent_path: Some("src".to_string()),
                extension: Some(".rs".to_string()),
                language: Some("rust".to_string()),
                size_bytes: Some(12),
                mtime_ns: Some(10),
                content_hash: Some("hash-first".to_string()),
            },
            Node {
                path: "src/second.rs".to_string(),
                kind: NodeKind::File,
                parent_path: Some("src".to_string()),
                extension: Some(".rs".to_string()),
                language: Some("rust".to_string()),
                size_bytes: Some(12),
                mtime_ns: Some(10),
                content_hash: Some("hash-second".to_string()),
            },
        ])?;
        store.set_suggested_purpose("src/first.rs", "Generated first purpose")?;
        store.set_purpose(
            "src/second.rs",
            &"x".repeat(MAX_PURPOSE_REVIEW_FIELD_BYTES + 1),
            PurposeSource::Imported,
        )?;

        let valid_first = PurposeReviewRequest {
            path: "src/first.rs".to_string(),
            purpose: Some("Reviewed café λ purpose".to_string()),
            confirm_existing: false,
            task: None,
            work_key: None,
            state_token: None,
        };
        let oversized_report = PurposeReviewRequest {
            path: "src/second.rs".to_string(),
            purpose: None,
            confirm_existing: true,
            task: None,
            work_key: None,
            state_token: None,
        };
        let Err(error) = review_purposes(&store, &[valid_first.clone(), oversized_report], true)
        else {
            return Err(io::Error::other(
                "oversized retained report field was accepted before apply",
            )
            .into());
        };
        require_eq(
            &error
                .to_string()
                .contains("purpose review report field purpose"),
            &true,
            "oversized report field error",
        )?;
        let unchanged = store
            .load_node_by_path("src/first.rs")?
            .ok_or_else(|| io::Error::other("first review fixture disappeared"))?;
        require_eq(
            &unchanged.purpose.agent_reviewed(),
            &false,
            "report admission failure prevented partial apply",
        )?;

        let oversized_field = PurposeReviewRequest {
            purpose: Some("x".repeat(MAX_PURPOSE_REVIEW_FIELD_BYTES + 1)),
            ..valid_first.clone()
        };
        let Err(error) = review_purposes(&store, &[oversized_field], true) else {
            return Err(io::Error::other("oversized request field passed admission").into());
        };
        require_eq(
            &error.to_string().contains("field purpose"),
            &true,
            "oversized input field error",
        )?;

        let too_many = vec![valid_first.clone(); MAX_PURPOSE_CURATION_BATCH_ROWS + 1];
        let Err(error) = review_purposes(&store, &too_many, true) else {
            return Err(io::Error::other("oversized request count passed admission").into());
        };
        require_eq(
            &error.to_string().contains("maximum is 200"),
            &true,
            "oversized item count error",
        )?;

        let aggregate = (0..9)
            .map(|index| PurposeReviewRequest {
                path: format!("src/{index}.rs"),
                purpose: Some("x".repeat(MAX_PURPOSE_REVIEW_FIELD_BYTES)),
                confirm_existing: false,
                task: None,
                work_key: None,
                state_token: None,
            })
            .collect::<Vec<_>>();
        let Err(error) = review_purposes(&store, &aggregate, false) else {
            return Err(io::Error::other("oversized aggregate request passed admission").into());
        };
        require_eq(
            &error.to_string().contains("aggregate string bytes"),
            &true,
            "oversized aggregate input error",
        )?;

        let preview = review_purposes(&store, &[valid_first], false)?;
        require_eq(
            &preview.items[0].purpose,
            &"Reviewed café λ purpose".to_string(),
            "UTF-8 purpose compatibility",
        )?;
        require_eq(
            &render_purpose_review_report(&preview).contains("Reviewed café λ purpose"),
            &true,
            "UTF-8 TOON compatibility",
        )?;
        Ok(())
    }

    #[test]
    fn indexed_navigation_read_rejects_stale_or_oversized_source_before_allocation()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("repository");
        let source_dir = root.join("src");
        fs::create_dir_all(&source_dir)?;
        let source = source_dir.join("large.rs");
        fs::File::create(&source)?.set_len(MAX_INDEXED_NAVIGATION_SOURCE_BYTES + 1)?;
        let database = temp.path().join("projectatlas.db");
        let mut store = AtlasStore::open_for_project(&database, &root)?;
        store.replace_scan(&[Node {
            path: "src/large.rs".to_string(),
            kind: NodeKind::File,
            parent_path: Some("src".to_string()),
            extension: Some(".rs".to_string()),
            language: Some("rust".to_string()),
            size_bytes: Some(MAX_INDEXED_NAVIGATION_SOURCE_BYTES + 1),
            mtime_ns: Some(10),
            content_hash: Some("unused-oversized-hash".to_string()),
        }])?;

        let Err(error) = read_indexed_file_content(&store, "src/large.rs") else {
            return Err(
                io::Error::other("oversized indexed source was allocated and accepted").into(),
            );
        };
        let CliError::VerificationIncomplete(details) = error else {
            return Err(io::Error::other("oversized source returned the wrong error type").into());
        };
        require_eq(
            &details.reason,
            &IndexVerificationReason::SourceTooLarge,
            "oversized source reason",
        )?;

        fs::File::create(&source)?.set_len(1)?;
        let Err(error) = read_indexed_file_content(&store, "src/large.rs") else {
            return Err(io::Error::other("changed source size did not require refresh").into());
        };
        let CliError::RefreshRequired(details) = error else {
            return Err(
                io::Error::other("changed source size returned the wrong error type").into(),
            );
        };
        require_eq(
            &details.reason,
            &IndexRefreshReason::SourceChanged,
            "changed source size reason",
        )?;
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn extended_windows_watch_roots_keep_deleted_paths_in_scope() -> Result<(), Box<dyn Error>> {
        let root = Path::new(r"\\?\C:\repo");
        let deleted = Path::new(r"C:\repo\src\deleted.rs");
        require_eq(
            &normalized_deleted_path(root, deleted)?,
            &Some("src/deleted.rs".to_string()),
            "extended root deleted path",
        )?;
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn notify_events_normalize_unicode_paths_against_extended_windows_roots()
    -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let source_dir = temp.path().join("src");
        fs::create_dir(&source_dir)?;
        let deleted = source_dir.join("Über.rs");
        fs::write(&deleted, "pub fn before() {}\n")?;
        fs::remove_file(&deleted)?;

        let root_text = temp
            .path()
            .to_str()
            .ok_or_else(|| io::Error::other("temporary path is not UTF-8"))?;
        let extended_root = if root_text.starts_with(r"\\?\") {
            temp.path().to_path_buf()
        } else {
            PathBuf::from(format!(r"\\?\{root_text}"))
        };
        let event = Event::new(EventKind::Remove(notify::event::RemoveKind::File))
            .add_path(deleted.clone());
        let changes = notify_event_changes(&extended_root, &ScanOptions::default(), &event);

        require_eq(
            &changes.paths.contains(&deleted),
            &true,
            "native Unicode watcher path",
        )?;
        require_eq(
            &changes.requires_full_scan,
            &false,
            "source removal full-scan policy",
        )?;
        require_eq(
            &normalized_deleted_path(&extended_root, &deleted)?,
            &Some("src/Über.rs".to_string()),
            "normalized Unicode deleted path",
        )?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn notify_events_preserve_native_backslash_paths_on_unix() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let source = temp.path().join(r"src\generated.rs");
        fs::write(&source, "pub fn generated() {}\n")?;
        let event = Event::new(EventKind::Modify(notify::event::ModifyKind::Data(
            notify::event::DataChange::Content,
        )))
        .add_path(source.clone());

        let changes = notify_event_changes(temp.path(), &ScanOptions::default(), &event);

        require_eq(
            &changes.paths,
            &HashSet::from([source]),
            "native Unix watcher paths",
        )?;
        Ok(())
    }

    fn runtime_pdf_fixture() -> Vec<u8> {
        let objects = [
            b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".as_slice(),
            b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".as_slice(),
            b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n".as_slice(),
            b"4 0 obj\n<< /Length 42 >>\nstream\nBT /F1 12 Tf 72 720 Td (Runtime PDF) Tj ET\nendstream\nendobj\n".as_slice(),
            b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".as_slice(),
        ];
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for object in objects {
            offsets.push(pdf.len());
            pdf.extend_from_slice(object);
        }
        let xref = pdf.len();
        pdf.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
        pdf.extend_from_slice(b"0000000000 65535 f \n");
        for offset in offsets {
            pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        pdf
    }

    #[test]
    fn document_input_does_not_consume_retained_text_capacity() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let pdf = runtime_pdf_fixture();
        let mut nodes = Vec::new();
        for (path, language, bytes) in [
            ("seed.txt", "text", b"seed".as_slice()),
            ("guide.pdf", "pdf", pdf.as_slice()),
        ] {
            fs::write(temp.path().join(path), bytes)?;
            nodes.push(Node {
                path: path.to_owned(),
                kind: NodeKind::File,
                parent_path: None,
                extension: None,
                language: Some(language.to_owned()),
                size_bytes: Some(bytes.len() as u64),
                mtime_ns: Some(1),
                content_hash: Some(blake3::hash(bytes).to_hex().to_string()),
            });
        }
        let control = standalone_index_work_control();
        for known_size in [true, false] {
            nodes[1].size_bytes = known_size.then_some(pdf.len() as u64);
            let mut rows = indexed_file_texts_for_nodes_with_limit(
                temp.path(),
                &nodes,
                TextIndexOptions::new(64),
                15,
                &control,
            )?;
            if rows.len() != 2
                || rows[1].text.as_ref().map(|text| text.content.as_str()) != Some("Runtime PDF")
            {
                return Err(
                    io::Error::other("document input consumed retained-text capacity").into(),
                );
            }
            let scratch = rows[1]
                .document
                .as_ref()
                .ok_or_else(|| io::Error::other("missing document evidence"))?
                .retained_bytes() as u64;
            let limits = document_symbol_limits(&mut rows, 128)?;
            require_eq(
                &limits.output_bytes,
                &(MAX_PUBLICATION_STAGING_BYTES - 128 - scratch),
                "symbol phase reserves retained facts",
            )?;
            let tight = document_symbol_limits(&mut rows, MAX_PUBLICATION_STAGING_BYTES - 15)?;
            require_eq(
                &tight.output_bytes,
                &15,
                "tight staging drops optional evidence",
            )?;
            require_eq(
                &rows[1].document.is_none(),
                &true,
                "released document scratch",
            )?;
            if !matches!(
                indexed_file_texts_for_nodes_with_limit(
                    temp.path(),
                    &nodes,
                    TextIndexOptions::new(64),
                    14,
                    &control,
                ),
                Err(CliError::IndexWork(
                    IndexWorkFailure::ResourceLimitExceeded {
                        stage: IndexWorkStage::TextIndex,
                        resource: IndexWorkResource::TextBytes,
                        ..
                    }
                ))
            ) {
                return Err(io::Error::other(
                    "extracted document text exceeded retained-text capacity",
                )
                .into());
            }
        }
        Ok(())
    }

    #[test]
    fn document_text_staging_preserves_typed_resource_refusal() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let maximum = projectatlas_symbols::MAX_DOCUMENT_COMPRESSED_BYTES;
        let mut bytes = vec![b' '; maximum + 1];
        bytes[..5].copy_from_slice(b"%PDF-");
        fs::write(temp.path().join("oversized.pdf"), &bytes)?;
        let node = Node {
            path: "oversized.pdf".to_owned(),
            kind: NodeKind::File,
            parent_path: None,
            extension: Some(".pdf".to_owned()),
            language: Some("pdf".to_owned()),
            size_bytes: Some(bytes.len() as u64),
            mtime_ns: Some(1),
            content_hash: Some(blake3::hash(&bytes).to_hex().to_string()),
        };
        let result = indexed_file_texts_for_nodes(
            temp.path(),
            &[node],
            TextIndexOptions::new(MAX_SYMBOL_FILE_BYTES),
        );
        let Err(error) = result else {
            return Err(io::Error::other("oversized document was accepted").into());
        };
        let CliError::Document(failure) = &error else {
            return Err(io::Error::other(format!(
                "document resource refusal lost its type: {error:?}"
            ))
            .into());
        };
        require_eq(
            &serde_json::to_value(failure.detail())?,
            &serde_json::json!({
                "path": "oversized.pdf",
                "stage": "text_index",
                "reason": "resource_limit",
                "resource": "source_bytes",
                "document_limit": "input_bytes",
                "maximum": maximum,
                "observed": bytes.len(),
            }),
            "exact oversized document diagnostic",
        )?;
        require_eq(
            &incremental_refresh_needs_full(&error),
            &false,
            "a file-specific input limit must not retry as aggregate source-budget exhaustion",
        )
    }

    #[test]
    fn document_bytes_reach_text_and_symbol_publication_paths() -> Result<(), Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("guide.pdf");
        let bytes = runtime_pdf_fixture();
        fs::write(&path, &bytes)?;
        let node = Node {
            path: "guide.pdf".to_owned(),
            kind: NodeKind::File,
            parent_path: None,
            extension: Some(".pdf".to_owned()),
            language: Some("pdf".to_owned()),
            size_bytes: Some(bytes.len() as u64),
            mtime_ns: Some(1),
            content_hash: Some(blake3::hash(&bytes).to_hex().to_string()),
        };
        let rows = indexed_file_texts_for_nodes(
            temp.path(),
            std::slice::from_ref(&node),
            TextIndexOptions::new(projectatlas_symbols::MAX_DOCUMENT_OUTPUT_BYTES as u64),
        )?;
        require_eq(&rows.len(), &1, "document text row count")?;
        require_eq(
            &rows[0].text.as_ref().map(|text| text.content.as_str()),
            &Some("Runtime PDF"),
            "document text content",
        )?;
        let mut job = SymbolParseJob {
            path: node.path,
            native_path: path.clone(),
            expected_content_hash: node.content_hash.unwrap_or_default(),
            language: node.language,
            fallback_summary: None,
            purpose_needs_suggestion: true,
        };
        let options = SymbolBuildOptions::new(
            projectatlas_symbols::MAX_DOCUMENT_OUTPUT_BYTES as u64,
            Some(1),
            None,
        );
        let control = standalone_index_work_control();
        let SymbolParseOutcome::Parsed(parsed) = parse_symbol_job(&job, &options, Instant::now())
        else {
            return Err(io::Error::other("document symbol job did not parse").into());
        };
        let text = rows[0]
            .text
            .as_ref()
            .ok_or_else(|| io::Error::other("no text"))?;
        let verified = Some((text, rows[0].document.as_deref()));
        fs::remove_file(path)?;
        let SymbolParseOutcome::Parsed(reused) =
            parse_symbol_job_with_staged_text_controlled(&job, &options, &control, verified)
        else {
            return Err(io::Error::other("document was reopened despite matching evidence").into());
        };
        require_eq(
            &serde_json::to_value(&reused.graph)?,
            &serde_json::to_value(&parsed.graph)?,
            "document graph reuse",
        )?;
        require_eq(&reused.summary, &parsed.summary, "document summary reuse")?;
        require_eq(
            &reused.purpose_suggestion,
            &parsed.purpose_suggestion,
            "document purpose reuse",
        )?;
        job.expected_content_hash = "stale".into();
        require_eq(
            &matches!(
                parse_symbol_job_with_staged_text_controlled(&job, &options, &control, verified),
                SymbolParseOutcome::Io { .. }
            ),
            &true,
            "different document bytes require independent extraction",
        )?;
        require_eq(&parsed.graph.symbols.len(), &1, "document symbol count")?;
        require_eq(
            &parsed.graph.symbols[0]
                .signature
                .contains("pdf:page=1;text-span="),
            &true,
            "document locator persisted in graph symbol",
        )?;
        Ok(())
    }

    #[test]
    fn document_coverage_marker_does_not_use_publication_symbol_budget()
    -> Result<(), Box<dyn Error>> {
        let facts = projectatlas_symbols::DocumentFacts {
            format: projectatlas_symbols::DocumentFormat::Docx,
            text: "Hello".to_owned(),
            facts: vec![projectatlas_symbols::DocumentFact {
                text: "Hello".to_owned(),
                locator: projectatlas_symbols::DocumentLocator::Docx {
                    part: "word/document.xml".to_owned(),
                    paragraph: 1,
                    run: 1,
                    text_start: 0,
                    text_end: 5,
                },
                line_start: 1,
                line_end: 1,
            }],
            symbols: Vec::new(),
            completeness: projectatlas_symbols::DocumentCompleteness::Partial {
                gaps: vec![projectatlas_symbols::DocumentCoverageGap::UnexaminedStory],
            },
            provenance: projectatlas_symbols::DocumentParserProvenance::QuickXml,
        };
        let temp = tempfile::tempdir()?;
        let path = "guide.docx";
        let job = SymbolParseJob {
            path: path.into(),
            native_path: temp.path().join(path),
            expected_content_hash: "verified".into(),
            language: None,
            fallback_summary: None,
            purpose_needs_suggestion: false,
        };
        let text = IndexedFileText {
            path: path.into(),
            content: facts.text.clone(),
            content_hash: Some(job.expected_content_hash.clone()),
            byte_count: facts.text.len(),
            line_count: 1,
        };
        let options = SymbolBuildOptions::new(1024, Some(1), None);
        let mut wrong = facts.clone();
        wrong.format = projectatlas_symbols::DocumentFormat::Pdf;
        let parse = |control: &IndexWorkControl, evidence| {
            parse_symbol_job_with_staged_text_controlled(
                &job,
                &options,
                control,
                Some((&text, evidence)),
            )
        };
        let control = standalone_index_work_control();
        let SymbolParseOutcome::Parsed(mut parsed) = parse(&control, Some(&facts)) else {
            return Err(io::Error::other("partial DOCX evidence was not reused").into());
        };
        require_eq(
            &serde_json::to_value(&parsed.graph)?,
            &serde_json::to_value(facts.symbol_graph(path, None))?,
            "partial DOCX reuse preserves exact coverage",
        )?;
        require_eq(
            &parsed.graph.symbols.len(),
            &2,
            "one block and one coverage marker",
        )?;
        let cancel = IndexCancellation::new();
        cancel.cancel();
        require_eq(
            &matches!(
                parse(&IndexWorkControl::new(cancel, None), Some(&facts)),
                SymbolParseOutcome::IndexWork(IndexWorkFailure::Cancelled { .. })
            ),
            &true,
            "document reuse honors cancellation",
        )?;
        for missing in [None, Some(&wrong)] {
            require_eq(
                &matches!(parse(&control, missing), SymbolParseOutcome::Io { .. }),
                &true,
                "missing or wrong-format evidence requires original source",
            )?;
        }
        let with_marker = symbol_parse_output_bytes(&parsed);
        require_eq(
            &graph_projection::navigable_symbol_count(&parsed.graph),
            &1,
            "only the real document block uses a symbol row",
        )?;
        parsed.graph.symbols.pop();
        require_eq(
            &with_marker,
            &symbol_parse_output_bytes(&parsed),
            "coverage marker used publication output bytes",
        )?;
        Ok(())
    }

    #[test]
    fn empty_document_refresh_discards_previous_summary() -> Result<(), Box<dyn Error>> {
        let bytes = runtime_pdf_fixture();
        let mut job = SymbolParseJob {
            path: "guide.pdf".to_owned(),
            native_path: PathBuf::from("guide.pdf"),
            expected_content_hash: String::new(),
            language: Some("pdf".to_owned()),
            fallback_summary: None,
            purpose_needs_suggestion: true,
        };
        let options = SymbolBuildOptions::new(
            projectatlas_symbols::MAX_DOCUMENT_OUTPUT_BYTES as u64,
            Some(1),
            None,
        );
        let control = standalone_index_work_control();
        let SymbolParseOutcome::Parsed(previous) =
            parse_document_symbol_job(&job, &bytes, &options, &control)
        else {
            return Err(io::Error::other("document did not parse").into());
        };
        require_eq(&previous.graph.symbols.len(), &1, "previous document block")?;
        require_eq(
            &previous.summary.contains("Runtime PDF"),
            &true,
            "literal document summary",
        )?;
        require_eq(
            &previous
                .purpose_suggestion
                .as_deref()
                .unwrap_or_default()
                .contains("Runtime PDF"),
            &true,
            "literal document purpose suggestion",
        )?;
        job.fallback_summary = Some(previous.summary);
        let empty = String::from_utf8(bytes)?.replace("Runtime PDF", "           ");
        let SymbolParseOutcome::Parsed(current) =
            parse_document_symbol_job(&job, empty.as_bytes(), &options, &control)
        else {
            return Err(io::Error::other("empty document did not parse").into());
        };
        require_eq(&current.graph.symbols.len(), &0, "empty document blocks")?;
        require_eq(
            &current.summary.contains("Runtime PDF"),
            &false,
            "removed document text",
        )?;
        require_eq(
            &current.summary.contains("document-block-1"),
            &false,
            "summary must discard removed document blocks",
        )?;
        require_eq(
            &current
                .purpose_suggestion
                .as_deref()
                .unwrap_or_default()
                .contains("document-block-1"),
            &false,
            "suggested purpose must discard removed document blocks",
        )?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn notify_events_preserve_non_utf8_worktree_root_identity() -> Result<(), Box<dyn Error>> {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let temp = tempfile::tempdir()?;
        let root = temp
            .path()
            .join(OsString::from_vec(b"worktree-root-\xff".to_vec()));
        let source = root.join("src").join("generated.rs");
        fs::create_dir_all(
            source
                .parent()
                .ok_or_else(|| io::Error::other("watch source has no parent"))?,
        )?;
        fs::write(&source, "pub fn generated() {}\n")?;
        let event = Event::new(EventKind::Modify(notify::event::ModifyKind::Data(
            notify::event::DataChange::Content,
        )))
        .add_path(source.clone());

        let changes = notify_event_changes(&root, &ScanOptions::default(), &event);

        require_eq(
            &changes.paths,
            &HashSet::from([source.clone()]),
            "non-UTF-8 worktree-root watcher path",
        )?;
        require_eq(
            &normalized_deleted_path(&root, &source)?,
            &Some("src/generated.rs".to_string()),
            "non-UTF-8 worktree-root relative watcher path",
        )?;
        Ok(())
    }

    /// Require a test condition without relying on a crate-level test helper.
    #[cfg(unix)]
    fn require_condition(condition: bool, label: &str) -> Result<(), Box<dyn Error>> {
        if condition {
            Ok(())
        } else {
            Err(io::Error::other(label).into())
        }
    }

    /// Require equal test values without panicking from a fallible test.
    fn require_eq<T>(actual: &T, expected: &T, label: &str) -> Result<(), Box<dyn Error>>
    where
        T: Debug + PartialEq,
    {
        if actual == expected {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "{label} mismatch: expected {expected:?}, got {actual:?}"
            ))
            .into())
        }
    }
}
