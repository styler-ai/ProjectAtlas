//! Purpose: Validate CLI, MCP, graph, document, and language navigation contracts.
#![allow(unused_imports)]

mod support;
use assert_cmd::Command;
use predicates::prelude::*;
#[cfg(feature = "optional-parser-supervisor")]
use projectatlas_cli::optional_parser_lifecycle::OPTIONAL_PARSER_PACK_SELECTION_POLICY_PATH;
#[cfg(all(debug_assertions, feature = "optional-parser-supervisor"))]
use projectatlas_cli::optional_parser_lifecycle::OptionalParserPackLifecycle;
#[cfg(all(debug_assertions, feature = "optional-parser-supervisor"))]
use projectatlas_cli::parser_supervisor::{
    ParserSupervisorError, install_currentness_test_hook, install_pre_spawn_test_hook,
};
#[cfg(all(debug_assertions, feature = "optional-parser-supervisor"))]
use projectatlas_core::IndexCancellation;
use projectatlas_core::graph::{
    Completeness, ConfidenceClass, CoverageRecord, CoverageScope, CoverageState, EntitySelector,
    ExtendedRelationKind, ExternalSelector, GraphEntity, GraphIdentityField,
    GraphIdentityRejection, GraphIdentityRejectionReason, GraphIdentityText, GraphLimitKind,
    GraphLimits, GraphRelationKind, LogicalRelation, PackageSelector, RelationResolution,
    RepositoryFilePath, RepositoryNodePath, SourceSpan,
};
use projectatlas_core::language::{BROAD_SOURCE_EXTENSIONS, detect_language_for_path};
#[cfg(all(
    debug_assertions,
    feature = "optional-parser-supervisor",
    target_os = "linux"
))]
use projectatlas_core::optional_parser_pack::OPTIONAL_PARSER_PACK_PROJECTATLAS_VERSION;
#[cfg(feature = "optional-parser-supervisor")]
use projectatlas_core::optional_parser_pack::{
    OPTIONAL_PARSER_PACK_ID, OPTIONAL_PARSER_PACK_MANIFEST_MAX_BYTES,
    OPTIONAL_PARSER_PACK_MAX_ARCHIVE_BYTES, OPTIONAL_PARSER_PACK_MAX_EXPANDED_BYTES,
    OPTIONAL_PARSER_PACK_MAX_FILE_BYTES, OPTIONAL_PARSER_PACK_MAX_FILE_ENTRIES, PackRelativePath,
};
#[cfg(all(debug_assertions, feature = "optional-parser-supervisor"))]
use projectatlas_core::optional_parser_protocol::{PARSER_MAX_OUTPUT_BYTES, ParserRequestLimits};
use projectatlas_core::relation_capabilities::{RELATION_FAMILY_CAPABILITIES, RelationFamilyState};
use projectatlas_core::symbols::{
    CodeSymbol, ParserKind, RelationKind, SymbolGraph, SymbolKind, SymbolRelation,
};
use projectatlas_core::telemetry::{
    READ_AVOIDANCE_CONFIDENCE_MODELED, READ_AVOIDANCE_SCOPE,
    TOKEN_AVERAGE_POLICY_OVERFLOW_EVIDENCE, TOKEN_BASELINE_DIRECTORY_WALK, usage_from_estimates,
};
use projectatlas_core::{NodeKind, PurposeSource, normalize_native_path_display};
use projectatlas_db::{
    AtlasStore, HealthResolution, IndexedFileText, PlannerStatisticsPolicy, PlannerStatisticsState,
    RepositoryGraphRelationQuery, TelemetryCheckpointState,
};
use projectatlas_fs::{FsError, ScanOptions, scan_repo};
use ratatui::buffer::CellWidth;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
#[cfg(any(windows, feature = "optional-parser-supervisor"))]
use std::ffi::OsStr;
#[cfg(all(target_os = "macos", feature = "optional-parser-supervisor"))]
use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, BufRead, BufReader, Write as IoWrite};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command as StdCommand, Stdio};
use std::sync::mpsc::{self, Receiver};
#[cfg(all(debug_assertions, feature = "optional-parser-supervisor"))]
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::{Duration, Instant};
use support::{
    McpDatabaseSnapshot, assert_planted_community_values, complete_mcp_test_after_shutdown,
    git_command_for_root, json_at, json_community_values, json_summary_command,
    mcp_contract_executable, mcp_database_snapshot, mcp_tool_text, require_json_array_len,
    require_json_bool, require_json_contains, require_json_string, require_json_usize,
    require_json_usize_at_least, require_json_usize_greater_than, run_mcp_stdio,
    run_mcp_stdio_with_env, sha256_hex, sqlite_table_digests, workspace_root,
};
use yaml_rust2::{Yaml, YamlLoader};
use zip::ZipWriter;
use zip::write::SimpleFileOptions as FileOptions;

const TEST_REPO_DIR: &str = "repo";
const EXTERNAL_POLICY_RULES_FILE: &str = "rules";
const EXTERNAL_PROJECT_CONFIGURATION_FILE: &str = "external.toml";
const UNICODE_SOURCE_ROOT_DIRECTORY: &str = "π-source-root";
const XDG_CONFIGURATION_DIRECTORY: &str = "xdg";

const OBSERVED_SOURCE_PATH: &str = "source.rs";
const OBSERVED_DOCUMENT_TARGET_PATH: &str = "target.rs";
const EXTERNAL_DATABASE_FILE_NAME: &str = "external.db";
const PROJECT_DATABASE_PATH: &str = ".projectatlas/projectatlas.db";

const SRC_DIR_NAME: &str = "src";
const ARCHITECTURE_CATALOG_FILE: &str = "atlas.architecture.json";

const TESTS_DIR_NAME: &str = "tests";

const GUIDE_MD_PATH: &str = "docs/guide.md";

const INSTALLER_RS_FILE_NAME: &str = "installer.rs";

const LIB_RS_FILE_NAME: &str = "lib.rs";

const COMPOSER_JSON_FILE_NAME: &str = "composer.json";

const GIT_DIR_NAME: &str = ".git";

const ATLAS_DIR_NAME: &str = ".projectatlas";

const TS_CONFIG_FILE_NAME: &str = "tsconfig.json";

const CARGO_LOCK_FILE_NAME: &str = "Cargo.lock";

const AGENT_EFFICIENCY_BENCHMARK_PATH: &str =
    "../../docs/benchmarks/v0.4-agent-navigation-results.json";

const AGENT_EFFICIENCY_PARTIAL_FILE: &str = "partial.json";

/// Run bounded JSON analysis continuation pages until the response is complete.
fn run_json_analysis_to_completion(
    repo: &Path,
    base_args: &[String],
) -> Result<Vec<Value>, Box<dyn Error>> {
    let mut args = base_args.to_vec();
    let mut pages = Vec::new();
    for _ in 0..8 {
        let output = Command::cargo_bin("projectatlas")?
            .current_dir(repo)
            .env("PROJECTATLAS_NO_TELEMETRY", "1")
            .args(&args)
            .output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "JSON analysis continuation failed: {}",
                String::from_utf8_lossy(&output.stderr)
            ))
            .into());
        }
        let payload: Value = serde_json::from_slice(&output.stdout)?;
        let cursor = payload
            .pointer("/symbol_relations/continuation")
            .and_then(Value::as_str)
            .filter(|cursor| !cursor.is_empty())
            .map(str::to_string);
        pages.push(payload);
        let Some(cursor) = cursor else {
            return Ok(pages);
        };
        if args.len() >= 2 && args[args.len() - 2] == "--cursor" {
            args.pop();
            args.pop();
        }
        args.extend(["--cursor".to_string(), cursor]);
    }
    Err(io::Error::other("JSON analysis continuation exceeded its test bound").into())
}

/// Return community metadata across every bounded continuation page.
fn json_community_values_from_pages(pages: &[Value]) -> Result<Vec<&Value>, Box<dyn Error>> {
    let mut communities = Vec::new();
    for page in pages {
        if let Ok(page_communities) = json_community_values(page) {
            communities.extend(page_communities);
        }
    }
    if communities.is_empty() {
        return Err(io::Error::other("analysis pages omitted community metadata").into());
    }
    Ok(communities)
}

/// Return one `SQLite` sidecar path for exact no-mutation assertions.
fn sqlite_sidecar_path(path: &Path, suffix: &str) -> PathBuf {
    let mut sidecar = path.as_os_str().to_os_string();
    sidecar.push(suffix);
    PathBuf::from(sidecar)
}

#[test]
fn detailed_relation_cli_bounds_the_exact_json_envelope() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    let source_dir = repo.join(SRC_DIR_NAME);
    fs::create_dir_all(&source_dir)?;
    fs::write(
        source_dir.join("lib.rs"),
        "pub fn first() { second(); third(); fourth(); fifth(); sixth(); seventh(); eighth(); ninth(); }\n\
         fn second() {}\nfn third() {}\nfn fourth() {}\nfn fifth() {}\n\
         fn sixth() {}\nfn seventh() {}\nfn eighth() {}\nfn ninth() {}\n\
         fn group_a_root() { group_a_one(); group_a_two(); }\n\
         fn group_a_one() { group_a_two(); }\n\
         fn group_a_two() { group_a_root(); }\n\
         fn group_b_root() { group_b_one(); group_b_two(); }\n\
         fn group_b_one() { group_b_two(); }\n\
         fn group_b_two() { group_b_root(); }\n\
         fn architecture_root() {\n\
             group_a_root(); group_a_one(); group_a_two();\n\
             group_b_root(); group_b_one(); group_b_two();\n\
         }\n",
    )?;

    let scan = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args(["--format", "json", "scan"])
        .output()?;
    if !scan.status.success() {
        return Err(io::Error::other(format!(
            "relation CLI fixture scan failed: {}",
            String::from_utf8_lossy(&scan.stderr)
        ))
        .into());
    }
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let store = AtlasStore::open_for_project(&database, &repo)?;
    store.set_purpose(
        "src/lib.rs",
        "Own café λ relation navigation",
        PurposeSource::Agent,
    )?;
    drop(store);

    let page_output_bytes = 64 * 1024_usize;
    let first_page = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args([
            "--format",
            "json",
            "symbols",
            "relations",
            "--view",
            "detailed",
            "--file",
            "src/lib.rs",
            "--symbol",
            "first",
            "--direction",
            "outbound",
            "--depth",
            "2",
            "--limit",
            "1",
            "--output-bytes",
            &page_output_bytes.to_string(),
        ])
        .output()?;
    if !first_page.status.success() {
        return Err(io::Error::other(format!(
            "first detailed relation cursor page failed: {}",
            String::from_utf8_lossy(&first_page.stderr)
        ))
        .into());
    }
    let first_payload: Value = serde_json::from_slice(&first_page.stdout)?;
    require_json_usize(&first_payload, &["symbol_relations", "returned"], 1)?;
    require_json_string(
        &first_payload,
        &["symbol_relations", "anchor", "purpose", "purpose"],
        "Own café λ relation navigation",
    )?;
    let continuation = first_payload
        .pointer("/symbol_relations/continuation")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| io::Error::other("first detailed relation page omitted its cursor"))?;
    let second_page = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args([
            "--format",
            "json",
            "symbols",
            "relations",
            "--view",
            "detailed",
            "--file",
            "src/lib.rs",
            "--symbol",
            "first",
            "--direction",
            "outbound",
            "--depth",
            "2",
            "--limit",
            "1",
            "--output-bytes",
            &page_output_bytes.to_string(),
            "--cursor",
            continuation,
        ])
        .output()?;
    if !second_page.status.success() {
        return Err(io::Error::other(format!(
            "second detailed relation cursor page failed: {}",
            String::from_utf8_lossy(&second_page.stderr)
        ))
        .into());
    }
    let second_payload: Value = serde_json::from_slice(&second_page.stdout)?;
    require_json_usize(&second_payload, &["symbol_relations", "returned"], 1)?;
    if first_payload.pointer("/symbol_relations/rows/0")
        == second_payload.pointer("/symbol_relations/rows/0")
    {
        return Err(io::Error::other("detailed relation cursor replayed the first row").into());
    }

    let maximum_output_bytes = 4 * 1024_usize;
    let output = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args([
            "--format",
            "json",
            "symbols",
            "relations",
            "--view",
            "detailed",
            "--file",
            "src/lib.rs",
            "--direction",
            "outbound",
            "--depth",
            "2",
            "--limit",
            "50",
            "--output-bytes",
            &maximum_output_bytes.to_string(),
        ])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "bounded detailed relation CLI failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ))
        .into());
    }
    if output.stdout.len() > maximum_output_bytes {
        return Err(io::Error::other(format!(
            "bounded detailed relation CLI emitted {} bytes above its {maximum_output_bytes}-byte ceiling",
            output.stdout.len()
        ))
        .into());
    }
    let payload: Value = serde_json::from_slice(&output.stdout)?;
    require_json_usize(
        &payload,
        &["symbol_relations", "work", "rendered_output_bytes"],
        output.stdout.len(),
    )?;
    require_json_string(
        &payload,
        &["symbol_relations", "anchor", "purpose", "purpose"],
        "Own café λ relation navigation",
    )?;
    require_json_usize(&payload, &["symbol_relations", "returned"], 0)?;

    let analysis = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args([
            "--format",
            "json",
            "symbols",
            "relations",
            "--view",
            "analysis",
            "--file",
            "src/lib.rs",
            "--symbol",
            "first",
            "--direction",
            "outbound",
            "--depth",
            "2",
            "--limit",
            "50",
            "--output-bytes",
            &page_output_bytes.to_string(),
            "--include-communities",
            "--include-cycles",
        ])
        .output()?;
    if !analysis.status.success() {
        return Err(io::Error::other(format!(
            "public relation analysis CLI failed: {}",
            String::from_utf8_lossy(&analysis.stderr)
        ))
        .into());
    }
    let analysis_payload: Value = serde_json::from_slice(&analysis.stdout)?;
    require_json_string(
        &analysis_payload,
        &["symbol_relations", "mode"],
        "architecture",
    )?;
    require_json_usize(
        &analysis_payload,
        &["symbol_relations", "work", "rendered_output_bytes"],
        analysis.stdout.len(),
    )?;
    if analysis_payload
        .pointer("/symbol_relations/findings")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty)
        || !String::from_utf8_lossy(&analysis.stdout).contains("next_call")
    {
        return Err(io::Error::other(
            "public relation analysis CLI omitted findings or reusable next-call routing",
        )
        .into());
    }

    let community_args = vec![
        "--format".to_string(),
        "json".to_string(),
        "symbols".to_string(),
        "relations".to_string(),
        "--view".to_string(),
        "analysis".to_string(),
        "--file".to_string(),
        "src/lib.rs".to_string(),
        "--symbol".to_string(),
        "architecture_root".to_string(),
        "--direction".to_string(),
        "outbound".to_string(),
        "--depth".to_string(),
        "3".to_string(),
        "--limit".to_string(),
        "100".to_string(),
        "--output-bytes".to_string(),
        page_output_bytes.to_string(),
        "--include-communities".to_string(),
    ];
    let community_first_payload = run_json_analysis_to_completion(&repo, &community_args)?;
    let community_second_payload = run_json_analysis_to_completion(&repo, &community_args)?;
    let first_communities = json_community_values_from_pages(&community_first_payload)?;
    let second_communities = json_community_values_from_pages(&community_second_payload)?;
    if serde_json::to_vec(&first_communities)? != serde_json::to_vec(&second_communities)? {
        return Err(io::Error::other("repeated CLI community fields were not byte stable").into());
    }
    assert_planted_community_values(&first_communities, "CLI")?;

    let bounded_output_bytes = 64 * 1024_usize;
    let bounded_community = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args([
            "--format",
            "json",
            "symbols",
            "relations",
            "--view",
            "analysis",
            "--file",
            "src/lib.rs",
            "--symbol",
            "architecture_root",
            "--direction",
            "outbound",
            "--depth",
            "3",
            "--limit",
            "100",
            "--edge-limit",
            "1",
            "--output-bytes",
            &bounded_output_bytes.to_string(),
            "--include-communities",
        ])
        .output()?;
    if !bounded_community.status.success() {
        return Err(io::Error::other(format!(
            "bounded community CLI analysis failed: {}",
            String::from_utf8_lossy(&bounded_community.stderr)
        ))
        .into());
    }
    if bounded_community.stdout.len() > bounded_output_bytes {
        return Err(io::Error::other(format!(
            "bounded community CLI emitted {} bytes above its {bounded_output_bytes}-byte ceiling",
            bounded_community.stdout.len()
        ))
        .into());
    }
    let bounded_payload: Value = serde_json::from_slice(&bounded_community.stdout)?;
    require_json_bool(&bounded_payload, &["symbol_relations", "truncated"], true)?;
    if bounded_payload
        .pointer("/symbol_relations/continuation")
        .and_then(Value::as_str)
        .is_none_or(str::is_empty)
    {
        return Err(io::Error::other(
            "bounded community CLI output omitted its continuation cursor",
        )
        .into());
    }
    require_json_usize(
        &bounded_payload,
        &["symbol_relations", "work", "rendered_output_bytes"],
        bounded_community.stdout.len(),
    )?;
    let bounded_communities = json_community_values(&bounded_payload)?;
    if !bounded_communities.iter().any(|community| {
        community
            .get("coverage")
            .and_then(Value::as_str)
            .is_some_and(|coverage| coverage == "partial")
            && community
                .get("convergence")
                .and_then(Value::as_str)
                .is_some_and(|convergence| convergence == "inconclusive")
    }) || !bounded_payload
        .pointer("/symbol_relations/findings")
        .and_then(Value::as_array)
        .is_some_and(|findings| {
            findings.iter().any(|finding| {
                finding.get("kind").and_then(Value::as_str) == Some("community")
                    && finding.get("status").and_then(Value::as_str) == Some("inconclusive")
            })
        })
    {
        return Err(io::Error::other(
            "bounded CLI output lost the typed inconclusive community outcome",
        )
        .into());
    }

    let impact_started = Instant::now();
    let impact = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args([
            "--format",
            "json",
            "symbols",
            "relations",
            "--view",
            "analysis",
            "--file",
            "src/lib.rs",
            "--symbol",
            "first",
            "--direction",
            "outbound",
            "--depth",
            "2",
            "--limit",
            "8",
            "--edge-limit",
            "8",
            "--node-limit",
            "16",
            "--visited-limit",
            "16",
            "--occurrence-total-limit",
            "16",
            "--intermediate-bytes",
            "131072",
            "--deadline-ms",
            "1000",
            "--output-bytes",
            "65536",
            "--analysis-mode",
            "impact",
            "--vcs",
            "working-tree",
            "--include-dead-code",
        ])
        .output()?;
    let impact_elapsed = impact_started.elapsed();
    if !impact.status.success() {
        return Err(io::Error::other(format!(
            "public impact analysis CLI failed: {}",
            String::from_utf8_lossy(&impact.stderr)
        ))
        .into());
    }
    if impact_elapsed > Duration::from_secs(5) {
        return Err(io::Error::other(format!(
            "bounded impact CLI exceeded its elapsed tolerance: {impact_elapsed:?}"
        ))
        .into());
    }
    let impact_payload: Value = serde_json::from_slice(&impact.stdout)?;
    require_json_string(&impact_payload, &["symbol_relations", "mode"], "impact")?;
    require_json_usize(
        &impact_payload,
        &["symbol_relations", "work", "rendered_output_bytes"],
        impact.stdout.len(),
    )?;
    let bounded_work = [
        ("/symbol_relations/returned", 8_u64),
        ("/symbol_relations/work/relations/inspected_edges", 8),
        ("/symbol_relations/work/relations/active_nodes", 16),
        ("/symbol_relations/work/relations/visited_nodes", 16),
        ("/symbol_relations/work/analyzed_nodes", 16),
        ("/symbol_relations/work/analyzed_edges", 8),
        ("/symbol_relations/work/peak_intermediate_bytes", 131_072),
    ];
    if impact.stdout.len() > 65_536
        || bounded_work.iter().any(|(path, limit)| {
            impact_payload
                .pointer(path)
                .and_then(Value::as_u64)
                .is_none_or(|observed| observed > *limit)
        })
    {
        return Err(io::Error::other(
            "bounded impact CLI crossed a declared row/node/edge/visited/intermediate/output budget",
        )
        .into());
    }
    if !matches!(
        impact_payload.pointer("/symbol_relations/vcs/state"),
        Some(Value::String(state)) if state == "available" || state == "unavailable"
    ) {
        return Err(io::Error::other("impact CLI omitted typed VCS state").into());
    }

    let trace_target = serde_json::json!({
        "kind": "symbol",
        "file": "src/lib.rs",
        "name": "second",
        "symbol_kind": "function",
        "parent": null,
        "signature": "fn second ( )"
    })
    .to_string();
    let trace = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args([
            "--format",
            "json",
            "symbols",
            "relations",
            "--view",
            "analysis",
            "--file",
            "src/lib.rs",
            "--symbol",
            "first",
            "--direction",
            "outbound",
            "--depth",
            "2",
            "--limit",
            "50",
            "--analysis-mode",
            "trace",
            "--trace-target",
            &trace_target,
        ])
        .output()?;
    if !trace.status.success() {
        return Err(io::Error::other(format!(
            "public trace analysis CLI failed: {}",
            String::from_utf8_lossy(&trace.stderr)
        ))
        .into());
    }
    let trace_payload: Value = serde_json::from_slice(&trace.stdout)?;
    require_json_string(&trace_payload, &["symbol_relations", "mode"], "trace")?;
    if !trace_payload
        .pointer("/symbol_relations/findings")
        .and_then(Value::as_array)
        .is_some_and(|findings| {
            findings.iter().any(|finding| {
                finding.get("kind").and_then(Value::as_str) == Some("static_trace")
                    && finding.get("status").and_then(Value::as_str) == Some("confirmed")
                    && finding
                        .get("nodes")
                        .and_then(Value::as_array)
                        .is_some_and(|nodes| {
                            nodes.iter().any(|node| {
                                node.pointer("/node/entity/selector/symbol/name")
                                    .and_then(Value::as_str)
                                    == Some("second")
                                    && node.get("next_call").is_some()
                            })
                        })
            })
        })
    {
        return Err(io::Error::other(
            "trace CLI omitted the confirmed path or exact reusable symbol selector",
        )
        .into());
    }

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args([
            "symbols",
            "relations",
            "--view",
            "detailed",
            "--file",
            "src/lib.rs",
            "--analysis-mode",
            "impact",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "analysis controls require --view analysis",
        ));

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args([
            "symbols",
            "relations",
            "--view",
            "analysis",
            "--analysis-mode",
            "impact",
            "--vcs",
            "working-tree",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "relation analysis requires --file even with --vcs",
        ));

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args([
            "symbols",
            "relations",
            "--view",
            "analysis",
            "--file",
            "src/lib.rs",
            "--analysis-mode",
            "trace",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "analysis trace requires an exact file or symbol target",
        ));
    Ok(())
}

#[test]
fn entrypoint_analysis_cli_and_mcp_share_profile_result_and_rejections()
-> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join("entrypoint-parity");
    fs::create_dir_all(repo.join(SRC_DIR_NAME))?;
    fs::write(
        repo.join(SRC_DIR_NAME).join(LIB_RS_FILE_NAME),
        "pub fn root() { child(); }\nfn child() {}\nfn isolated() {}\n",
    )?;
    fs::write(
        repo.join(COMPOSER_JSON_FILE_NAME),
        r#"{"autoload":{"psr-4":{"Parity\\":"src/"}}}"#,
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("Parity.php"),
        "<?php\nnamespace Parity;\nfunction helper(): void {}\n",
    )?;
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    run_scan(&repo, &database)?;
    let php_summary = json_summary_command(&repo, &database, "src/Parity.php")?;
    require_json_string(&php_summary, &["language"], "php")?;

    let anchor = serde_json::json!({
        "kind": "file",
        "file": "src/lib.rs"
    })
    .to_string();
    let cli_args = vec![
        "--db".to_string(),
        database.display().to_string(),
        "symbols".to_string(),
        "relations".to_string(),
        "--view".to_string(),
        "analysis".to_string(),
        "--analysis-mode".to_string(),
        "entrypoint".to_string(),
        "--entrypoint".to_string(),
        anchor.clone(),
        "--profile-name".to_string(),
        "parity".to_string(),
        "--profile-relation".to_string(),
        "calls".to_string(),
        "--profile-relation".to_string(),
        "contains".to_string(),
        "--limit".to_string(),
        "50".to_string(),
    ];
    let cli = run_mcp_contract_json(&mcp_contract_executable(), &repo, &cli_args)?;
    let cli_report = cli
        .get("symbol_relations")
        .ok_or("CLI omitted symbol_relations")?;
    require_json_string(cli_report, &["mode"], "entrypoint")?;
    if cli_report["entrypoint_profile"]["coverage"] != "partial"
        || cli_report["findings"].as_array().is_none_or(|findings| {
            findings
                .iter()
                .any(|finding| finding["status"] == "candidate")
        })
    {
        return Err(io::Error::other(
            "representative PHP graph uncertainty was exposed as a deletion candidate",
        )
        .into());
    }

    let executable = mcp_contract_executable();
    let mut session = McpContractSession::spawn(&executable, &repo, &database)?;
    let operation_result = (|| -> Result<(), Box<dyn Error>> {
        let mcp: Value = toon_format::decode_default(&session.call_tool(
            "atlas_symbol_relations",
            &serde_json::json!({
                "project_path": repo,
                "view": "analysis",
                "analysis_mode": "entrypoint",
                "entrypoints": [anchor],
                "profile_name": "parity",
                "profile_relations": ["calls", "contains"],
                "limit": 50
            }),
        )?)?;
        let mcp_report = mcp
            .get("symbol_relations")
            .ok_or("MCP omitted symbol_relations")?;
        require_json_string(mcp_report, &["mode"], "entrypoint")?;
        for field in [
            "entrypoint_profile",
            "truncated",
            "returned",
            "total",
            "findings",
        ] {
            if cli_report.get(field) != mcp_report.get(field) {
                return Err(
                    io::Error::other(format!("CLI and MCP entrypoint {field} diverged")).into(),
                );
            }
        }
        let invalid_cli = StdCommand::new(&executable)
            .current_dir(&repo)
            .env("PROJECTATLAS_NO_TELEMETRY", "1")
            .arg("--format")
            .arg("json")
            .args([
                "--db",
                database.to_str().ok_or("database path is not UTF-8")?,
                "symbols",
                "relations",
                "--view",
                "analysis",
                "--analysis-mode",
                "architecture",
                "--file",
                "src/lib.rs",
                "--profile-relation",
                "calls",
            ])
            .output()?;
        if invalid_cli.status.success()
            || !String::from_utf8_lossy(&invalid_cli.stderr).contains("entrypoint profile controls")
        {
            return Err(io::Error::other(format!(
                "CLI accepted entrypoint controls outside entrypoint mode: status={}, stderr={}",
                invalid_cli.status,
                String::from_utf8_lossy(&invalid_cli.stderr)
            ))
            .into());
        }
        let invalid_mcp = session.call_tool_error(
            "atlas_symbol_relations",
            &serde_json::json!({
                "project_path": repo,
                "view": "analysis",
                "analysis_mode": "architecture",
                "file": "src/lib.rs",
                "profile_relations": ["calls"]
            }),
        )?;
        if !invalid_mcp.contains("entrypoint profile controls") {
            return Err(io::Error::other(
                "MCP accepted entrypoint controls outside entrypoint mode",
            )
            .into());
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(operation_result, || session.shutdown())
}

#[test]
fn impact_analysis_deadline_and_mcp_cancellation_release_resources() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join("bounded-impact-adapters");
    let source_dir = repo.join(SRC_DIR_NAME);
    fs::create_dir_all(&source_dir)?;
    let mut source = String::from("pub fn entry() { leaf(); }\nfn leaf() {}\n");
    for index in 0..12_000 {
        writeln!(source, "fn unused_{index}() {{}}")?;
    }
    fs::write(source_dir.join("lib.rs"), source)?;

    let executable = assert_cmd::cargo::cargo_bin("projectatlas");
    let scan = StdCommand::new(&executable)
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args(["--format", "json", "scan"])
        .output()?;
    if !scan.status.success() {
        return Err(io::Error::other(format!(
            "bounded impact fixture scan failed: {}",
            String::from_utf8_lossy(&scan.stderr)
        ))
        .into());
    }
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let before = mcp_database_snapshot(&database)?;
    let common_cli_args = [
        "--format",
        "json",
        "symbols",
        "relations",
        "--view",
        "analysis",
        "--file",
        "src/lib.rs",
        "--symbol",
        "entry",
        "--direction",
        "outbound",
        "--depth",
        "2",
        "--limit",
        "1000",
        "--edge-limit",
        "10000",
        "--node-limit",
        "10000",
        "--visited-limit",
        "10000",
        "--occurrence-total-limit",
        "20000",
        "--intermediate-bytes",
        "33554432",
        "--deadline-ms",
        "1",
        "--output-bytes",
        "1048576",
        "--analysis-mode",
        "impact",
        "--vcs",
        "working-tree",
        "--include-dead-code",
    ];
    let cli_started = Instant::now();
    let expired = StdCommand::new(&executable)
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args(common_cli_args)
        .output()?;
    if expired.status.success()
        || cli_started.elapsed() > Duration::from_secs(5)
        || !String::from_utf8_lossy(&expired.stderr)
            .to_ascii_lowercase()
            .contains("deadline")
        || mcp_database_snapshot(&database)? != before
    {
        return Err(io::Error::other(format!(
            "CLI deadline was not typed, prompt, and read-only: status={:?} elapsed={:?} stderr={}",
            expired.status.code(),
            cli_started.elapsed(),
            String::from_utf8_lossy(&expired.stderr)
        ))
        .into());
    }
    let follow_up = StdCommand::new(&executable)
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args(["--format", "json", "overview"])
        .output()?;
    if !follow_up.status.success() {
        return Err(io::Error::other("CLI deadline blocked the immediate overview").into());
    }
    Connection::open(&database)?.execute_batch("BEGIN IMMEDIATE; ROLLBACK;")?;

    let impact_arguments = |deadline_ms| {
        json!({
            "view": "analysis",
            "analysis_mode": "impact",
            "vcs": "working_tree",
            "file": "src/lib.rs",
            "symbol": "entry",
            "direction": "outbound",
            "depth": 2,
            "limit": 1000,
            "edge_limit": 20000,
            "node_limit": 10000,
            "visited_limit": 10000,
            "occurrence_total_limit": 20000,
            "intermediate_bytes": 33_554_432,
            "deadline_ms": deadline_ms,
            "output_bytes": 1_048_576,
            "include_dead_code": true
        })
    };
    let mut session = McpContractSession::spawn(&executable, &repo, &database)?;
    let mcp_started = Instant::now();
    let deadline_text =
        session.call_tool_error("atlas_symbol_relations", &impact_arguments(1_u64))?;
    let deadline_payload: Value = toon_format::decode_default(&deadline_text)?;
    if mcp_started.elapsed() > Duration::from_secs(5)
        || deadline_payload
            .pointer("/error/kind")
            .and_then(Value::as_str)
            != Some("error")
        || !deadline_payload
            .pointer("/error/message")
            .and_then(Value::as_str)
            .is_some_and(|message| message.to_ascii_lowercase().contains("deadline"))
        || mcp_database_snapshot(&database)? != before
    {
        return Err(io::Error::other(format!(
            "MCP deadline was not typed, prompt, and read-only: elapsed={:?} payload={deadline_payload}",
            mcp_started.elapsed()
        ))
        .into());
    }
    session.call_tool("atlas_overview", &json!({}))?;
    Connection::open(&database)?.execute_batch("BEGIN IMMEDIATE; ROLLBACK;")?;

    let request_id = session.start_request(
        "tools/call",
        &json!({
            "name": "atlas_symbol_relations",
            "arguments": impact_arguments(5_000_u64)
        }),
    )?;
    thread::sleep(Duration::from_millis(1));
    session.notify(
        "notifications/cancelled",
        &json!({"requestId": request_id, "reason": "bounded impact contract"}),
    )?;
    // RMCP 3.x follows the MCP cancellation contract: a response to a request
    // already cancelled on the wire is intentionally suppressed.  The follow-up
    // request proves the server remains responsive and also lets the helper reject
    // an incorrectly emitted late response for the cancelled request.
    let follow_up_id = session.start_request(
        "tools/call",
        &json!({"name": "atlas_overview", "arguments": {}}),
    )?;
    let follow_up = session.wait_for_response_rejecting(
        follow_up_id,
        "tools/call",
        request_id,
        "cancelled tools/call",
    )?;
    if follow_up.get("result").is_none() || mcp_database_snapshot(&database)? != before {
        return Err(io::Error::other(format!(
            "MCP cancellation did not preserve a live, read-only follow-up: {follow_up}"
        ))
        .into());
    }
    Connection::open(&database)?.execute_batch("BEGIN IMMEDIATE; ROLLBACK;")?;
    session.shutdown().map(|_report| ())
}

#[test]
fn installed_candidate_without_git_keeps_navigation_and_typed_vcs_unavailability()
-> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join("primary-checkout-without-git");
    fs::create_dir_all(repo.join(SRC_DIR_NAME))?;
    fs::write(
        repo.join(SRC_DIR_NAME).join(LIB_RS_FILE_NAME),
        "pub fn entry() {}\n",
    )?;
    git_success(&repo, &["init", "--quiet"])?;
    if !fs::metadata(repo.join(GIT_DIR_NAME))?.is_dir() {
        return Err(io::Error::other("no-Git fixture is not an ordinary primary checkout").into());
    }

    let executable = mcp_contract_executable();
    if !executable.is_absolute() {
        return Err(io::Error::other(format!(
            "no-Git contract requires an absolute candidate executable: {}",
            executable.display()
        ))
        .into());
    }
    let restricted_bin = temp.path().join("path-without-git");
    fs::create_dir(&restricted_bin)?;
    let restricted_path = std::env::join_paths([restricted_bin])?;
    let restricted_path_text = restricted_path
        .to_str()
        .ok_or_else(|| io::Error::other("restricted no-Git PATH is not UTF-8"))?;
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");

    let missing_index = StdCommand::new(&executable)
        .current_dir(&repo)
        .env("PATH", &restricted_path)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .arg("--db")
        .arg(&database)
        .args(["--format", "json", "overview"])
        .output()?;
    if missing_index.status.success() {
        return Err(io::Error::other("no-Git overview reused state without a local index").into());
    }
    let missing_index_error: Value = serde_json::from_slice(&missing_index.stderr)?;
    let expected_project_root =
        projectatlas_core::normalize_native_path_display(repo.canonicalize()?);
    let expected_database = projectatlas_core::normalize_native_path_display(&database);
    require_json_string(&missing_index_error, &["error", "kind"], "init_required")?;
    require_json_string(
        &missing_index_error,
        &["error", "init_required", "project_root"],
        &expected_project_root,
    )?;
    require_json_string(
        &missing_index_error,
        &["error", "init_required", "database"],
        &expected_database,
    )?;
    require_json_string(
        &missing_index_error,
        &["error", "next", "project_path"],
        &expected_project_root,
    )?;
    if repo.join(ATLAS_DIR_NAME).exists() {
        return Err(
            io::Error::other("no-Git init_required probe created local atlas state").into(),
        );
    }

    for arguments in [
        vec![
            "--db".to_string(),
            database.display().to_string(),
            "--format".to_string(),
            "json".to_string(),
            "scan".to_string(),
            ".".to_string(),
        ],
        vec![
            "--db".to_string(),
            database.display().to_string(),
            "--format".to_string(),
            "json".to_string(),
            "overview".to_string(),
        ],
    ] {
        let output = StdCommand::new(&executable)
            .current_dir(&repo)
            .env("PATH", &restricted_path)
            .env("PROJECTATLAS_NO_TELEMETRY", "1")
            .args(&arguments)
            .output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "installed candidate failed without Git for {arguments:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            ))
            .into());
        }
        serde_json::from_slice::<Value>(&output.stdout)?;
    }

    let project_path = repo.to_string_lossy().to_string();
    let (mut session, _initialized) = McpContractSession::spawn_initialized(
        &executable,
        &repo,
        &database,
        &[
            ("PROJECTATLAS_NO_TELEMETRY", Some("1")),
            ("PATH", Some(restricted_path_text)),
        ],
    )?;
    let operation_result = (|| -> Result<(), Box<dyn Error>> {
        for (tool, arguments, expected) in [
            (
                "atlas_session_brief",
                json!({"project_path": project_path, "query": "src/lib.rs", "compact": true}),
                "session_brief:",
            ),
            (
                "atlas_overview",
                json!({"project_path": project_path}),
                "overview:",
            ),
            (
                "atlas_file_summary",
                json!({"project_path": project_path, "file": "src/lib.rs", "compact": true}),
                "file_summary:",
            ),
        ] {
            let text = session.call_tool(tool, &arguments)?;
            if !text.contains(expected) {
                return Err(io::Error::other(format!(
                    "{tool} failed local navigation without Git: {text}"
                ))
                .into());
            }
        }

        let atlas_before_vcs = mcp_database_snapshot(&database)?;
        let impact_text = session.call_tool(
            "atlas_symbol_relations",
            &json!({
                "project_path": project_path,
                "view": "analysis",
                "analysis_mode": "impact",
                "vcs": "working_tree",
                "file": "src/lib.rs",
                "symbol": "entry",
                "direction": "outbound",
                "depth": 2,
                "limit": 50,
                "output_bytes": 65_536
            }),
        )?;
        let impact: Value = toon_format::decode_default(&impact_text)?;
        require_json_string(
            &impact,
            &["symbol_relations", "vcs", "state"],
            "unavailable",
        )?;
        let reason = json_at(&impact, &["symbol_relations", "vcs", "reason"])?
            .as_str()
            .ok_or_else(|| io::Error::other("typed VCS unavailability omitted its reason"))?;
        if !reason.contains("git could not start") {
            return Err(io::Error::other(format!(
                "missing Git did not remain typed VCS-only unavailability: {impact_text}"
            ))
            .into());
        }
        if mcp_database_snapshot(&database)? != atlas_before_vcs {
            return Err(
                io::Error::other("missing-Git VCS analysis changed local atlas state").into(),
            );
        }
        let readable = session.call_tool(
            "atlas_file_summary",
            &json!({"project_path": project_path, "file": "src/lib.rs", "compact": true}),
        )?;
        if !readable.contains("file_summary:") {
            return Err(io::Error::other(format!(
                "local atlas was unreadable after missing-Git VCS analysis: {readable}"
            ))
            .into());
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(operation_result, || session.shutdown())
}

#[test]
fn cli_navigation_output_survives_telemetry_write_failure() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir_all(repo.join(SRC_DIR_NAME))?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("lib.rs"),
        "pub fn owner() {}\n",
    )?;

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("init")
        .assert()
        .success();

    let db_path = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let connection = Connection::open(db_path)?;
    connection.execute_batch("BEGIN IMMEDIATE")?;

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .env_remove("PROJECTATLAS_NO_TELEMETRY")
        .arg("overview")
        .assert()
        .success()
        .stdout(predicate::str::contains("overview:"))
        .stdout(predicate::str::contains("files:"));
    connection.execute_batch("ROLLBACK")?;
    Ok(())
}

#[test]
fn cli_invocations_with_one_label_use_distinct_sealed_instances() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir_all(repo.join(SRC_DIR_NAME))?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("lib.rs"),
        "pub fn owner() {}\n",
    )?;

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("init")
        .assert()
        .success();
    for _ in 0..2 {
        Command::cargo_bin("projectatlas")?
            .current_dir(&repo)
            .env_remove("PROJECTATLAS_NO_TELEMETRY")
            .arg("overview")
            .assert()
            .success();
    }

    let connection = Connection::open(repo.join(ATLAS_DIR_NAME).join("projectatlas.db"))?;
    let instances: i64 = connection.query_row(
        "SELECT COUNT(*) FROM usage_instances WHERE owner = 'cli_invocation' AND caller_label = 'default' AND state = 'sealed'",
        [],
        |row| row.get(0),
    )?;
    if instances != 2 {
        return Err(io::Error::other(format!(
            "expected two sealed CLI invocation identities, found {instances}"
        ))
        .into());
    }
    Ok(())
}

#[test]
fn bare_relative_projectatlas_config_path_drives_scan_map_and_lint() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    fs::create_dir_all(repo.join(ATLAS_DIR_NAME))?;
    fs::create_dir(repo.join(SRC_DIR_NAME))?;
    fs::write(
        repo.join(ATLAS_DIR_NAME).join("config.toml"),
        "[project]\nroot = \".\"\n\n[scan]\nexclude_dir_names = [\".git\", \".projectatlas\", \"target\", \"node_modules\"]\n",
    )?;
    fs::write(
        repo.join(ATLAS_DIR_NAME)
            .join("projectatlas-nonsource-files.toon"),
        "nonsource_files[]:\n",
    )?;
    fs::write(
        repo.join(".purpose"),
        "Repository root for bare config path regression tests\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME).join(".purpose"),
        "Rust source folder for bare config path regression tests\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("main.rs"),
        "// Purpose: Rust entry point for bare config path regression tests.\nfn main() {}\n",
    )?;

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .args([
            "--db",
            ".projectatlas/projectatlas.db",
            "--config",
            ".projectatlas/config.toml",
            "scan",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("files: 3"))
        .stderr(predicate::str::contains("io error for \"\"").not());

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .args([
            "--format",
            "json",
            "--db",
            ".projectatlas/projectatlas.db",
            "overview",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"files\": 3"));

    let store = AtlasStore::open(&repo.join(ATLAS_DIR_NAME).join("projectatlas.db"))?;
    for (path, purpose) in [
        (".", "Agent-reviewed bare config regression root"),
        (
            ATLAS_DIR_NAME,
            "Agent-reviewed ProjectAtlas metadata folder for bare config tests",
        ),
        (
            SRC_DIR_NAME,
            "Agent-reviewed Rust source folder for bare config tests",
        ),
        (
            "src/main.rs",
            "Agent-reviewed Rust entry point for bare config tests",
        ),
    ] {
        if !store.load_nodes_by_paths(&[path.to_string()])?.is_empty() {
            store.set_purpose(path, purpose, PurposeSource::Agent)?;
        }
    }

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .args([
            "--config",
            ".projectatlas/config.toml",
            "lint",
            "--strict-folders",
            "--report-untracked",
        ])
        .assert()
        .success()
        .stderr(predicate::str::contains("Atlas map missing").not());

    fs::write(
        repo.join(ATLAS_DIR_NAME).join("projectatlas.toon"),
        "version: 1\noverview: tracked_source_files=0 tracked_nonsource_files=0 tracked_files_total=0 tracked_folders=0 source_extensions=0 exclude_dir_names=0 exclude_path_prefixes=0\nfile_hash: \"stale\"\nfolder_hash: \"stale\"\n",
    )?;
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .args([
            "--config",
            ".projectatlas/config.toml",
            "lint",
            "--strict-folders",
            "--report-untracked",
        ])
        .assert()
        .success()
        .stderr(predicate::str::contains("Atlas map").not());

    let map_output = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .args(["--config", ".projectatlas/config.toml", "map", "--force"])
        .output()?;
    if !map_output.status.success() {
        return Err(
            io::Error::other(String::from_utf8_lossy(&map_output.stderr).to_string()).into(),
        );
    }
    let map = String::from_utf8(map_output.stdout)?;
    if !map.contains("src/main.rs") {
        return Err(io::Error::other("bare-config map omitted src/main.rs").into());
    }

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .args([
            "--config",
            ".projectatlas/config.toml",
            "lint",
            "--strict-folders",
            "--report-untracked",
        ])
        .assert()
        .success()
        .stderr(predicate::str::contains("io error for \"\"").not());
    Ok(())
}

#[test]
fn scan_overview_and_token_flow() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    fs::create_dir(repo.join(SRC_DIR_NAME))?;
    let mut source = "fn main() {\n    println!(\"hello\");\n}\n".to_string();
    for index in 0..120 {
        writeln!(
            &mut source,
            "fn helper_{index}() {{ println!(\"helper {index}\"); }}"
        )?;
    }
    fs::write(repo.join(SRC_DIR_NAME).join("main.rs"), source)?;
    let db = temp.path().join("projectatlas.db");
    let outside_cwd = temp.path().join("outside-cwd");
    fs::create_dir(&outside_cwd)?;
    let rogue_repo = temp.path().join("rogue-repo");
    fs::create_dir(&rogue_repo)?;
    fs::create_dir(rogue_repo.join("rogue"))?;
    fs::write(rogue_repo.join("rogue").join("rogue.rs"), "fn rogue() {}\n")?;

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .arg("init")
        .assert()
        .success();

    Command::cargo_bin("projectatlas")?
        .arg("--db")
        .arg(&db)
        .arg("scan")
        .arg(&repo)
        .assert()
        .success()
        .stdout(predicate::str::contains("overview:"));

    Command::cargo_bin("projectatlas")?
        .arg("--db")
        .arg(&db)
        .arg("overview")
        .assert()
        .success()
        .stdout(predicate::str::contains("overview:"));

    Command::cargo_bin("projectatlas")?
        .arg("--db")
        .arg(&db)
        .args(["folders", SRC_DIR_NAME])
        .assert()
        .success()
        .stdout(predicate::str::contains("folders["));

    Command::cargo_bin("projectatlas")?
        .arg("--db")
        .arg(&db)
        .args(["files", "main"])
        .assert()
        .success()
        .stdout(predicate::str::contains("src/main.rs"));

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["search", "hello", "--file-pattern", "*.rs"])
        .assert()
        .success()
        .stdout(predicate::str::contains("src/main.rs"));

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["outline", "src/main.rs"])
        .assert()
        .success()
        .stdout(predicate::str::contains("outline:"));

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args([
            "slice",
            "src/main.rs",
            "--start-line",
            "1",
            "--end-line",
            "2",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("fn main"));

    let outside = temp.path().join("outside-project.txt");
    fs::write(&outside, "outside repo proof")?;
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args([
            "slice",
            outside.to_string_lossy().as_ref(),
            "--start-line",
            "1",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "project-relative indexed file path",
        ));
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["outline", "../outside-project.txt"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "project-relative indexed file path",
        ));
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["summary", "../outside-project.txt"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "project-relative indexed file path",
        ));

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .arg("settings")
        .assert()
        .success()
        .stdout(predicate::str::contains("settings:"));

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .arg("watch-status")
        .assert()
        .success()
        .stdout(predicate::str::contains("watch_status:"));

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .arg("health-check")
        .assert()
        .success()
        .stdout(predicate::str::contains("health_findings"));

    let raw_mcp_config = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .arg("mcp-config")
        .output()?;
    if !raw_mcp_config.status.success() {
        return Err(io::Error::other("mcp-config command failed").into());
    }
    let mcp_config_json: Value = serde_json::from_slice(&raw_mcp_config.stdout)?;
    let command = mcp_config_json["mcpServers"]["projectatlas"]["command"]
        .as_str()
        .ok_or_else(|| io::Error::other("mcp command missing"))?;
    if !std::path::Path::new(command).is_absolute() {
        return Err(io::Error::other("mcp command was not absolute").into());
    }
    require_json_string(
        &mcp_config_json,
        &["mcpServers", "projectatlas", "args", "0"],
        "--require-version",
    )?;
    require_json_string(
        &mcp_config_json,
        &["mcpServers", "projectatlas", "args", "1"],
        env!("CARGO_PKG_VERSION"),
    )?;
    require_json_string(
        &mcp_config_json,
        &["mcpServers", "projectatlas", "args", "2"],
        "--db",
    )?;
    require_json_string(
        &mcp_config_json,
        &["mcpServers", "projectatlas", "args", "4"],
        "--config",
    )?;
    require_json_string(
        &mcp_config_json,
        &["mcpServers", "projectatlas", "args", "6"],
        "mcp",
    )?;
    let mcp_args = mcp_config_json["mcpServers"]["projectatlas"]["args"]
        .as_array()
        .ok_or_else(|| io::Error::other("mcp args missing"))?;
    if mcp_args
        .iter()
        .any(|value| value.as_str() == Some("--nearest-project"))
    {
        return Err(io::Error::other(
            "default mcp-config unexpectedly enabled nearest-project routing",
        )
        .into());
    }
    let expected_root = repo.canonicalize()?;
    let config_path = mcp_args
        .get(5)
        .ok_or_else(|| io::Error::other("mcp config path missing"))?
        .as_str()
        .ok_or_else(|| io::Error::other("mcp config path missing"))?;
    if !std::path::Path::new(config_path).is_absolute() {
        return Err(io::Error::other("mcp config path was not absolute").into());
    }
    let generated_cwd = mcp_config_json["mcpServers"]["projectatlas"]["cwd"]
        .as_str()
        .ok_or_else(|| io::Error::other("mcp cwd missing"))?;
    if !std::path::Path::new(generated_cwd).is_absolute() {
        return Err(io::Error::other("mcp cwd was not absolute").into());
    }
    if cfg!(windows) && generated_cwd.starts_with(r"\\?\") {
        return Err(io::Error::other("mcp cwd used a Windows extended path prefix").into());
    }
    if std::path::Path::new(generated_cwd).canonicalize()? != expected_root {
        return Err(io::Error::other(format!(
            "mcp cwd mismatch: expected {expected_root:?}, got {generated_cwd}"
        ))
        .into());
    }

    let raw_nearest_mcp_config = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .arg("mcp-config")
        .arg("--nearest-project")
        .output()?;
    if !raw_nearest_mcp_config.status.success() {
        return Err(io::Error::other("mcp-config --nearest-project command failed").into());
    }
    let nearest_mcp_config_json: Value = serde_json::from_slice(&raw_nearest_mcp_config.stdout)?;
    let nearest_args = nearest_mcp_config_json["mcpServers"]["projectatlas"]["args"]
        .as_array()
        .ok_or_else(|| io::Error::other("nearest mcp args missing"))?;
    if nearest_args.last().and_then(Value::as_str) != Some("--nearest-project")
        || !nearest_args
            .iter()
            .any(|value| value.as_str() == Some("mcp"))
    {
        return Err(io::Error::other(
            "mcp-config --nearest-project did not persist startup routing flag",
        )
        .into());
    }
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("root")
        .arg("set")
        .arg(&repo)
        .arg("--nearest-project")
        .assert()
        .success();
    let root_set_mcp_config_text =
        fs::read_to_string(repo.join(ATLAS_DIR_NAME).join("projectatlas.mcp.json"))?;
    let root_set_mcp_config_json: Value = serde_json::from_str(&root_set_mcp_config_text)?;
    let root_set_args = root_set_mcp_config_json["mcpServers"]["projectatlas"]["args"]
        .as_array()
        .ok_or_else(|| io::Error::other("root set mcp args missing"))?;
    if root_set_args.last().and_then(Value::as_str) != Some("--nearest-project") {
        return Err(io::Error::other(
            "root set --nearest-project did not persist startup routing flag",
        )
        .into());
    }

    let claude_mcp_config = mcp_config_for_harness(&repo, &db, "claude-code")?;
    let claude_server = &claude_mcp_config["mcpServers"]["projectatlas"];
    let claude_command = claude_server["command"]
        .as_str()
        .ok_or_else(|| io::Error::other("claude mcp command missing"))?;
    if !std::path::Path::new(claude_command).is_absolute() {
        return Err(io::Error::other("claude mcp command was not absolute").into());
    }
    if claude_server.get("cwd").is_some() {
        return Err(io::Error::other("claude mcp config should not assume cwd support").into());
    }
    require_json_string(
        &claude_mcp_config,
        &["mcpServers", "projectatlas", "args", "0"],
        "--require-version",
    )?;
    require_json_string(
        &claude_mcp_config,
        &["mcpServers", "projectatlas", "args", "6"],
        "mcp",
    )?;

    let opencode_config = mcp_config_for_harness(&repo, &db, "opencode")?;
    require_json_string(
        &opencode_config,
        &["$schema"],
        "https://opencode.ai/config.json",
    )?;
    require_json_string(&opencode_config, &["mcp", "projectatlas", "type"], "local")?;
    let opencode_command = opencode_config["mcp"]["projectatlas"]["command"]
        .as_array()
        .ok_or_else(|| io::Error::other("opencode mcp command array missing"))?;
    let Some(first_command) = opencode_command.first().and_then(Value::as_str) else {
        return Err(io::Error::other("opencode command executable missing").into());
    };
    if !std::path::Path::new(first_command).is_absolute() {
        return Err(io::Error::other("opencode command executable was not absolute").into());
    }
    if !opencode_command
        .iter()
        .any(|value| value.as_str() == Some("mcp"))
    {
        return Err(io::Error::other("opencode command array does not launch mcp").into());
    }
    require_json_string(
        &opencode_config,
        &["mcp", "projectatlas", "cwd"],
        generated_cwd,
    )?;
    if opencode_config["mcp"]["projectatlas"]["enabled"] != Value::Bool(true) {
        return Err(io::Error::other("opencode mcp server is not enabled").into());
    }
    let nearest_claude_config = mcp_config_for_harness_with_nearest(&repo, &db, "claude-code")?;
    let nearest_claude_args = nearest_claude_config["mcpServers"]["projectatlas"]["args"]
        .as_array()
        .ok_or_else(|| io::Error::other("nearest claude args missing"))?;
    if nearest_claude_args.last().and_then(Value::as_str) != Some("--nearest-project") {
        return Err(io::Error::other(
            "claude mcp-config --nearest-project did not persist startup routing flag",
        )
        .into());
    }
    let nearest_opencode_config = mcp_config_for_harness_with_nearest(&repo, &db, "opencode")?;
    let nearest_opencode_command = nearest_opencode_config["mcp"]["projectatlas"]["command"]
        .as_array()
        .ok_or_else(|| io::Error::other("nearest opencode command array missing"))?;
    if nearest_opencode_command.last().and_then(Value::as_str) != Some("--nearest-project") {
        return Err(io::Error::other(
            "opencode mcp-config --nearest-project did not persist startup routing flag",
        )
        .into());
    }
    let mut settings_args = vec!["--format".to_string(), "json".to_string()];
    for value in &mcp_args[..mcp_args.len().saturating_sub(1)] {
        settings_args.push(
            value
                .as_str()
                .ok_or_else(|| io::Error::other("mcp arg was not a string"))?
                .to_string(),
        );
    }
    settings_args.push("settings".to_string());
    let raw_settings = StdCommand::new(command)
        .current_dir(&outside_cwd)
        .args(settings_args)
        .output()?;
    if !raw_settings.status.success() {
        return Err(io::Error::other("generated mcp config did not preserve settings root").into());
    }
    let settings_json: Value = serde_json::from_slice(&raw_settings.stdout)?;
    let settings_root = settings_json["repo_root"]
        .as_str()
        .ok_or_else(|| io::Error::other("settings repo root missing"))?;
    let actual_root = std::path::Path::new(settings_root).canonicalize()?;
    if actual_root != expected_root {
        return Err(io::Error::other(format!(
            "mcp config repo root mismatch: expected {expected_root:?}, got {actual_root:?}"
        ))
        .into());
    }
    let launch_args = mcp_args
        .iter()
        .map(|value| {
            value
                .as_str()
                .ok_or_else(|| io::Error::other("mcp arg was not a string"))
                .map(ToString::to_string)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let outside_scan_message = format!(
        r#"{{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{{"name":"atlas_scan","arguments":{{"project_path":{},"path":{}}}}}}}"#,
        serde_json::to_string(&expected_root.to_string_lossy().to_string())?,
        serde_json::to_string(&rogue_repo.to_string_lossy())?
    );
    let requests = [
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"atlas_scan","arguments":{}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"atlas_scan","arguments":{"path":"."}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"atlas_watch_once","arguments":{"path":"."}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"atlas_files","arguments":{"file_pattern":"*.rs","limit":1}}}"#.to_string(),
        outside_scan_message,
    ];
    let initialize_message = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"projectatlas-e2e","version":"0.1.0"}}}"#;
    let initialized_message =
        r#"{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}"#;
    let mut mcp_stdout = String::new();
    // Keep this root-routing smoke sequential so it does not accidentally
    // assert a concurrent same-project writer scheduling policy.
    for request in &requests {
        mcp_stdout.push_str(&run_mcp_stdio(
            std::path::Path::new(command),
            &outside_cwd,
            &launch_args,
            &[initialize_message, initialized_message, request],
        )?);
    }
    if !mcp_stdout.contains("scan:")
        || !mcp_stdout.contains("src/main.rs")
        || !mcp_stdout.contains("watch:")
    {
        return Err(io::Error::other(format!(
            "generated mcp config did not use the project root from outside cwd: {mcp_stdout}"
        ))
        .into());
    }
    if !mcp_stdout.contains("outside the selected project root") {
        return Err(io::Error::other(format!(
            "generated mcp config allowed conflicting project_path/path roots: {mcp_stdout}"
        ))
        .into());
    }
    Command::cargo_bin("projectatlas")?
        .arg("--db")
        .arg(&db)
        .args(["files", "--file-pattern", "rogue/*.rs"])
        .assert()
        .success()
        .stdout(predicate::str::contains("rogue/rogue.rs").not());

    Command::cargo_bin("projectatlas")?
        .arg("--db")
        .arg(&db)
        .arg("token")
        .assert()
        .success()
        .stdout(predicate::str::contains("token_savings:"))
        .stdout(predicate::str::contains("detail_availability: retained"))
        .stdout(predicate::str::contains("read_avoidance:"))
        .stdout(predicate::str::contains("likely_file_reads_avoided"));
    let raw_token = Command::cargo_bin("projectatlas")?
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .arg("token")
        .output()?;
    if !raw_token.status.success() {
        return Err(io::Error::other("json token command failed").into());
    }
    let token_json: Value = serde_json::from_slice(&raw_token.stdout)?;
    require_json_string(&token_json, &["estimate_kind"], "heuristic")?;
    require_json_string(&token_json, &["estimator"], "chars_or_bytes_div_ceil_4")?;
    require_json_string(
        &token_json,
        &["estimate_scope"],
        "workflow_payload_estimate_not_model_billing_tokens",
    )?;
    require_json_string(&token_json, &["detail_availability"], "retained")?;
    require_json_usize_at_least(&token_json, &["calls"], 7)?;
    require_json_usize_greater_than(&token_json, &["estimated_without_projectatlas"], 0)?;
    require_json_usize_greater_than(&token_json, &["estimated_with_projectatlas"], 0)?;
    require_json_i64_greater_than(&token_json, &["estimated_saved"], 0)?;
    require_json_i64_greater_than(&token_json, &["legacy_gross_estimated_saved"], 0)?;
    require_json_i64_greater_than(&token_json, &["measured_tokens_saved"], 0)?;
    require_json_i64_greater_than(&token_json, &["gross_modeled_tokens_avoided"], 0)?;
    require_json_i64_greater_than(&token_json, &["deduped_modeled_tokens_avoided"], 0)?;
    require_json_i64_greater_than(&token_json, &["average_modeled_tokens_avoided"], 0)?;
    require_json_i64_greater_than(&token_json, &["average_tokens_avoided"], 0)?;
    require_json_i64_greater_than(&token_json, &["maximum_tokens_avoided"], 0)?;
    require_json_i64_greater_than(&token_json, &["tokens_avoided"], 0)?;
    require_json_usize(
        &token_json,
        &["average_policy", "directory_walk_baseline_percent"],
        50,
    )?;
    require_json_usize(
        &token_json,
        &["average_policy", "atlas_payload_percent"],
        100,
    )?;
    require_json_string(
        &token_json,
        &["average_policy", "evidence"],
        "fixed_policy_estimate_not_benchmark_or_provider_measurement",
    )?;
    require_json_usize_greater_than(&token_json, &["observed_file_read_replacements"], 0)?;
    require_json_usize_greater_than(&token_json, &["modeled_file_reads_avoided"], 0)?;
    require_json_usize_greater_than(&token_json, &["likely_file_reads_avoided"], 0)?;
    let estimated_without = token_json["estimated_without_projectatlas"]
        .as_i64()
        .ok_or_else(|| io::Error::other("estimated_without_projectatlas missing"))?;
    let estimated_with = token_json["estimated_with_projectatlas"]
        .as_i64()
        .ok_or_else(|| io::Error::other("estimated_with_projectatlas missing"))?;
    let estimated_saved = token_json["estimated_saved"]
        .as_i64()
        .ok_or_else(|| io::Error::other("estimated_saved missing"))?;
    if estimated_without.saturating_sub(estimated_with) != estimated_saved {
        return Err(io::Error::other(format!(
            "estimated token totals do not reconcile: {estimated_without} - {estimated_with} != {estimated_saved}"
        ))
        .into());
    }
    let measured_saved = token_json["measured_tokens_saved"]
        .as_i64()
        .ok_or_else(|| io::Error::other("measured_tokens_saved missing"))?;
    let deduped_modeled_saved = token_json["deduped_modeled_tokens_avoided"]
        .as_i64()
        .ok_or_else(|| io::Error::other("deduped_modeled_tokens_avoided missing"))?;
    let average_modeled_saved = token_json["average_modeled_tokens_avoided"]
        .as_i64()
        .ok_or_else(|| io::Error::other("average_modeled_tokens_avoided missing"))?;
    let average_tokens_avoided = token_json["average_tokens_avoided"]
        .as_i64()
        .ok_or_else(|| io::Error::other("average_tokens_avoided missing"))?;
    let maximum_tokens_avoided = token_json["maximum_tokens_avoided"]
        .as_i64()
        .ok_or_else(|| io::Error::other("maximum_tokens_avoided missing"))?;
    let tokens_avoided = token_json["tokens_avoided"]
        .as_i64()
        .ok_or_else(|| io::Error::other("tokens_avoided missing"))?;
    if measured_saved.saturating_add(average_modeled_saved) != average_tokens_avoided {
        return Err(io::Error::other(format!(
            "average_tokens_avoided does not reconcile: {measured_saved} + {average_modeled_saved} != {average_tokens_avoided}"
        ))
        .into());
    }
    if measured_saved.saturating_add(deduped_modeled_saved) != maximum_tokens_avoided {
        return Err(io::Error::other(format!(
            "maximum_tokens_avoided does not reconcile: {measured_saved} + {deduped_modeled_saved} != {maximum_tokens_avoided}"
        ))
        .into());
    }
    if tokens_avoided != average_tokens_avoided {
        return Err(io::Error::other(format!(
            "tokens_avoided compatibility alias does not match average: {tokens_avoided} != {average_tokens_avoided}"
        ))
        .into());
    }
    let observed_reads = token_json["observed_file_read_replacements"]
        .as_u64()
        .ok_or_else(|| io::Error::other("observed_file_read_replacements missing"))?;
    let modeled_reads = token_json["modeled_file_reads_avoided"]
        .as_u64()
        .ok_or_else(|| io::Error::other("modeled_file_reads_avoided missing"))?;
    let likely_reads = token_json["likely_file_reads_avoided"]
        .as_u64()
        .ok_or_else(|| io::Error::other("likely_file_reads_avoided missing"))?;
    if observed_reads.saturating_add(modeled_reads) != likely_reads {
        return Err(io::Error::other(format!(
            "file-read avoidance totals do not reconcile: {observed_reads} + {modeled_reads} != {likely_reads}"
        ))
        .into());
    }
    require_json_string(&token_json, &["read_avoidance_scope"], READ_AVOIDANCE_SCOPE)?;
    require_json_string(
        &token_json,
        &["read_avoidance_confidence"],
        READ_AVOIDANCE_CONFIDENCE_MODELED,
    )?;
    let buckets = token_json["buckets"]
        .as_array()
        .ok_or_else(|| io::Error::other("token buckets missing from json report"))?;
    if !buckets.iter().any(|bucket| {
        bucket["token_savings_bucket"] == "full_file_compression"
            && bucket["accuracy"] == "heuristic_estimate"
            && bucket["baseline_kind"] == "full_file"
            && bucket["confidence"] == "observed"
            && bucket["accounting_layer"] == "observed_delta"
    }) {
        return Err(io::Error::other("full-file compression token bucket missing").into());
    }
    if !buckets.iter().any(|bucket| {
        bucket["token_savings_bucket"] == "navigation_avoidance"
            && bucket["accuracy"] == "heuristic_estimate"
            && bucket["baseline_kind"] == "directory_walk"
            && bucket["confidence"] == "policy_estimate"
            && bucket["accounting_layer"] == "modeled_avoidance"
    }) {
        return Err(io::Error::other("directory-walk navigation token bucket missing").into());
    }
    if !buckets.iter().any(|bucket| {
        bucket["token_savings_bucket"] == "navigation_avoidance"
            && bucket["accuracy"] == "heuristic_estimate"
            && bucket["baseline_kind"] == "selected_candidates"
            && bucket["confidence"] == "inferred"
            && bucket["accounting_layer"] == "modeled_avoidance"
    }) {
        return Err(io::Error::other("selected-candidates navigation token bucket missing").into());
    }
    for (tokenizer, content, expected_tokens) in [
        ("cl100k_base", "word\n\nnext", 3),
        ("o200k_base", ".\n/", 1),
    ] {
        let calibration_repo = temp.path().join(format!("calibration-{tokenizer}"));
        fs::create_dir(&calibration_repo)?;
        fs::create_dir(calibration_repo.join(SRC_DIR_NAME))?;
        fs::write(
            calibration_repo.join(SRC_DIR_NAME).join("calibration.txt"),
            content,
        )?;
        let calibration_db = temp.path().join(format!("{tokenizer}.db"));
        drop(AtlasStore::open_for_project(
            &calibration_db,
            &calibration_repo,
        )?);
        Command::cargo_bin("projectatlas")?
            .arg("--db")
            .arg(&calibration_db)
            .arg("scan")
            .arg(&calibration_repo)
            .assert()
            .success();
        let calibration_output = Command::cargo_bin("projectatlas")?
            .arg("--format")
            .arg("json")
            .arg("--db")
            .arg(&calibration_db)
            .args(["token", "--tokenizer", tokenizer])
            .output()?;
        if !calibration_output.status.success() {
            return Err(io::Error::other("json token calibration command failed").into());
        }
        let calibration_json: Value = serde_json::from_slice(&calibration_output.stdout)?;
        require_json_string(&calibration_json, &["calibration", "tokenizer"], tokenizer)?;
        require_json_usize(&calibration_json, &["calibration", "files"], 1)?;
        require_json_usize(&calibration_json, &["calibration", "bytes"], content.len())?;
        require_json_usize(
            &calibration_json,
            &["calibration", "calibrated_tokens"],
            expected_tokens,
        )?;
    }
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["token", "--tokenizer", "unsupported"])
        .assert()
        .failure();
    let calls_before = token_json["calls"]
        .as_u64()
        .ok_or_else(|| io::Error::other("token calls missing before no-telemetry check"))?;
    Command::cargo_bin("projectatlas")?
        .env("COLUMNS", "100")
        .arg("--db")
        .arg(&db)
        .args(["token", "--view", "tui"])
        .assert()
        .success();
    let raw_token_after_view = Command::cargo_bin("projectatlas")?
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .arg("token")
        .output()?;
    if !raw_token_after_view.status.success() {
        return Err(io::Error::other("json token command after tui view failed").into());
    }
    let token_after_view: Value = serde_json::from_slice(&raw_token_after_view.stdout)?;
    let calls_after_view = token_after_view["calls"]
        .as_u64()
        .ok_or_else(|| io::Error::other("token calls missing after tui view"))?;
    if calls_before != calls_after_view {
        return Err(io::Error::other(format!(
            "token report view mutated call count: before {calls_before}, after {calls_after_view}"
        ))
        .into());
    }
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["summary", "src/main.rs"])
        .assert()
        .success();
    let raw_token_after_summary = Command::cargo_bin("projectatlas")?
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .arg("token")
        .output()?;
    if !raw_token_after_summary.status.success() {
        return Err(io::Error::other("json token command after summary failed").into());
    }
    let token_after_summary: Value = serde_json::from_slice(&raw_token_after_summary.stdout)?;
    let calls_after_summary = token_after_summary["calls"]
        .as_u64()
        .ok_or_else(|| io::Error::other("token calls missing after summary"))?;
    if calls_after_summary <= calls_after_view {
        return Err(io::Error::other(format!(
            "summary did not increase token telemetry calls: before {calls_after_view}, after {calls_after_summary}"
        ))
        .into());
    }
    let reads_after_summary = token_after_summary["likely_file_reads_avoided"]
        .as_u64()
        .ok_or_else(|| io::Error::other("likely_file_reads_avoided missing after summary"))?;
    if reads_after_summary <= likely_reads {
        return Err(io::Error::other(format!(
            "summary did not increase likely file reads avoided: before {likely_reads}, after {reads_after_summary}"
        ))
        .into());
    }
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["search", "helper_99", "--file-pattern", "*.rs"])
        .assert()
        .success();
    let raw_token_after_search = Command::cargo_bin("projectatlas")?
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .arg("token")
        .output()?;
    if !raw_token_after_search.status.success() {
        return Err(io::Error::other("json token command after search failed").into());
    }
    let token_after_search: Value = serde_json::from_slice(&raw_token_after_search.stdout)?;
    let calls_after_search = token_after_search["calls"]
        .as_u64()
        .ok_or_else(|| io::Error::other("token calls missing after search"))?;
    if calls_after_search <= calls_after_summary {
        return Err(io::Error::other(format!(
            "search did not increase token telemetry calls: before {calls_after_summary}, after {calls_after_search}"
        ))
        .into());
    }
    let reads_after_search = token_after_search["likely_file_reads_avoided"]
        .as_u64()
        .ok_or_else(|| io::Error::other("likely_file_reads_avoided missing after search"))?;
    if reads_after_search <= reads_after_summary {
        return Err(io::Error::other(format!(
            "search did not increase likely file reads avoided: before {reads_after_summary}, after {reads_after_search}"
        ))
        .into());
    }
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args([
            "slice",
            "src/main.rs",
            "--start-line",
            "3",
            "--end-line",
            "4",
        ])
        .assert()
        .success();
    let raw_token_after_slice = Command::cargo_bin("projectatlas")?
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .arg("token")
        .output()?;
    if !raw_token_after_slice.status.success() {
        return Err(io::Error::other("json token command after slice failed").into());
    }
    let token_after_slice: Value = serde_json::from_slice(&raw_token_after_slice.stdout)?;
    let calls_after_slice = token_after_slice["calls"]
        .as_u64()
        .ok_or_else(|| io::Error::other("token calls missing after slice"))?;
    if calls_after_slice <= calls_after_search {
        return Err(io::Error::other(format!(
            "slice did not increase token telemetry calls: before {calls_after_search}, after {calls_after_slice}"
        ))
        .into());
    }
    let reads_after_slice = token_after_slice["likely_file_reads_avoided"]
        .as_u64()
        .ok_or_else(|| io::Error::other("likely_file_reads_avoided missing after slice"))?;
    if reads_after_slice <= reads_after_search {
        return Err(io::Error::other(format!(
            "slice did not increase likely file reads avoided: before {reads_after_search}, after {reads_after_slice}"
        ))
        .into());
    }
    Command::cargo_bin("projectatlas")?
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .arg("--db")
        .arg(&db)
        .arg("overview")
        .assert()
        .success();
    let raw_token_after_no_telemetry = Command::cargo_bin("projectatlas")?
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .arg("token")
        .output()?;
    if !raw_token_after_no_telemetry.status.success() {
        return Err(io::Error::other("json token command after no-telemetry failed").into());
    }
    let token_after_no_telemetry: Value =
        serde_json::from_slice(&raw_token_after_no_telemetry.stdout)?;
    let calls_after = token_after_no_telemetry["calls"]
        .as_u64()
        .ok_or_else(|| io::Error::other("token calls missing after no-telemetry check"))?;
    if calls_after_slice != calls_after {
        return Err(io::Error::other(format!(
            "no-telemetry overview mutated call count: before {calls_after_slice}, after {calls_after}"
        ))
        .into());
    }

    let raw_trends = Command::cargo_bin("projectatlas")?
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args(["token", "--trend", "month"])
        .output()?;
    if !raw_trends.status.success() {
        return Err(io::Error::other("json token trend command failed").into());
    }
    let trends_json: Value = serde_json::from_slice(&raw_trends.stdout)?;
    require_json_string(&trends_json, &["window"], "month")?;
    require_json_string(&trends_json, &["detail_availability"], "retained")?;
    let periods = trends_json["periods"]
        .as_array()
        .ok_or_else(|| io::Error::other("trend periods missing"))?;
    if periods.is_empty() {
        return Err(io::Error::other("trend periods were empty").into());
    }
    if periods.iter().all(|period| {
        period
            .get("buckets")
            .and_then(Value::as_array)
            .is_none_or(Vec::is_empty)
    }) {
        return Err(io::Error::other("trend periods did not expose token buckets").into());
    }

    Command::cargo_bin("projectatlas")?
        .env("COLUMNS", "80")
        .arg("--db")
        .arg(&db)
        .args(["token", "--view", "tui"])
        .assert()
        .success()
        .stdout(predicate::str::contains("ProjectAtlas"))
        .stdout(predicate::str::contains("Token Impact"))
        .stdout(predicate::str::contains(
            "A V E R A G E   T O K E N S   A V O I D E D",
        ))
        .stdout(predicate::str::contains("Total Tokens Avoided"))
        .stdout(predicate::str::contains("Without ProjectAtlas"))
        .stdout(predicate::str::contains("With ProjectAtlas"))
        .stdout(predicate::str::contains("Average avoided"))
        .stdout(predicate::str::contains("Maximum avoided"))
        .stdout(predicate::str::contains(
            "N A V I G A T I O N   W O R K   A V O I D E D",
        ))
        .stdout(predicate::str::contains("File reads avoided"))
        .stdout(predicate::str::contains("Observed:"))
        .stdout(predicate::str::contains("Modeled:"))
        .stdout(predicate::str::contains("Broad folder walks skipped").not())
        .stdout(predicate::str::contains("Candidate files not opened").not())
        .stdout(predicate::str::contains("source steps account for").not())
        .stdout(predicate::str::contains("S A V I N G S"))
        .stdout(predicate::str::contains("S I G N A L"))
        .stdout(predicate::str::contains(
            "W H E R E   T H E   S A V I N G S   C A M E   F R O M",
        ))
        .stdout(predicate::str::contains("Summaries/slices"))
        .stdout(predicate::str::contains("Skipped folder"))
        .stdout(predicate::str::contains("Fewer candidates"))
        .stdout(predicate::str::contains(
            "C A L I B R A T I O N   &   N O T E S",
        ))
        .stdout(predicate::str::contains("Gross tokens: without").not())
        .stdout(predicate::str::contains("REQUESTED BENCHMARK EVIDENCE").not())
        .stdout(predicate::str::contains("latest").not())
        .stdout(predicate::str::contains("Saved-token trends").not());
    Command::cargo_bin("projectatlas")?
        .env("COLUMNS", "100")
        .arg("--db")
        .arg(&db)
        .args(["token", "--view", "tui", "--tokenizer", "cl100k_base"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Token Impact"))
        .stdout(predicate::str::contains("Tokenizer audit"))
        .stdout(predicate::str::contains("cl100k_base"));
    Command::cargo_bin("projectatlas")?
        .arg("--db")
        .arg(&db)
        .args(["token", "--view", "tui", "--trend", "month"])
        .assert()
        .success()
        .stdout(predicate::str::contains("ProjectAtlas Token Trends"))
        .stdout(predicate::str::contains(
            "S A V E D   T O K E N S   T R E N D",
        ))
        .stdout(predicate::str::contains("period"))
        .stdout(predicate::str::contains("saved"));
    Command::cargo_bin("projectatlas")?
        .arg("--db")
        .arg(&db)
        .args([
            "token", "--view", "tui", "--trend", "month", "--theme", "light",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\u{1b}["))
        .stdout(predicate::str::contains("ProjectAtlas Token Trends"))
        .stdout(predicate::str::contains(
            "S A V E D   T O K E N S   T R E N D",
        ))
        .stdout(predicate::str::contains("48;2;246;242;232"))
        .stdout(predicate::str::contains("38;2;22;128;72"));
    Command::cargo_bin("projectatlas")?
        .arg("--db")
        .arg(&db)
        .args(["token", "--trend", "month", "--tokenizer", "o200k_base"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "--tokenizer is only supported for token overview reports",
        ));
    Ok(())
}

/// Write a synthetic fully matched variant of the published benchmark.
fn write_fully_matched_benchmark_fixture(destination: &Path) -> Result<(), Box<dyn Error>> {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(AGENT_EFFICIENCY_BENCHMARK_PATH);
    let mut artifact: Value = serde_json::from_slice(&fs::read(source)?)?;
    let runs = artifact
        .get_mut("runs")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| io::Error::other("benchmark runs are missing"))?;
    let frozen_trace = runs
        .iter()
        .find(|run| {
            run.get("arm").and_then(Value::as_str) == Some("v0.3.26")
                && run.get("execution_status").and_then(Value::as_str) == Some("completed")
        })
        .and_then(|run| run.get("trace"))
        .cloned()
        .ok_or_else(|| io::Error::other("completed frozen benchmark trace is missing"))?;
    for run in runs {
        if run.get("case").and_then(Value::as_str) == Some("huge-vscode")
            && run.get("arm").and_then(Value::as_str) == Some("v0.3.26")
        {
            let run = run
                .as_object_mut()
                .ok_or_else(|| io::Error::other("benchmark run is not an object"))?;
            run.insert(
                "execution_status".to_string(),
                Value::String("completed".to_string()),
            );
            run.insert("trace".to_string(), frozen_trace.clone());
        }
    }

    let aggregate = artifact
        .get_mut("aggregate")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| io::Error::other("benchmark aggregate is missing"))?;
    aggregate.insert("completed".to_string(), Value::from(45));
    aggregate.insert("failed".to_string(), Value::from(0));
    let groups = aggregate
        .get_mut("groups")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| io::Error::other("benchmark groups are missing"))?;
    let matched_group = groups
        .get("huge-vscode/plain")
        .cloned()
        .ok_or_else(|| io::Error::other("matched benchmark donor group is missing"))?;
    let frozen_group = groups
        .get_mut("huge-vscode/v0.3.26")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| io::Error::other("frozen benchmark group is missing"))?;
    let frozen_run_ids = frozen_group
        .get("run_ids")
        .cloned()
        .ok_or_else(|| io::Error::other("frozen benchmark run ids are missing"))?;
    *frozen_group = matched_group
        .as_object()
        .cloned()
        .ok_or_else(|| io::Error::other("matched benchmark group is not an object"))?;
    frozen_group.insert("run_ids".to_string(), frozen_run_ids);

    let comparisons = aggregate
        .get_mut("comparisons")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| io::Error::other("benchmark comparisons are missing"))?;
    let matched_comparison = comparisons
        .get("huge-vscode/v0.4-vs-plain")
        .cloned()
        .ok_or_else(|| io::Error::other("matched benchmark comparison is missing"))?;
    comparisons.insert(
        "huge-vscode/v0.4-vs-v0.3.26".to_string(),
        matched_comparison,
    );
    fs::write(destination, serde_json::to_vec(&artifact)?)?;
    Ok(())
}

/// Run one telemetry-disabled JSON token overview.
fn token_overview_json(
    repo: &Path,
    database: &Path,
    benchmark_results: Option<&str>,
) -> Result<Value, Box<dyn Error>> {
    let mut command = Command::cargo_bin("projectatlas")?;
    command
        .current_dir(repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args(["--format", "json", "--db"])
        .arg(database)
        .arg("token");
    if let Some(path) = benchmark_results {
        command.args(["--benchmark-results", path]);
    }
    let output = command.output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "token overview failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ))
        .into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// Compare adapter payloads while allowing equivalent floating-point text round-trips.
fn json_values_equivalent(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(left), Value::Number(right)) => left
            .as_f64()
            .zip(right.as_f64())
            .is_some_and(|(left, right)| {
                (left - right).abs() <= f64::EPSILON * 8.0 * left.abs().max(right.abs()).max(1.0)
            }),
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| json_values_equivalent(left, right))
        }
        (Value::Object(left), Value::Object(right)) => {
            left.len() == right.len()
                && left.iter().all(|(key, left)| {
                    right
                        .get(key)
                        .is_some_and(|right| json_values_equivalent(left, right))
                })
        }
        _ => left == right,
    }
}

#[test]
fn mcp_tools_list_preserves_frozen_contracts_without_index_state() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    let atlas_dir = repo.join(ATLAS_DIR_NAME);
    fs::create_dir_all(&atlas_dir)?;
    let database = atlas_dir.join("projectatlas.db");
    let executable = mcp_contract_executable();

    let inventory = run_mcp_contract_inventory(&executable, &repo, &database)?;
    assert_frozen_mcp_surfaces_compatible(&inventory)?;
    let response = mcp_response(&inventory, 2)?;
    let tools = response
        .get("result")
        .and_then(|result| result.get("tools"))
        .and_then(Value::as_array)
        .ok_or_else(|| io::Error::other("MCP tools/list response omitted tools"))?;
    assert_codex_bridge_compatible_input_schemas(tools)?;
    for name in ["atlas_scan", "atlas_symbols_build", "atlas_watch_once"] {
        let mut regressed = response.clone();
        let regressed_tools = regressed["result"]["tools"]
            .as_array_mut()
            .ok_or_else(|| io::Error::other("regression control omitted tools"))?;
        let tool = regressed_tools
            .iter_mut()
            .find(|tool| tool["name"] == name)
            .ok_or_else(|| io::Error::other(format!("regression control omitted {name}")))?;
        tool["inputSchema"]["properties"]["timeout_seconds"]["description"] =
            json!("Stop starting parser work after this many seconds.");
        if assert_frozen_mcp_surfaces_compatible(&serde_json::to_string(&regressed)?).is_ok() {
            return Err(io::Error::other(format!(
                "indexing timeout contract admitted parser-only prose for {name}"
            ))
            .into());
        }
    }

    if database.exists() || fs::read_dir(&atlas_dir)?.next().is_some() {
        return Err(io::Error::other(
            "tools/list created project index state while advertising schemas",
        )
        .into());
    }
    Ok(())
}

#[test]
fn memory_atlas_cli_and_mcp_share_scoped_authored_state() -> Result<(), Box<dyn Error>> {
    let fixture = tempfile::tempdir()?;
    let primary = fixture.path().join("primary");
    let sibling = fixture.path().join("sibling");
    let absent = fixture.path().join("absent");
    for root in [&primary, &sibling, &absent] {
        fs::create_dir(root)?;
        fs::write(
            root.join("lib.rs"),
            "pub mod outer {\n  pub mod middle {\n    pub fn expired_declaration() {}\n  }\n}\n",
        )?;
    }
    let command = |root: &Path| -> Result<Command, Box<dyn Error>> {
        let mut command = Command::cargo_bin("projectatlas")?;
        command
            .current_dir(root)
            .env("PROJECTATLAS_NO_TELEMETRY", "1");
        Ok(command)
    };
    let catalog = primary.join(ARCHITECTURE_CATALOG_FILE);
    let mut model = json!({"version":1,"root_view":"reader","views":[{
        "id":"reader","kind":"flow","title":"Read","edges":[],
        "explanation":{"purpose":"Display","responsibility":"Read","specification":"SPEC.md"},
        "elements":[{"id":"reader-node","label":"Read","source":{"path":"lib.rs","symbol":"expired_declaration"}}]
    }]});
    fs::write(&catalog, serde_json::to_vec(&model)?)?;
    fs::write(primary.join("SPEC.md"), "[Read](lib.rs)\n")?;
    fs::write(sibling.join("AGENTS.md"), "private-guide-body-canary")?;
    fs::write(sibling.join(".gitignore"), "/memory-bank/\n")?;
    fs::create_dir(sibling.join("memory-bank"))?;
    fs::write(
        sibling.join("memory-bank/README.md"),
        "ignored-guide-canary",
    )?;
    fs::write(sibling.join("README.md"), "project overview")?;
    fs::create_dir(sibling.join(ARCHITECTURE_CATALOG_FILE))?;
    for root in [&primary, &sibling] {
        command(root)?.arg("scan").assert().success();
    }
    command(&absent)?
        .args(["memory", "status"])
        .assert()
        .failure();
    if absent.join(ATLAS_DIR_NAME).exists() {
        return Err(io::Error::other("memory status initialized an absent checkout").into());
    }

    let symbol = {
        let store =
            AtlasStore::open_read_only_for_project(&primary.join(PROJECT_DATABASE_PATH), &primary)?;
        let project = store
            .project_instance_id()?
            .ok_or_else(|| io::Error::other("memory fixture has no worktree identity"))?;
        let page = store.repository_graph_entities_by_path(
            project,
            &RepositoryNodePath::new(Path::new("lib.rs"))?,
            12,
        )?;
        page.rows
            .iter()
            .find_map(|entity| match entity.selector() {
                EntitySelector::Symbol { symbol }
                    if symbol.name.as_str() == "expired_declaration"
                        && symbol.parent.as_ref().is_some_and(|parent| {
                            parent.as_str().contains("outer") && parent.as_str().contains("middle")
                        }) =>
                {
                    Some(symbol.clone())
                }
                _ => None,
            })
            .ok_or_else(|| io::Error::other("fixture did not publish the qualified symbol"))?
    };
    {
        let store =
            AtlasStore::open_read_only_for_project(&primary.join(PROJECT_DATABASE_PATH), &primary)?;
        let mut batch = store.load_symbols_for_paths_bounded(
            &["lib.rs".to_owned()],
            projectatlas_db::SymbolBatchReadBudget::new(1, 128, 1024 * 1024)?,
            None,
        )?;
        let control = projectatlas_core::IndexWorkControl::new(
            projectatlas_core::IndexCancellation::new(),
            None,
        );
        let reference = json!({"kind":"symbol","path":symbol.file,"name":symbol.name,
             "symbol_kind":symbol.kind,"parent":symbol.parent,"signature":symbol.signature});
        for (field, value) in [
            ("parent", json!("other")),
            ("signature", json!("other()")),
            ("symbol_kind", json!("class")),
        ] {
            let mut other = reference.clone();
            other[field] = value;
            if projectatlas_service::memory::memory_declaration_matches(
                &store,
                &batch,
                &serde_json::from_value(other)?,
                &control,
            )? {
                return Err(
                    io::Error::other("diagram accepted a mismatched canonical selector").into(),
                );
            }
        }
        let reference = serde_json::from_value(reference)?;
        let matches = |rows, work| {
            projectatlas_service::memory::memory_declaration_matches(&store, rows, &reference, work)
        };
        let mut exhausted = batch.clone();
        exhausted.work.decoded_bytes = projectatlas_db::MAX_SYMBOL_BATCH_DECODED_BYTES;
        if !matches!(
            matches(&exhausted, &control),
            Err(projectatlas_service::ServiceError::ResourceLimit { .. })
        ) {
            return Err(io::Error::other("qualification exceeded its allocation bound").into());
        }
        let cancelled = projectatlas_core::IndexWorkControl::new(
            projectatlas_core::IndexCancellation::new(),
            None,
        );
        cancelled.cancel();
        let expired = projectatlas_core::IndexWorkControl::new(
            projectatlas_core::IndexCancellation::new(),
            Some(std::time::Duration::ZERO),
        );
        for work in [&cancelled, &expired] {
            if !matches!(
                matches(&batch, work),
                Err(projectatlas_service::ServiceError::Db(
                    projectatlas_db::DbError::IndexWork(_)
                ))
            ) {
                return Err(
                    io::Error::other("qualification lost work cancellation or expiry").into(),
                );
            }
        }
        batch.truncated = true;
        if projectatlas_service::memory::memory_declaration_matches(
            &store, &batch, &reference, &control,
        )? {
            return Err(io::Error::other("partial declaration batch proved a binding").into());
        }
    }
    let authored = "Verified technical context for the selected worktree";
    let write = json!({"scope":"shared_context", "expected_revision":"0", "upsert":[
        {"key":"workspace", "summary":authored, "review":"reviewed",
         "lifecycle":{"state":"current"}, "body":{"kind":"technical_context"},
         "references":[{"kind":"symbol","path":symbol.file,"name":symbol.name,
             "symbol_kind":symbol.kind,"parent":symbol.parent,"signature":symbol.signature}]},
    ]});
    command(&primary)?
        .args(["memory", "update", "--input", "-"])
        .write_stdin(write.to_string())
        .assert()
        .success();
    let mut same = write.clone();
    same["expected_revision"] = json!("1");
    command(&primary)?
        .args(["memory", "update", "--quiet", "--input", "-"])
        .write_stdin(same.to_string())
        .assert()
        .success()
        .stdout("");
    let json_memory = |root: &Path, args: &[&str]| -> Result<Value, Box<dyn Error>> {
        let output = command(root)?
            .args(["--format", "json", "memory"])
            .args(args)
            .assert()
            .success();
        Ok(serde_json::from_slice(&output.get_output().stdout)?)
    };
    let expected = json_memory(&primary, &["read"])?;
    require_json_string(&expected, &["sequence"], "1")?;
    require_json_usize(&expected, &["returned"], 1)?;
    let source = json_memory(&primary, &["read", "--source"])?;
    let diagram = &source["navigation"][0]["architecture"];
    require_json_string(diagram, &["status"], "mapped")?;
    require_json_string(diagram, &["view"], "reader")?;
    require_json_string(diagram, &["element"], "reader-node")?;
    require_json_string(diagram, &["specification"], "SPEC.md")?;
    if expected["navigation"][0].get("architecture").is_some() {
        return Err(io::Error::other("unverified recovery acquired a diagram binding").into());
    }
    require_json_string(&source, &["navigation", "0", "state"], "current_symbol")?;
    require_json_usize(&json_memory(&sibling, &["read"])?, &["returned"], 0)?;
    let empty = json_memory(&sibling, &["read", "--source"])?;
    require_json_string(&empty, &["sequence"], "0")?;
    require_json_string(&empty, &["warnings", "0"], "empty")?;
    require_json_usize(&empty, &["returned"], 0)?;
    require_json_array_len(&empty, &["navigation"], 2)?;
    require_json_string(&empty, &["navigation", "0", "state"], "indexed_candidate")?;
    require_json_string(&empty, &["navigation", "0", "path"], "AGENTS.md")?;
    require_json_string(&empty, &["navigation", "1", "path"], "README.md")?;
    require_json_string(
        &empty,
        &["navigation", "1", "next_call", "capability"],
        "summary",
    )?;
    let unverified = json_memory(&sibling, &["read"])?;
    require_json_string(&unverified, &["discovery", "capability"], "overview")?;
    if unverified.get("navigation").is_some() {
        return Err(io::Error::other("unverified read discovered guide paths").into());
    }
    let discover =
        json!({"scope":{"view":"shared_context"},"source":true,"query":"expired declaration"});
    let task_read = |root: &Path| -> Result<Value, Box<dyn Error>> {
        let reply = command(root)?
            .args(["--format", "json", "memory", "read", "--input", "-"])
            .write_stdin(discover.to_string())
            .assert()
            .success();
        Ok(serde_json::from_slice(&reply.get_output().stdout)?)
    };
    let task = task_read(&sibling)?;
    require_json_string(&task, &["discovery", "capability"], "next")?;
    require_json_string(&task, &["discovery", "query"], "expired declaration")?;
    let populated = task_read(&primary)?;
    require_json_usize(&populated, &["returned"], 1)?;
    if populated.get("discovery").is_some() {
        return Err(io::Error::other("ranking query suppressed reviewed context").into());
    }
    let preview = json_memory(&primary, &["compact"])?;
    let token = preview["preview_token"]
        .as_str()
        .ok_or_else(|| io::Error::other("memory preview did not provide an apply token"))?;
    let applied = json_memory(&primary, &["compact", "--apply", "--preview-token", token])?;
    require_json_bool(&applied, &["applied"], false)?;
    require_json_string(&json_memory(&primary, &["validate"])?, &["sequence"], "1")?;

    let plain = json!({"compact":true, "project_path":primary});
    // Keep an exact cursor and an explicit omission even when the diagram
    // route would exceed the minimum recovery budget in either encoding.
    let tight = fixture.path().join("tight");
    fs::create_dir(&tight)?;
    fs::write(tight.join("reader.ts"), "export function read(){}\n")?;
    fs::write(
        tight.join(ARCHITECTURE_CATALOG_FILE),
        serde_json::to_vec(&json!({
            "version":1,"root_view":"b".repeat(80),"views":[{
            "id":"b".repeat(80),"kind":"system","title":"Task","elements":[{
            "id":"a".repeat(80),"label":"Task","source":{"path":"reader.ts"}}],"edges":[]}]
        }))?,
    )?;
    command(&tight)?.arg("init").assert().success();
    fs::write(
        tight.join(".projectatlas/config.toml"),
        "[memory_atlas]\nrecovery_bytes=2048\nrecovery_rows=1\n",
    )?;
    command(&tight)?
        .args(["watch", "--once"])
        .assert()
        .success();
    let fact = |key: &str| {
        json!({"key":key,"summary":"X".repeat(605),"review":"reviewed",
        "lifecycle":{"state":"current"},"body":{"kind":"technical_context"},
        "references":[{"kind":"file","path":"reader.ts"}]})
    };
    command(&tight)?.args(["memory","update","--input","-"]).write_stdin(json!({
        "scope":"shared_context","expected_revision":"0","upsert":[fact("first"),fact("second")]
    }).to_string()).assert().success();
    let small_page = json_memory(&tight, &["read", "--source"])?;
    require_json_string(
        &small_page,
        &["navigation", "0", "architecture", "status"],
        "output_limit",
    )?;
    let cursor = small_page["next_cursor"]
        .as_str()
        .ok_or_else(|| io::Error::other("lost bounded cursor"))?;
    let second = command(&tight)?
        .args(["--format", "json", "memory", "read", "--input", "-"])
        .write_stdin(
            json!({"scope":{"view":"shared_context"},"source":true,"cursor":cursor}).to_string(),
        )
        .assert()
        .success();
    let next: Value = serde_json::from_slice(&second.get_output().stdout)?;
    if next["outcome"] == small_page["outcome"]
        || !next["next_cursor"].is_null()
        || second.get_output().stdout.len() > 2048
    {
        return Err(io::Error::other("diagram budget changed continuation behavior").into());
    }
    let recovery = json!({
        "compact":true, "project_path":primary, "recovery":{"scope":{"view":"shared_context"}},
    });
    let call = |id, name, arguments| {
        json!({
            "jsonrpc":"2.0", "id":id, "method":"tools/call",
            "params":{"name":name, "arguments":arguments},
        })
    };
    let messages = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2024-11-05","capabilities":{},
            "clientInfo":{"name":"projectatlas-memory-e2e","version":"0.1.0"}
        }}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized","params":{}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        call(3, "atlas_session_brief", plain),
        call(4, "atlas_session_brief", recovery),
        call(10,"atlas_memory",json!({"project_path":primary,"request":{"scope":{"view":"shared_context"},"source":true}})),
        call(11,"atlas_session_brief",json!({"project_path":primary,"compact":true,"recovery":{"scope":{"view":"shared_context"},"source":true}})),
        call(12,"atlas_memory",json!({"project_path":tight,"request":{"scope":{"view":"shared_context"},"source":true}})),
        call(5, "atlas_memory", json!({"project_path":primary})),
        call(6, "atlas_memory", json!({"project_path":sibling,"request":discover})),
        call(9, "atlas_session_brief", json!({"project_path":sibling,"compact":true,"recovery":discover})),
        call(8, "atlas_memory_update", json!({
            "project_path":sibling, "request":{"scope":"bad","secret":"invalid-memory-input-canary"},
        })),
    ].map(|message| message.to_string());
    let exchange = |messages: &[String]| {
        run_mcp_stdio_with_env(
            &mcp_contract_executable(),
            &primary,
            &["mcp".to_owned()],
            messages,
            &[("PROJECTATLAS_NO_TELEMETRY", Some("1"))],
        )
    };
    let stdout = exchange(&messages)?;
    let replies = stdout
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    let response = |id| {
        replies
            .iter()
            .find(|response| response["id"] == json!(id))
            .ok_or_else(|| io::Error::other(format!("MCP response {id} missing")))
    };
    let inventory = response(2)?["result"]["tools"]
        .as_array()
        .ok_or_else(|| io::Error::other("MCP inventory missing"))?;
    if inventory.len() != 45
        || ["atlas_memory", "atlas_memory_update"]
            .iter()
            .any(|name| !inventory.iter().any(|tool| tool["name"] == *name))
    {
        return Err(io::Error::other(
            "MCP memory tool inventory differs from the accepted contract",
        )
        .into());
    }
    let bounded = mcp_tool_text(&stdout, 12)?;
    let small: Value = toon_format::decode_default(&bounded)?;
    require_json_string(
        &small,
        &["navigation", "0", "architecture", "status"],
        "output_limit",
    )?;
    if small["next_cursor"].as_str().is_none() || bounded.len() > 2048 {
        return Err(io::Error::other("MCP lost cursor or exceeded recovery budget").into());
    }
    let mapped: Value = toon_format::decode_default(&mcp_tool_text(&stdout, 10)?)?;
    if !json_values_equivalent(&source["navigation"], &mapped["navigation"])
        || !mcp_tool_text(&stdout, 11)?.contains("reader-node")
    {
        return Err(io::Error::other("verified CLI and MCP architecture recovery differ").into());
    }
    let from_mcp: Value = toon_format::decode_default(&mcp_tool_text(&stdout, 5)?)?;
    for id in [6, 9] {
        let reply = mcp_tool_text(&stdout, id)?;
        if !reply.contains("expired declaration")
            || !reply.contains("indexed_candidate")
            || !reply.contains("AGENTS.md")
            || !reply.contains("README.md")
            || reply.contains("memory-bank/")
            || reply.contains("guide-body-canary")
            || reply.contains(authored)
        {
            return Err(
                io::Error::other("empty recovery lost guidance provenance or isolation").into(),
            );
        }
    }
    let ordinary_brief = mcp_tool_text(&stdout, 3)?;
    let recovery_brief = mcp_tool_text(&stdout, 4)?;
    if !json_values_equivalent(&expected["outcome"], &from_mcp["outcome"])
        || ordinary_brief.contains(authored)
        || ordinary_brief.contains("omitted_for_recovery")
        || !recovery_brief.contains(authored)
        || !recovery_brief.contains("omitted_for_recovery")
        || mcp_tool_text(&stdout, 6)?.contains(authored)
        || response(8)?["result"]["isError"] != true
        || mcp_tool_text(&stdout, 8)?.contains("invalid-memory-input-canary")
    {
        return Err(io::Error::other(
            "MCP memory parity, explicit recovery or scope isolation failed",
        )
        .into());
    }
    // Requests in one batch may run concurrently. Finish both empty sibling
    // reads and the rejected input check before publishing the sibling fact.
    let [initialize, initialized, ..] = messages;
    let written = exchange(&[
        initialize,
        initialized,
        call(
            7,
            "atlas_memory_update",
            json!({"project_path":sibling,"request":write}),
        )
        .to_string(),
    ])?;
    let receipt: Value = toon_format::decode_default(&mcp_tool_text(&written, 7)?)?;
    require_json_string(&receipt, &["status"], "changed")?;
    require_json_string(&json_memory(&sibling, &["status"])?, &["sequence"], "1")?;

    let original = fs::read(&catalog)?;
    let mut duplicate = model["views"][0]["elements"][0].clone();
    duplicate["id"] = json!("other");
    model["views"][0]["elements"]
        .as_array_mut()
        .ok_or_else(|| io::Error::other("missing fixture elements"))?
        .push(duplicate);
    for (bytes, status) in [
        (serde_json::to_vec(&model)?, "ambiguous"),
        (b"{}".to_vec(), "unavailable"),
        (original, "mapped"),
    ] {
        fs::write(&catalog, bytes)?;
        let pending = json_memory(&primary, &["read", "--source"])?;
        if pending["navigation"][0].get("architecture").is_some() {
            return Err(io::Error::other("dirty catalog retained the previous binding").into());
        }
        command(&primary)?
            .args(["watch", "--once"])
            .assert()
            .success();
        let recovered = json_memory(&primary, &["read", "--source"])?;
        require_json_string(
            &recovered,
            &["navigation", "0", "architecture", "status"],
            status,
        )?;
        require_json_string(&recovered, &["sequence"], "1")?;
    }
    fs::write(primary.join("lib.rs"), "pub fn ready() -> bool { false }\n")?;
    let stale = json_memory(&primary, &["read", "--source"])?;
    require_json_string(&stale, &["sequence"], "1")?;
    require_json_string(&stale, &["warnings", "0"], "source_refresh_required")?;
    command(&primary)?
        .args(["watch", "--once"])
        .assert()
        .success();
    let fresh = json_memory(&primary, &["read", "--source"])?;
    require_json_string(&fresh, &["sequence"], "1")?;
    require_json_string(&fresh, &["navigation", "0", "state"], "unresolved_symbol")?;
    require_json_string(
        &fresh,
        &["navigation", "0", "reference", "name"],
        "expired_declaration",
    )?;
    if fresh["structural_generation"].as_u64().unwrap_or_default() == 0
        || !json_values_equivalent(&expected["outcome"], &fresh["outcome"])
    {
        return Err(
            io::Error::other("source refresh changed authored memory or did not publish").into(),
        );
    }
    command(&primary)?
        .args(["symbols", "build"])
        .assert()
        .success();
    require_json_string(&json_memory(&primary, &["status"])?, &["sequence"], "1")?;

    let update_goal = |revision, summary| -> Result<(), Box<dyn Error>> {
        let update = json!({
            "scope":"shared_context", "expected_revision":revision, "upsert":[
                {"key":"workspace-goal", "summary":summary, "review":"reviewed",
                 "lifecycle":{"state":"current"}, "body":{"kind":"project_goal"}},
            ],
        });
        command(&primary)?
            .args(["memory", "update", "--input", "-"])
            .write_stdin(update.to_string())
            .assert()
            .success();
        Ok(())
    };
    update_goal("1", "Verified first project goal")?;
    let read = json!({"scope":{"view":"shared_context"},"limit":1,"mode":"list"});
    let first = command(&primary)?
        .args(["--format", "json", "memory", "read", "--input", "-"])
        .write_stdin(read.to_string())
        .output()?;
    if !first.status.success() {
        return Err(io::Error::other("memory page request failed").into());
    }
    let first: Value = serde_json::from_slice(&first.stdout)?;
    let cursor = first["next_cursor"]
        .as_str()
        .ok_or_else(|| io::Error::other("memory list lost its continuation"))?;
    update_goal("2", "Verified next project goal")?;
    let continued =
        json!({"scope":{"view":"shared_context"},"limit":1,"mode":"list","cursor":cursor});
    command(&primary)?
        .args(["--format", "json", "memory", "read", "--input", "-"])
        .write_stdin(continued.to_string())
        .assert()
        .failure()
        .stderr(predicate::str::contains("continuation is stale"));
    let current = json_memory(&primary, &["read"])?;
    require_json_usize(&current, &["returned"], 2)?;
    require_json_string(
        &current,
        &["outcome", "facts", "0", "fact", "summary"],
        "Verified next project goal",
    )?;
    // Four direct anchors must leave room for governing guidance and task ranking.
    fs::create_dir(absent.join(SRC_DIR_NAME))?;
    for name in [
        "AGENTS.md",
        "src/AGENTS.md",
        "src/main.rs",
        "b.rs",
        "c.rs",
        "d.rs",
    ] {
        fs::write(absent.join(name), "fixture")?;
    }
    command(&absent)?.arg("scan").assert().success();
    let target = json!({
        "project_instance": json_memory(&absent, &["status"])?["project_instance"],
        "agent_instance":"reader", "assignment":"1-reader"
    });
    let scope =
        ["src/main.rs", "b.rs", "c.rs", "d.rs"].map(|path| json!({"kind":"file","path":path}));
    let admission = json!({
        "scope":"assignment","target":target,"expected_revision":"0",
        "change":{"action":"admit","terms":{"outcome":"Review reader","completion":"Report findings","scope":scope}}
    });
    command(&absent)?
        .args(["memory", "update", "--input", "-"])
        .write_stdin(admission.to_string())
        .assert()
        .success();
    let read_agent = || -> Result<Value, Box<dyn Error>> {
        let request = json!({"scope":{"view":"agent","target":target},"source":true});
        let reply = command(&absent)?
            .args(["--format", "json", "memory", "read", "--input", "-"])
            .write_stdin(request.to_string())
            .assert()
            .success();
        Ok(serde_json::from_slice(&reply.get_output().stdout)?)
    };
    let agent = read_agent()?;
    require_json_string(&agent, &["sequence"], "1")?;
    require_json_array_len(&agent, &["navigation"], 3)?;
    require_json_string(&agent, &["navigation", "0", "path"], "AGENTS.md")?;
    require_json_string(&agent, &["navigation", "1", "path"], "src/AGENTS.md")?;
    require_json_string(&agent, &["navigation", "2", "path"], "src/main.rs")?;
    require_json_string(&agent, &["discovery", "query"], "Review reader")?;
    if !agent["warnings"]
        .as_array()
        .is_some_and(|warnings| warnings.contains(&json!("navigation_limit")))
    {
        return Err(io::Error::other("recovery hid guide truncation").into());
    }
    let replaced = absent.join("src/main.rs");
    fs::remove_file(&replaced)?;
    fs::create_dir(&replaced)?;
    fs::write(replaced.join("moved.rs"), "fixture")?;
    let dirty = read_agent()?;
    if dirty.get("discovery").is_some() || dirty.to_string().contains("indexed_candidate") {
        return Err(io::Error::other("dirty checkout offered a fresh route").into());
    }
    command(&absent)?
        .args(["watch", "--once"])
        .assert()
        .success();
    let replaced = read_agent()?;
    require_json_string(&replaced, &["sequence"], "1")?;
    require_json_string(&replaced, &["navigation", "1", "state"], "missing_path")?;

    Ok(())
}

#[test]
fn memory_atlas_projects_active_assignments_and_explicit_handoffs() -> Result<(), Box<dyn Error>> {
    let root = tempfile::tempdir()?;
    let command = || -> Result<Command, Box<dyn Error>> {
        let mut command = Command::cargo_bin("projectatlas")?;
        command
            .current_dir(root.path())
            .env("PROJECTATLAS_NO_TELEMETRY", "1")
            .args(["--format", "json"]);
        Ok(command)
    };
    command()?.args(["init", "--no-scan"]).assert().success();
    let run = |args: &[&str], input: Option<&Value>| -> Result<Value, Box<dyn Error>> {
        let mut cmd = command()?;
        cmd.arg("memory").args(args);
        if let Some(input) = input {
            cmd.args(["--input", "-"]).write_stdin(input.to_string());
        }
        let output = cmd.assert().success();
        Ok(serde_json::from_slice(&output.get_output().stdout)?)
    };
    let state = run(&["status"], None)?;
    let target = json!({
        "project_instance":state["project_instance"], "agent_instance":"storage-worker",
        "assignment":"1-storage-review",
    });
    let admit = json!({
        "scope":"assignment", "target":target, "expected_revision":"0",
        "change":{"action":"admit", "terms":{"outcome":"Review storage",
                   "constraints":"private-terms-canary", "completion":"Return evidence"}},
    });
    let admitted = run(&["update"], Some(&admit))?;
    require_json_string(&admitted, &["status"], "changed")?;
    let checkpoint = json!({
        "scope":"checkpoint", "target":target, "expected_revision":"0",
        "assignment_revision":admitted["revision"],
        "change":{"action":"replace", "checkpoint":{
            "progress":"private-progress-canary", "next_action":"Return evidence"
        }, "handoff":{"summary":"Shared evidence from the storage review"}},
    });
    let saved = run(&["update"], Some(&checkpoint))?;
    require_json_string(&saved, &["status"], "changed")?;
    let assignment_list = run(&["read"], Some(&json!({"scope":{"view":"assignments"}})))?;
    require_json_array_len(&assignment_list, &["outcome", "assignments"], 1)?;
    let read = |view| {
        run(
            &["read"],
            Some(&json!({"scope":{"view":view,"target":target}})),
        )
    };
    let agent = read("agent")?;
    require_json_string(
        &agent,
        &["outcome", "checkpoint", "checkpoint", "progress"],
        "private-progress-canary",
    )?;
    let handoff = read("handoff")?;
    let published = handoff["outcome"]["handoff"].to_string();
    if !published.contains("Shared evidence from the storage review")
        || published.contains("private-progress-canary")
        || assignment_list.to_string().contains("private-terms-canary")
    {
        return Err(io::Error::other(
            "shared scopes exposed private assignment or checkpoint data",
        )
        .into());
    }

    let completed = run(
        &["update"],
        Some(&json!({
            "scope":"assignment", "target":target, "expected_revision":admitted["revision"],
            "change":{"action":"complete"},
        })),
    )?;
    require_json_string(&completed, &["status"], "changed")?;
    let mut stale_checkpoint = checkpoint;
    stale_checkpoint["assignment_revision"] = completed["revision"].clone();
    stale_checkpoint["expected_revision"] = saved["revision"].clone();
    require_json_string(
        &run(&["update"], Some(&stale_checkpoint))?,
        &["status"],
        "assignment_unavailable",
    )?;
    if !read("handoff")?["outcome"]["handoff"].is_null() {
        return Err(io::Error::other("completed assignment retained a live handoff").into());
    }
    Ok(())
}

#[test]
fn agent_efficiency_cli_mcp_contract_is_typed_read_only_and_isolated() -> Result<(), Box<dyn Error>>
{
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir_all(repo.join(SRC_DIR_NAME))?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("lib.rs"),
        "pub fn atlas() {}\n",
    )?;
    let database = temp.path().join("projectatlas.db");
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&database)
        .args(["scan", "."])
        .assert()
        .success();

    let published_source =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(AGENT_EFFICIENCY_BENCHMARK_PATH);
    let partial_path = repo.join(AGENT_EFFICIENCY_PARTIAL_FILE);
    let compatible_path = repo.join("compatible.json");
    let stale_path = repo.join("stale.json");
    let malformed_path = repo.join("malformed.json");
    let outside_path = temp.path().join("outside.json");
    fs::copy(&published_source, &partial_path)?;
    fs::copy(&published_source, &outside_path)?;
    write_fully_matched_benchmark_fixture(&compatible_path)?;
    let mut stale: Value = serde_json::from_slice(&fs::read(&published_source)?)?;
    stale
        .as_object_mut()
        .ok_or_else(|| io::Error::other("published benchmark is not an object"))?
        .insert("schema_version".to_string(), Value::from(2));
    fs::write(&stale_path, serde_json::to_vec(&stale)?)?;
    fs::write(&malformed_path, b"{")?;

    #[cfg(unix)]
    let indirect_argument = {
        std::os::unix::fs::symlink(&partial_path, repo.join("indirect.json"))?;
        "indirect.json"
    };
    #[cfg(windows)]
    let indirect_argument = {
        let junction_target = repo.join("benchmark-target");
        let junction = repo.join("indirect");
        fs::create_dir(&junction_target)?;
        fs::copy(
            &partial_path,
            junction_target.join(AGENT_EFFICIENCY_PARTIAL_FILE),
        )?;
        let output = StdCommand::new("cmd")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(&junction)
            .arg(&junction_target)
            .output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "failed to create benchmark reparse-point fixture: {}",
                String::from_utf8_lossy(&output.stderr)
            ))
            .into());
        }
        "indirect/partial.json"
    };

    let mcp_config = mcp_config_for_harness(&repo, &database, "mcp-json")?;
    let (mcp_command, mcp_args) = mcp_command_and_args(&mcp_config)?;
    let connection = Connection::open(&database)?;
    connection.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
    drop(connection);
    let unavailable = token_overview_json(&repo, &database, None)?;
    require_json_string(&unavailable, &["agent_efficiency", "state"], "unavailable")?;
    require_json_string(&unavailable, &["estimate_kind"], "heuristic")?;
    let database_before = fs::read(&database)?;
    let sidecars_before = ["-wal", "-shm", "-journal"].map(|suffix| {
        let path = sqlite_sidecar_path(&database, suffix);
        let bytes = path.exists().then(|| fs::read(&path)).transpose();
        (path, bytes)
    });
    let sidecars_before = sidecars_before
        .into_iter()
        .map(|(path, bytes)| Ok((path, bytes?)))
        .collect::<Result<Vec<_>, io::Error>>()?;
    let artifact_snapshots = [
        (&partial_path, fs::read(&partial_path)?),
        (&compatible_path, fs::read(&compatible_path)?),
        (&stale_path, fs::read(&stale_path)?),
        (&malformed_path, fs::read(&malformed_path)?),
        (&outside_path, fs::read(&outside_path)?),
    ];

    let partial = token_overview_json(&repo, &database, Some(AGENT_EFFICIENCY_PARTIAL_FILE))?;
    require_json_string(&partial, &["agent_efficiency", "state"], "partial")?;
    let source_head = partial
        .pointer("/agent_efficiency/artifact/candidate_source_head")
        .and_then(Value::as_str)
        .ok_or_else(|| io::Error::other("candidate source identity is missing"))?;
    for key in ["candidate_functional_head", "candidate_checklist_head"] {
        require_json_string(
            &partial,
            &["agent_efficiency", "artifact", key],
            source_head,
        )?;
    }
    require_json_usize(
        &partial,
        &[
            "agent_efficiency",
            "baselines",
            "0",
            "baseline_failed_trials",
        ],
        3,
    )?;
    let compatible = token_overview_json(&repo, &database, Some("compatible.json"))?;
    require_json_string(&compatible, &["agent_efficiency", "state"], "compatible")?;
    let stale = token_overview_json(&repo, &database, Some("stale.json"))?;
    require_json_string(&stale, &["agent_efficiency", "state"], "incompatible")?;
    let malformed = token_overview_json(&repo, &database, Some("malformed.json"))?;
    require_json_string(&malformed, &["agent_efficiency", "state"], "failed")?;
    let missing = token_overview_json(&repo, &database, Some("missing.json"))?;
    require_json_string(&missing, &["agent_efficiency", "state"], "failed")?;

    let toon = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .arg("--db")
        .arg(&database)
        .args([
            "token",
            "--benchmark-results",
            AGENT_EFFICIENCY_PARTIAL_FILE,
        ])
        .output()?;
    if !toon.status.success() {
        return Err(io::Error::other("TOON benchmark token overview failed").into());
    }
    let toon: Value = toon_format::decode_default(&String::from_utf8(toon.stdout)?)?;
    if !json_values_equivalent(
        &toon["token_savings"]["agent_efficiency"],
        &partial["agent_efficiency"],
    ) {
        return Err(io::Error::other("CLI JSON and TOON benchmark reports diverged").into());
    }

    let absolute_argument = outside_path.to_string_lossy().to_string();
    let messages = [
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"projectatlas-agent-efficiency-e2e","version":"0.1.0"}}}).to_string(),
        serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized","params":{}}).to_string(),
        serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"atlas_token_report","arguments":{"benchmark_results":AGENT_EFFICIENCY_PARTIAL_FILE}}}).to_string(),
        serde_json::json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"atlas_token_report","arguments":{"benchmark_results":"compatible.json"}}}).to_string(),
        serde_json::json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"atlas_token_report","arguments":{}}}).to_string(),
        serde_json::json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"atlas_token_report","arguments":{"benchmark_results":"stale.json"}}}).to_string(),
        serde_json::json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"atlas_token_report","arguments":{"benchmark_results":"malformed.json"}}}).to_string(),
        serde_json::json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"atlas_token_report","arguments":{"benchmark_results":"../outside.json"}}}).to_string(),
        serde_json::json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"atlas_token_report","arguments":{"benchmark_results":absolute_argument}}}).to_string(),
        serde_json::json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"atlas_token_report","arguments":{"benchmark_results":indirect_argument}}}).to_string(),
    ];
    let mcp_stdout = run_mcp_stdio_with_env(
        &mcp_command,
        &repo,
        &mcp_args,
        &messages,
        &[("PROJECTATLAS_NO_TELEMETRY", Some("1"))],
    )?;
    for (id, cli_report) in [
        (2, &partial),
        (3, &compatible),
        (4, &unavailable),
        (5, &stale),
        (6, &malformed),
    ] {
        let mcp: Value = toon_format::decode_default(&mcp_tool_text(&mcp_stdout, id)?)?;
        if !json_values_equivalent(
            &mcp["token_savings"]["agent_efficiency"],
            &cli_report["agent_efficiency"],
        ) {
            return Err(io::Error::other(format!(
                "MCP and CLI benchmark reports diverged for response {id}"
            ))
            .into());
        }
    }
    for id in [7, 8, 9] {
        if !mcp_tool_text(&mcp_stdout, id)?.contains("invalid input") {
            return Err(io::Error::other(format!(
                "MCP benchmark path boundary did not reject response {id}"
            ))
            .into());
        }
    }

    for path in [
        absolute_argument.as_str(),
        "../outside.json",
        indirect_argument,
    ] {
        Command::cargo_bin("projectatlas")?
            .current_dir(&repo)
            .env("PROJECTATLAS_NO_TELEMETRY", "1")
            .arg("--db")
            .arg(&database)
            .args(["token", "--benchmark-results", path])
            .assert()
            .failure()
            .stderr(predicate::str::contains("invalid input"));
    }

    if fs::read(&database)? != database_before {
        return Err(io::Error::other("benchmark reports mutated the SQLite database").into());
    }
    for (path, before) in artifact_snapshots {
        if fs::read(path)? != before {
            return Err(
                io::Error::other(format!("benchmark report rewrote {}", path.display())).into(),
            );
        }
    }
    for (path, before) in sidecars_before {
        let after = path.exists().then(|| fs::read(&path)).transpose()?;
        if after != before {
            return Err(io::Error::other(format!(
                "benchmark report changed SQLite sidecar {}: before={:?}, after={:?}",
                path.display(),
                before.as_ref().map(Vec::len),
                after.as_ref().map(Vec::len)
            ))
            .into());
        }
    }
    Ok(())
}

#[test]
fn large_repository_agent_funnel_stays_bounded() -> Result<(), Box<dyn Error>> {
    const MODULES: usize = 24;
    const FILES_PER_MODULE: usize = 24;
    const TOTAL_FILES: usize = MODULES * FILES_PER_MODULE;
    const TARGET_MODULE: usize = 17;
    const TARGET_FILE: usize = 13;
    const TARGET_PATH: &str = "src/module_17/file_13.rs";
    const SCAN_TIMEOUT_SECONDS: u64 = 60;

    let temp = tempfile::tempdir()?;
    let repo = temp.path().join("large-repo");
    fs::create_dir(&repo)?;
    fs::create_dir(repo.join(SRC_DIR_NAME))?;
    for module in 0..MODULES {
        let module_dir = repo.join(SRC_DIR_NAME).join(format!("module_{module:02}"));
        fs::create_dir(&module_dir)?;
        for file in 0..FILES_PER_MODULE {
            let mut source = String::from("//! Generated large repository fixture.\n\n");
            writeln!(&mut source, "pub struct Module{module:02}File{file:02};\n")?;
            writeln!(&mut source, "impl Module{module:02}File{file:02} {{")?;
            writeln!(
                &mut source,
                "    pub fn run(&self) -> usize {{ helper_{module:02}_{file:02}() }}"
            )?;
            writeln!(&mut source, "}}\n")?;
            writeln!(
                &mut source,
                "pub fn helper_{module:02}_{file:02}() -> usize {{ {} }}",
                module + file
            )?;
            if module == TARGET_MODULE && file == TARGET_FILE {
                writeln!(
                    &mut source,
                    "pub fn target_large_repo_marker() -> usize {{ helper_{module:02}_{file:02}() }}"
                )?;
            }
            fs::write(module_dir.join(format!("file_{file:02}.rs")), source)?;
        }
    }
    let db = temp.path().join("large-projectatlas.db");

    let scan_started = Instant::now();
    let raw_scan = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .arg("scan")
        .arg(&repo)
        .output()?;
    if !raw_scan.status.success() {
        return Err(io::Error::other(format!(
            "large repo scan failed: {}",
            String::from_utf8_lossy(&raw_scan.stderr)
        ))
        .into());
    }
    if scan_started.elapsed() > Duration::from_secs(SCAN_TIMEOUT_SECONDS) {
        return Err(io::Error::other(format!(
            "large repo scan exceeded 60s: {:?}",
            scan_started.elapsed()
        ))
        .into());
    }
    let scan_json: Value = serde_json::from_slice(&raw_scan.stdout)?;
    require_json_usize_at_least(&scan_json, &["overview", "files"], TOTAL_FILES)?;
    require_json_usize_at_least(&scan_json, &["symbols", "symbols"], TOTAL_FILES)?;
    require_json_usize_at_least(&scan_json, &["symbols", "summaries"], TOTAL_FILES)?;

    let files_started = Instant::now();
    let raw_files = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args([
            "files",
            "target_large_repo_marker",
            "--file-pattern",
            "*.rs",
            "--limit",
            "5",
        ])
        .output()?;
    if !raw_files.status.success() {
        return Err(io::Error::other("large repo files command failed").into());
    }
    if files_started.elapsed() > Duration::from_secs(15) {
        return Err(io::Error::other(format!(
            "large repo files query exceeded 15s: {:?}",
            files_started.elapsed()
        ))
        .into());
    }
    let files_text = String::from_utf8(raw_files.stdout)?;
    if !files_text.contains(TARGET_PATH) {
        return Err(io::Error::other(format!(
            "large repo files query did not find {TARGET_PATH}: {files_text}"
        ))
        .into());
    }

    let summary_started = Instant::now();
    let raw_summary = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args(["summary", TARGET_PATH, "--limit", "10"])
        .output()?;
    if !raw_summary.status.success() {
        return Err(io::Error::other("large repo summary command failed").into());
    }
    if summary_started.elapsed() > Duration::from_secs(15) {
        return Err(io::Error::other(format!(
            "large repo summary exceeded 15s: {:?}",
            summary_started.elapsed()
        ))
        .into());
    }
    let summary_json: Value = serde_json::from_slice(&raw_summary.stdout)?;
    require_json_string(&summary_json, &["file_path"], TARGET_PATH)?;
    require_json_usize_at_least(&summary_json, &["symbol_count"], 4)?;
    require_json_usize_at_least(&summary_json, &["total_methods"], 1)?;

    let raw_search = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args([
            "search",
            "target_large_repo_marker",
            "--file-pattern",
            "src/module_17/*.rs",
            "--limit",
            "5",
        ])
        .output()?;
    if !raw_search.status.success() {
        return Err(io::Error::other("large repo search command failed").into());
    }
    let search_json: Value = serde_json::from_slice(&raw_search.stdout)?;
    require_json_usize(&search_json, &["returned"], 1)?;
    require_json_string(&search_json, &["results", "0", "path"], TARGET_PATH)?;
    require_json_bool(&search_json, &["total_is_complete"], true)?;

    let raw_token = Command::cargo_bin("projectatlas")?
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .arg("token")
        .output()?;
    if !raw_token.status.success() {
        return Err(io::Error::other("large repo token command failed").into());
    }
    let token_json: Value = serde_json::from_slice(&raw_token.stdout)?;
    require_json_usize_at_least(&token_json, &["calls"], 3)?;
    require_json_i64_greater_than(&token_json, &["estimated_saved"], 0)?;
    Ok(())
}

#[test]
fn real_scan_resolves_import_alias_called_by_across_core_languages() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    fs::create_dir_all(repo.join(SRC_DIR_NAME).join("rust").join("no_alias"))?;
    fs::create_dir_all(repo.join(SRC_DIR_NAME).join("rust").join("module_alias"))?;
    fs::create_dir_all(repo.join(SRC_DIR_NAME).join("rust").join("function_alias"))?;
    fs::create_dir_all(repo.join(SRC_DIR_NAME).join("ts").join("no_alias"))?;
    fs::create_dir_all(repo.join(SRC_DIR_NAME).join("ts").join("named_alias"))?;
    fs::create_dir_all(repo.join(SRC_DIR_NAME).join("ts").join("api"))?;
    fs::create_dir_all(repo.join(SRC_DIR_NAME).join("py").join("package"))?;
    fs::create_dir_all(repo.join(SRC_DIR_NAME).join("py").join("package_entry"))?;
    fs::write(
        repo.join(SRC_DIR_NAME)
            .join("rust")
            .join("no_alias")
            .join("service.rs"),
        "pub fn run_no_alias() -> &'static str {\n    \"rust-no-alias\"\n}\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME)
            .join("rust")
            .join("no_alias")
            .join("main.rs"),
        "use crate::rust::no_alias::service;\n\nfn start_rust_no_alias() {\n    service::run_no_alias();\n}\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME)
            .join("rust")
            .join("module_alias")
            .join("service.rs"),
        "pub fn run_module_alias() -> &'static str {\n    \"rust-module-alias\"\n}\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME)
            .join("rust")
            .join("module_alias")
            .join("main.rs"),
        "use crate::rust::module_alias::service as rust_service;\n\nfn start_rust_module_alias() {\n    rust_service::run_module_alias();\n}\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME)
            .join("rust")
            .join("function_alias")
            .join("service.rs"),
        "pub fn run_function_alias() -> &'static str {\n    \"rust-function-alias\"\n}\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME)
            .join("rust")
            .join("function_alias")
            .join("main.rs"),
        "use crate::rust::function_alias::service::run_function_alias as run_rust_function;\n\nfn start_rust_function_alias() {\n    run_rust_function();\n}\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME)
            .join("ts")
            .join("no_alias")
            .join("service.ts"),
        "export function runTsNoAlias(): string {\n  return \"typescript-no-alias\";\n}\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("ts").join("no_alias_main.ts"),
        "import { runTsNoAlias } from \"./no_alias/service\";\n\nexport function startTsNoAlias(): string {\n  return runTsNoAlias();\n}\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME)
            .join("ts")
            .join("named_alias")
            .join("service.ts"),
        "export function runTsNamedAlias(): string {\n  return \"typescript-named-alias\";\n}\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME)
            .join("ts")
            .join("named_alias_main.ts"),
        "import { runTsNamedAlias as runAlias } from \"./named_alias/service\";\n\nexport function startTsNamedAlias(): string {\n  return runAlias();\n}\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME)
            .join("ts")
            .join("api")
            .join("index.ts"),
        "export function runTsNamespace(): string {\n  return \"typescript-namespace\";\n}\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("ts").join("namespace_main.ts"),
        "import * as api from \"./api\";\n\nexport function startTsNamespace(): string {\n  return api.runTsNamespace();\n}\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME)
            .join("py")
            .join("package")
            .join("no_alias.py"),
        "def run_py_no_alias():\n    return \"python-no-alias\"\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("py").join("no_alias_main.py"),
        "from py.package.no_alias import run_py_no_alias\n\n\ndef start_py_no_alias():\n    return run_py_no_alias()\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME)
            .join("py")
            .join("package")
            .join("named_alias.py"),
        "def run_py_named_alias():\n    return \"python-named-alias\"\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME)
            .join("py")
            .join("named_alias_main.py"),
        "from py.package.named_alias import (\n    run_py_named_alias as run_alias,\n)\n\n\ndef start_py_named_alias():\n    return run_alias()\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME)
            .join("py")
            .join("package")
            .join("module_alias.py"),
        "def run_py_module_alias():\n    return \"python-module-alias\"\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME)
            .join("py")
            .join("module_alias_main.py"),
        "import py.package.module_alias as py_service\n\n\ndef start_py_module_alias():\n    return py_service.run_py_module_alias()\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME)
            .join("py")
            .join("package_entry")
            .join("__init__.py"),
        "def run_py_entry():\n    return \"python-entry\"\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("py").join("entry_main.py"),
        "import py.package_entry as package_entry\n\n\ndef start_py_entry():\n    return package_entry.run_py_entry()\n",
    )?;
    let db = temp.path().join("projectatlas.db");

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .assert()
        .success();

    assert_summary_called_by(
        &repo,
        &db,
        "src/rust/no_alias/service.rs",
        "run_no_alias",
        "src/rust/no_alias/main.rs::start_rust_no_alias",
    )?;
    assert_summary_called_by(
        &repo,
        &db,
        "src/rust/module_alias/service.rs",
        "run_module_alias",
        "src/rust/module_alias/main.rs::start_rust_module_alias",
    )?;
    assert_summary_called_by(
        &repo,
        &db,
        "src/rust/function_alias/service.rs",
        "run_function_alias",
        "src/rust/function_alias/main.rs::start_rust_function_alias",
    )?;
    assert_summary_called_by(
        &repo,
        &db,
        "src/ts/no_alias/service.ts",
        "runTsNoAlias",
        "src/ts/no_alias_main.ts::startTsNoAlias",
    )?;
    assert_summary_called_by(
        &repo,
        &db,
        "src/ts/named_alias/service.ts",
        "runTsNamedAlias",
        "src/ts/named_alias_main.ts::startTsNamedAlias",
    )?;
    assert_summary_called_by(
        &repo,
        &db,
        "src/ts/api/index.ts",
        "runTsNamespace",
        "src/ts/namespace_main.ts::startTsNamespace",
    )?;
    assert_summary_called_by(
        &repo,
        &db,
        "src/py/package/no_alias.py",
        "run_py_no_alias",
        "src/py/no_alias_main.py::start_py_no_alias",
    )?;
    assert_summary_called_by(
        &repo,
        &db,
        "src/py/package/named_alias.py",
        "run_py_named_alias",
        "src/py/named_alias_main.py::start_py_named_alias",
    )?;
    assert_summary_called_by(
        &repo,
        &db,
        "src/py/package/module_alias.py",
        "run_py_module_alias",
        "src/py/module_alias_main.py::start_py_module_alias",
    )?;
    assert_summary_called_by(
        &repo,
        &db,
        "src/py/package_entry/__init__.py",
        "run_py_entry",
        "src/py/entry_main.py::start_py_entry",
    )?;

    Ok(())
}

#[test]
#[ignore = "requires verified upstream sources prepared for installed release acceptance"]
fn pinned_legacy_language_navigation() -> Result<(), Box<dyn Error>> {
    let fixture_root = std::env::var_os("PROJECTATLAS_PINNED_LANGUAGE_ROOT")
        .map(PathBuf::from)
        .ok_or("missing prepared pinned-language fixture root")?;
    let manifest: PinnedNavigationManifest = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/languages/v060-pinned-navigation.json"
    )))?;
    if manifest.schema_version != 1 {
        return Err("unsupported pinned-language fixture manifest".into());
    }

    let executable = mcp_contract_executable();
    let output_bytes_cli = PINNED_RELATION_OUTPUT_BYTES.to_string();
    for PinnedNavigationProject { name, query } in manifest.projects {
        let repo = fixture_root.join(&name);
        let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
        if let Some(cycle) = &query.cycle {
            verify_pinned_cycle(&executable, &repo, &database, &query, cycle)?;
            continue;
        }
        if query.matches.is_empty() {
            let witness = query
                .dead_code
                .as_ref()
                .ok_or("pinned project has no graph witness")?;
            run_packaged_cli_json(&executable, &repo, &database, &["init"])?;
            verify_pinned_dead_code(&executable, &repo, &database, &query.file, witness)?;
            continue;
        }
        let changed_path = query
            .matches
            .iter()
            .filter(|witness| witness.status == "resolved")
            .find_map(|witness| witness.target_path.as_deref())
            .unwrap_or(&query.file);
        let baseline = if changed_path == query.file {
            &[][..]
        } else {
            &[query.file.as_str()][..]
        };
        commit_legacy_fixture_baseline(&repo, baseline)?;
        let mut arguments = vec![
            "symbols",
            "relations",
            "--file",
            query.file.as_str(),
            "--relation",
            query
                .relation
                .as_deref()
                .ok_or("missing pinned relation family")?,
            "--output-bytes",
            output_bytes_cli.as_str(),
        ];
        if let Some(symbol) = query.symbol.as_deref() {
            arguments.extend(["--symbol", symbol]);
        }
        if let Some(signature) = query.symbol_signature.as_deref() {
            arguments.extend(["--symbol-signature", signature]);
        }
        let request = pinned_relation_request(&query, &query.file);
        let mut detailed_request = request.clone();
        detailed_request["include_occurrences"] = json!(true);
        let detailed_arguments = [arguments.as_slice(), &["--include-occurrences"]].concat();

        let mut mcp = McpContractSession::spawn(&executable, &repo, &database)?;
        let result = (|| {
            let missing: Value = toon_format::decode_default(
                &mcp.call_tool_error("atlas_symbol_relations", &detailed_request)?,
            )?;
            require_json_string(&missing, &["error", "kind"], "init_required")?;
            if database.exists() {
                return Err("uninitialized MCP relation query created an index".into());
            }
            run_packaged_cli_json(&executable, &repo, &database, &["init"])?;
            let cli = run_packaged_cli_json(&executable, &repo, &database, &detailed_arguments)?;
            let evidence = verify_pinned_relation_rows(&cli, &query, &query.file, 0, "CLI")?;
            let relations: Value = toon_format::decode_default(
                &mcp.call_tool("atlas_symbol_relations", &detailed_request)?,
            )?;
            if verify_pinned_relation_rows(&relations, &query, &query.file, 0, "MCP")? != evidence {
                return Err(format!(
                    "CLI and MCP selected different pinned entities for {}",
                    query.file
                )
                .into());
            }
            verify_pinned_graph_analyses(
                &executable,
                &repo,
                &database,
                &mut mcp,
                &arguments,
                &request,
                &evidence,
            )?;

            git_success(&repo, &["add", "--", changed_path])?;
            let changed = run_packaged_cli_json(
                &executable,
                &repo,
                &database,
                &[
                    arguments.as_slice(),
                    &[
                        "--view",
                        "analysis",
                        "--analysis-mode",
                        "impact",
                        "--depth",
                        "2",
                        "--vcs",
                        "index",
                    ],
                ]
                .concat(),
            )?;
            let mut wire_request = request.clone();
            wire_request["view"] = json!("analysis");
            wire_request["analysis_mode"] = json!("impact");
            wire_request["depth"] = json!(2);
            wire_request["vcs"] = json!("index");
            let changed_wire: Value = toon_format::decode_default(
                &mcp.call_tool("atlas_symbol_relations", &wire_request)?,
            )?;
            let mut expected = vec![(evidence.source, u64::from(changed_path != query.file))];
            expected.extend(evidence.targets.iter().filter_map(|&selector| {
                let path = selector["path"]
                    .as_str()
                    .or_else(|| selector["symbol"]["file"].as_str());
                (path == Some(changed_path)).then_some((selector, 0))
            }));
            for output in [&changed, &changed_wire] {
                verify_legacy_impact(output, &expected)
                    .map_err(|error| format!("{name}: {error}"))?;
            }
            verify_pinned_source_refresh(
                &executable,
                &repo,
                &database,
                &mut mcp,
                &query,
                &detailed_arguments,
                evidence.generation,
            )
        })();
        complete_mcp_test_after_shutdown(result, || mcp.shutdown())?;

        run_packaged_cli_json(&executable, &repo, &database, &["scan"])?;
        let cli = run_packaged_cli_json(&executable, &repo, &database, &detailed_arguments)?;
        let mut reopened = McpContractSession::spawn(&executable, &repo, &database)?;
        let result = (|| {
            let relations: Value = toon_format::decode_default(
                &reopened.call_tool("atlas_symbol_relations", &detailed_request)?,
            )?;
            if verify_pinned_relation_rows(&cli, &query, &query.file, 0, "CLI after scan")?
                != verify_pinned_relation_rows(&relations, &query, &query.file, 0, "reopened MCP")?
            {
                return Err(format!("CLI and reopened MCP diverged for {}", query.file).into());
            }
            Ok(())
        })();
        complete_mcp_test_after_shutdown(result, || reopened.shutdown())?;
        if let Some(witness) = &query.dead_code {
            verify_pinned_dead_code(&executable, &repo, &database, &query.file, witness)?;
        }
    }
    Ok(())
}

/// Output limit shared by the CLI and MCP pinned reference queries.
const PINNED_RELATION_OUTPUT_BYTES: u64 = 131_072;

/// Build the same MCP selector for the pinned file and its renamed path.
fn pinned_relation_request(query: &PinnedNavigationQuery, file: &str) -> Value {
    json!({
        "file": file,
        "relation": query.relation,
        "symbol": query.symbol,
        "symbol_signature": query.symbol_signature,
        "output_bytes": PINNED_RELATION_OUTPUT_BYTES,
    })
}

/// Verify that both installed surfaces follow changes to the pinned source.
fn verify_pinned_source_refresh(
    executable: &Path,
    repo: &Path,
    database: &Path,
    mcp: &mut McpContractSession,
    query: &PinnedNavigationQuery,
    arguments: &[&str],
    baseline_generation: u64,
) -> Result<(), Box<dyn Error>> {
    let mut renamed = query.file.clone();
    let basename_start = renamed.rfind('/').map_or(0, |index| index + 1);
    renamed.insert_str(basename_start, "atlas-refresh-");
    let original_path = repo.join(&query.file);
    let renamed_path = repo.join(&renamed);
    let original = fs::read(&original_path)?;
    let comment = query
        .edit_comment
        .as_ref()
        .ok_or("missing pinned edit comment")?;
    let newline = if original
        .split(|byte| *byte == b'\n')
        .next()
        .is_some_and(|line| line.ends_with(b"\r"))
    {
        b"\r\n".as_slice()
    } else {
        b"\n".as_slice()
    };
    let edited = [comment.as_bytes(), newline, original.as_slice()].concat();
    let file_slot = arguments
        .windows(2)
        .position(|pair| pair[0] == "--file")
        .map(|position| position + 1)
        .ok_or("missing pinned CLI file argument")?;
    let watch = |indexed: u64| -> Result<(), Box<dyn Error>> {
        let watch = run_packaged_cli_json(executable, repo, database, &["watch", "--once"])?;
        if watch["text_index"]["indexed"] != indexed || watch["last_symbols"]["parsed"] != indexed {
            return Err(
                format!("unexpected pinned refresh work for {}: {watch}", query.file).into(),
            );
        }
        Ok(())
    };
    let mut observe = |file: &str, line_offset: Option<u64>| -> Result<u64, Box<dyn Error>> {
        let mut arguments = arguments.to_vec();
        arguments[file_slot] = file;
        let cli = run_packaged_cli_json(executable, repo, database, &arguments);
        let mut request = pinned_relation_request(query, file);
        request["include_occurrences"] = json!(true);
        if let Some(line_offset) = line_offset {
            let cli = cli?;
            let wire = mcp.call_tool("atlas_symbol_relations", &request)?;
            let mcp_result = toon_format::decode_default(&wire)?;
            let cli = verify_pinned_relation_rows(&cli, query, file, line_offset, "CLI")?;
            let wire = verify_pinned_relation_rows(&mcp_result, query, file, line_offset, "MCP")?;
            if cli != wire {
                return Err(format!("CLI and MCP diverged after refreshing {file}").into());
            }
            Ok(cli.generation)
        } else {
            let Err(error) = cli else {
                return Err(format!("CLI accepted removed source path {file}").into());
            };
            let expected = format!("invalid input: file \"{file}\" is not indexed");
            if !error.to_string().contains(&expected) {
                return Err(error);
            }
            let wire = mcp.call_tool_error("atlas_symbol_relations", &request)?;
            let value = toon_format::decode_default(&wire)?;
            require_json_string(&value, &["error", "message"], &expected)?;
            Ok(0)
        }
    };

    watch(0)?;
    let unchanged = observe(&query.file, Some(0))?;
    fs::write(&original_path, edited)?;
    watch(1)?;
    let edited_generation = observe(&query.file, Some(1))?;
    fs::rename(&original_path, &renamed_path)?;
    watch(1)?;
    observe(&query.file, None)?;
    let renamed_generation = observe(&renamed, Some(1))?;
    fs::remove_file(renamed_path)?;
    watch(0)?;
    observe(&renamed, None)?;
    fs::write(original_path, original)?;
    watch(1)?;
    let restored = observe(&query.file, Some(0))?;
    if unchanged != baseline_generation
        || !(unchanged < edited_generation
            && edited_generation < renamed_generation
            && renamed_generation < restored)
    {
        return Err(format!(
            "pinned refresh generations did not follow source changes for {}",
            query.file
        )
        .into());
    }
    Ok(())
}

/// Versioned witness queries for authentic source indexed by the installed release.
#[derive(serde::Deserialize)]
struct PinnedNavigationManifest {
    /// Schema shared with the source-preparation command.
    schema_version: u32,
    /// One project per required language and positive recursive call witnesses.
    projects: Vec<PinnedNavigationProject>,
}

/// A prepared checkout and its navigation witness.
#[derive(serde::Deserialize)]
struct PinnedNavigationProject {
    /// Directory below the prepared fixture root.
    name: String,
    /// Exact graph anchor and expected facts.
    query: PinnedNavigationQuery,
}

/// A bounded detailed navigation request.
#[derive(serde::Deserialize)]
struct PinnedNavigationQuery {
    /// Repository-relative source anchor.
    file: String,
    /// Exact edge family selected by the request.
    relation: Option<String>,
    /// Optional declaration name for the anchor.
    symbol: Option<String>,
    /// Optional signature disambiguating the anchor declaration.
    symbol_signature: Option<String>,
    /// Comment inserted before the pinned source to verify shifted positions.
    edit_comment: Option<String>,
    /// Witnesses that must match individual non-truncated result rows.
    matches: Vec<PinnedRelationWitness>,
    /// Ordered members of an expected static cycle.
    cycle: Option<Vec<PinnedCycleMember>>,
    /// Full inbound analysis of a declaration in the authenticated scope.
    dead_code: Option<PinnedDeadCode>,
}

/// A member of a cycle and the source occurrence that links to its successor.
#[derive(serde::Deserialize)]
struct PinnedCycleMember {
    /// Symbol identity, or the file itself for a file-level import.
    symbol: Option<PinnedCycleSymbol>,
    /// The one-based physical source line.
    line: i64,
    /// The zero-based start column.
    start_column: i64,
    /// The exclusive zero-based end column.
    end_column: i64,
}

/// Source-owned identity of a symbol in a pinned cycle.
#[derive(serde::Deserialize)]
struct PinnedCycleSymbol {
    /// Declaration name.
    name: String,
    /// Signature that distinguishes declarations with the same name.
    signature: String,
}

/// A declaration with a checked usage outcome in a pinned project.
#[derive(serde::Deserialize)]
struct PinnedDeadCode {
    /// Exact declaration name.
    name: String,
    /// Graph symbol kind.
    kind: String,
    /// Lexical owner when present.
    parent: Option<String>,
    /// Stable source declaration signature.
    signature: String,
    /// Original one-based declaration line.
    line: u64,
    /// Expected structural span and exact slice length when this route is exercised.
    declaration_span: Option<usize>,
    /// Expected graph-coverage state for the anchored source path.
    coverage: String,
    /// Expected outcome with every usage relation family admitted.
    outcome: PinnedDeadCodeOutcome,
}

/// The two expected outcomes for pinned unused-declaration witnesses.
#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum PinnedDeadCodeOutcome {
    /// A declaration with complete eligible coverage and no incoming use.
    Candidate,
    /// Published coverage leaves potential incoming usage unknown.
    Inconclusive,
}

/// Check a pinned declaration at the all-family inbound dead-code boundary.
fn verify_pinned_dead_code(
    executable: &Path,
    repo: &Path,
    database: &Path,
    file: &str,
    witness: &PinnedDeadCode,
) -> Result<(), Box<dyn Error>> {
    let symbols = run_packaged_cli_json(
        executable,
        repo,
        database,
        &["symbols", "list", "--file", file],
    )?;
    let declarations = symbols.as_array().ok_or("missing pinned declarations")?;
    if declarations
        .iter()
        .filter(|symbol| {
            symbol["name"] == witness.name
                && symbol["kind"] == witness.kind
                && symbol["signature"] == witness.signature
                && symbol["start"] == witness.line
                && symbol["exported"] == false
        })
        .count()
        != 1
    {
        return Err(format!(
            "missing exact non-exported declaration {} in {file}",
            witness.name
        )
        .into());
    }
    let mut args = vec![
        "symbols",
        "relations",
        "--file",
        file,
        "--symbol",
        &witness.name,
        "--symbol-kind",
        &witness.kind,
        "--symbol-signature",
        &witness.signature,
        "--view",
        "analysis",
        "--analysis-mode",
        "impact",
        "--direction",
        "inbound",
        "--minimum-confidence",
        "low",
        "--resolution",
        "resolved",
        "--include-dead-code",
    ];
    if let Some(parent) = witness.parent.as_deref() {
        args.extend(["--symbol-parent", parent]);
    }
    let request = json!({
        "file": file, "symbol": witness.name, "symbol_kind": witness.kind,
        "symbol_parent": witness.parent, "symbol_signature": witness.signature,
        "view": "analysis", "analysis_mode": "impact", "direction": "inbound",
        "minimum_confidence": "low", "resolution": "resolved", "include_dead_code": true,
    });
    let cli = run_packaged_cli_json(executable, repo, database, &args)?;
    let mut mcp = McpContractSession::spawn(executable, repo, database)?;
    let result = (|| {
        let wire: Value =
            toon_format::decode_default(&mcp.call_tool("atlas_symbol_relations", &request)?)?;
        let status = match witness.outcome {
            PinnedDeadCodeOutcome::Candidate => "candidate",
            PinnedDeadCodeOutcome::Inconclusive => "inconclusive",
        };
        let mut generation = None;
        for response in [&cli, &wire] {
            let graph = &response["symbol_relations"];
            let active = graph["generation"]
                .as_u64()
                .ok_or("missing pinned graph generation")?;
            if generation
                .replace(active)
                .is_some_and(|earlier| earlier != active)
            {
                return Err("pinned dead-code results used different publications".into());
            }
            let selector = &graph["anchor"]["entity"]["selector"]["symbol"];
            require_json_string(selector, &["file"], file)?;
            require_json_string(selector, &["name"], &witness.name)?;
            require_json_string(selector, &["signature"], &witness.signature)?;
            require_json_string(
                graph,
                &["anchor", "coverage", "0", "state"],
                &witness.coverage,
            )?;
            let finding = require_pinned_analysis_finding(response, "dead_code", status)?;
            let outcomes = graph["findings"]
                .as_array()
                .ok_or("missing pinned analysis findings")?;
            if outcomes
                .iter()
                .filter(|outcome| outcome["kind"] == "dead_code")
                .count()
                != 1
            {
                return Err("pinned dead-code analysis returned inconsistent findings".into());
            }
            if matches!(witness.outcome, PinnedDeadCodeOutcome::Candidate) {
                require_json_usize(finding, &["metric"], 0)?;
                require_json_array_len(finding, &["nodes"], 1)?;
                if finding["nodes"][0]["node"]["entity"]["selector"]["symbol"] != *selector {
                    return Err(
                        "pinned dead-code candidate did not retain the declaration selector".into(),
                    );
                }
            }
        }
        if let Some(span) = witness.declaration_span {
            let mode = args
                .iter()
                .position(|arg| *arg == "impact")
                .ok_or("missing pinned analysis mode")?;
            args[mode] = "architecture";
            args.retain(|arg| *arg != "--include-dead-code");
            args.extend(["--relation", "calls"]);
            let architecture = run_packaged_cli_json(executable, repo, database, &args)?;
            let mut architecture_request = request.clone();
            architecture_request["analysis_mode"] = json!("architecture");
            architecture_request["include_dead_code"] = json!(false);
            architecture_request["relation"] = json!("calls");
            let architecture_wire: Value = toon_format::decode_default(
                &mcp.call_tool("atlas_symbol_relations", &architecture_request)?,
            )?;
            let selector = &cli["symbol_relations"]["anchor"]["entity"]["selector"]["symbol"];
            for response in [&architecture, &architecture_wire] {
                let finding = require_pinned_analysis_finding(
                    response,
                    "structural_complexity",
                    "inconclusive",
                )?;
                require_json_usize(finding, &["metric"], span)?;
                if response["symbol_relations"]["work"]["symbol_hydration_truncated"] != false {
                    return Err(
                        "structural analysis did not hydrate the admitted declaration".into(),
                    );
                }
                if finding["nodes"][0]["node"]["entity"]["selector"]["symbol"] != *selector {
                    return Err("structural analysis selected the wrong declaration".into());
                }
            }

            let parent = witness
                .parent
                .as_deref()
                .ok_or("missing pinned canonical parent")?;
            let slice = run_packaged_cli_json(
                executable,
                repo,
                database,
                &[
                    "symbols",
                    "slice",
                    file,
                    &witness.name,
                    "--symbol-parent",
                    parent,
                    "--symbol-kind",
                    &witness.kind,
                    "--symbol-signature",
                    &witness.signature,
                ],
            )?;
            let slice_wire: Value = toon_format::decode_default(&mcp.call_tool(
                "atlas_slice",
                &json!({
                    "file": file,
                    "symbol": witness.name,
                    "symbol_parent": parent,
                    "symbol_kind": witness.kind,
                    "symbol_signature": witness.signature,
                }),
            )?)?;
            let source = fs::read_to_string(repo.join(file))?;
            let start = usize::try_from(witness.line)?;
            let expected = source
                .lines()
                .skip(start - 1)
                .take(span)
                .collect::<Vec<_>>()
                .join("\n");
            for response in [&slice, &slice_wire["slice"]] {
                require_json_usize(response, &["start_line"], start)?;
                require_json_usize(response, &["end_line"], start + span - 1)?;
                require_json_string(response, &["content"], &expected)?;
            }
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || mcp.shutdown())
}

/// Check the reported cycle and its persisted source occurrences on one publication.
fn verify_pinned_cycle(
    executable: &Path,
    repo: &Path,
    database: &Path,
    query: &PinnedNavigationQuery,
    cycle: &[PinnedCycleMember],
) -> Result<(), Box<dyn Error>> {
    if cycle.is_empty() {
        return Err("pinned cycle has no members".into());
    }
    let relation_family = query
        .relation
        .as_deref()
        .ok_or("missing pinned cycle relation family")?;
    run_packaged_cli_json(executable, repo, database, &["init"])?;
    let output_bytes = PINNED_RELATION_OUTPUT_BYTES.to_string();
    let mut args = vec![
        "symbols",
        "relations",
        "--file",
        &query.file,
        "--relation",
        relation_family,
        "--view",
        "analysis",
        "--analysis-mode",
        "architecture",
        "--include-cycles",
        "--depth",
        "4",
        "--output-bytes",
        &output_bytes,
    ];
    if let Some(symbol) = query.symbol.as_deref() {
        args.extend(["--symbol", symbol]);
    }
    if let Some(signature) = query.symbol_signature.as_deref() {
        args.extend(["--symbol-signature", signature]);
    }
    let cli = run_packaged_cli_json(executable, repo, database, &args)?;
    let mut mcp = McpContractSession::spawn(executable, repo, database)?;
    let result = (|| {
        let mut request = pinned_relation_request(query, &query.file);
        request["view"] = json!("analysis");
        request["analysis_mode"] = json!("architecture");
        request["include_cycles"] = json!(true);
        request["depth"] = json!(4);
        let wire: Value =
            toon_format::decode_default(&mcp.call_tool("atlas_symbol_relations", &request)?)?;
        let connection = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let generation: i64 = connection.query_row(
            "SELECT active_generation FROM project_identity",
            [],
            |row| row.get(0),
        )?;
        let mut statement = connection.prepare(
            "SELECT o.file_path, o.start_line, o.start_column, o.end_line, o.end_column
             FROM project_identity p
             JOIN graph_relations r ON r.project_instance_id = p.project_instance_id
             JOIN graph_relation_occurrences o ON o.relation_key = r.relation_key
             WHERE r.source_entity_key = ?1 AND r.target_entity_key = ?2
                   AND r.relation_kind = ?3 AND r.resolution_status = 'resolved' LIMIT 2",
        )?;
        let cli_keys = pinned_cycle_keys(&cli, query, cycle, generation)?;
        let wire_keys = pinned_cycle_keys(&wire, query, cycle, generation)?;
        if cli_keys != wire_keys {
            return Err("CLI and MCP returned different pinned cycle members".into());
        }
        let relation = relation_family.replace('_', "-");
        for (index, member) in cycle.iter().enumerate() {
            let source = &cli_keys[index];
            let target = &cli_keys[(index + 1) % cli_keys.len()];
            let hits = statement
                .query_map(rusqlite::params![source, target, relation], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            if hits
                != [(
                    query.file.clone(),
                    member.line,
                    member.start_column,
                    member.line,
                    member.end_column,
                )]
            {
                return Err(format!(
                    "pinned cycle edge {index} differs from its original source span: {hits:?}"
                )
                .into());
            }
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || mcp.shutdown())
}

/// Match each expected source selector to the entity key in one reported publication.
fn pinned_cycle_keys(
    response: &Value,
    query: &PinnedNavigationQuery,
    cycle: &[PinnedCycleMember],
    generation: i64,
) -> Result<Vec<Vec<u8>>, Box<dyn Error>> {
    let finding = require_pinned_analysis_finding(response, "dependency_cycle", "candidate")?;
    require_json_usize(finding, &["metric"], cycle.len())?;
    require_json_array_len(finding, &["nodes"], cycle.len())?;
    let nodes = finding["nodes"]
        .as_array()
        .ok_or("missing pinned cycle nodes")?;
    cycle
        .iter()
        .map(|member| {
            let entity = nodes
                .iter()
                .map(|row| &row["node"]["entity"])
                .find(|entity| {
                    let selector = &entity["selector"];
                    match &member.symbol {
                        Some(symbol) => {
                            selector["kind"] == "symbol"
                                && selector["symbol"]["file"] == query.file
                                && selector["symbol"]["name"] == symbol.name
                                && selector["symbol"]["signature"] == symbol.signature
                        }
                        None => selector["kind"] == "file" && selector["path"] == query.file,
                    }
                })
                .ok_or("expected pinned cycle member was not returned")?;
            if entity["generation"].as_i64() != Some(generation) {
                return Err("pinned cycle was returned from a different graph publication".into());
            }
            let digest = entity["key"]["stable"]["digest"]
                .as_str()
                .ok_or("missing pinned cycle entity digest")?;
            if digest.len() != 64 || !digest.is_ascii() {
                return Err("invalid pinned cycle entity digest".into());
            }
            (0..digest.len())
                .step_by(2)
                .map(|start| u8::from_str_radix(&digest[start..start + 2], 16).map_err(Into::into))
                .collect()
        })
        .collect()
}

/// The required resolution and source occurrences for one graph row.
#[derive(serde::Deserialize)]
struct PinnedRelationWitness {
    /// Typed resolution status rendered on the wire.
    status: String,
    /// Literal unresolved reference, when required.
    reference: Option<String>,
    /// Resolved target declaration name, when required.
    target_symbol: Option<String>,
    /// Repository-relative target path, when required.
    target_path: Option<String>,
    /// Exact one-based start lines of the row's source occurrences.
    lines: Vec<u64>,
}

/// Check the same structured navigation rows for CLI and decoded MCP responses.
fn verify_pinned_relation_rows<'a>(
    payload: &'a Value,
    query: &PinnedNavigationQuery,
    file: &str,
    line_offset: u64,
    surface: &str,
) -> Result<PinnedRelationEvidence<'a>, Box<dyn Error>> {
    let graph = &payload["symbol_relations"];
    if graph["truncated"].as_bool() != Some(false) {
        return Err(format!(
            "{surface} relation response is truncated for {}",
            query.file
        )
        .into());
    }
    let source = &graph["anchor"]["entity"]["selector"];
    let source_matches = match query.symbol.as_deref() {
        Some(name) => {
            source["kind"] == "symbol"
                && source["symbol"]["file"] == file
                && source["symbol"]["name"] == name
        }
        None => source["kind"] == "file" && source["path"] == file,
    };
    if !source_matches || query.matches.is_empty() {
        return Err(format!(
            "{surface} omitted the pinned source or witnesses for {}",
            query.file
        )
        .into());
    }
    let rows = graph["rows"]
        .as_array()
        .ok_or("missing detailed relation rows")?;
    let mut targets = Vec::new();
    for witness in &query.matches {
        let candidates: Vec<_> =
            rows.iter()
                .filter(|row| {
                    let resolution = &row["relation"]["resolution"];
                    let selector = &row["target"]["entity"]["selector"];
                    let symbol = &selector["symbol"];
                    let target_path = selector["path"]
                        .as_str()
                        .or_else(|| symbol["file"].as_str());
                    resolution["status"].as_str() == Some(witness.status.as_str())
                        && witness.reference.as_deref().is_none_or(|reference| {
                            resolution["reference"].as_str() == Some(reference)
                        })
                        && witness
                            .target_symbol
                            .as_deref()
                            .is_none_or(|name| symbol["name"].as_str() == Some(name))
                        && witness.target_path.as_deref().is_none_or(|path| {
                            target_path == Some(if path == query.file { file } else { path })
                        })
                })
                .collect();
        let [row] = candidates.as_slice() else {
            return Err(format!(
                "{surface} did not return one matching row for {}",
                query.file
            )
            .into());
        };
        let occurrences = row["occurrences"]
            .as_array()
            .ok_or("missing pinned relation occurrences")?;
        let mut lines = occurrences
            .iter()
            .map(|occurrence| {
                if occurrence["file"] != file {
                    return Err("pinned relation occurrence moved to an unexpected file");
                }
                occurrence["span"]["start_line"]
                    .as_u64()
                    .ok_or("missing occurrence line")
            })
            .collect::<Result<Vec<_>, _>>()?;
        lines.sort_unstable();
        if !lines
            .iter()
            .copied()
            .eq(witness.lines.iter().map(|line| line + line_offset))
        {
            return Err(format!(
                "{surface} occurrence lines differ for {}: {lines:?}",
                query.file
            )
            .into());
        }
        if witness.status == "resolved" {
            targets.push(&row["target"]["entity"]["selector"]);
        }
    }
    Ok(PinnedRelationEvidence {
        source,
        targets,
        generation: graph["generation"]
            .as_u64()
            .ok_or("missing pinned graph generation")?,
        has_unresolved_witness: query
            .matches
            .iter()
            .any(|witness| witness.status == "unresolved"),
    })
}

/// Exact local anchors returned by a complete detailed response on pinned source.
#[derive(PartialEq)]
struct PinnedRelationEvidence<'a> {
    /// Original source anchor selected by the installed command.
    source: &'a Value,
    /// Local targets with verified direct edge and occurrence evidence.
    targets: Vec<&'a Value>,
    /// Generation of the verified graph publication.
    generation: u64,
    /// Whether a checked occurrence deliberately has no resolved destination.
    has_unresolved_witness: bool,
}

/// Check known static paths and keep uncertain analysis visible on both installed surfaces.
fn verify_pinned_graph_analyses(
    executable: &Path,
    repo: &Path,
    database: &Path,
    mcp: &mut McpContractSession,
    selector: &[&str],
    request: &Value,
    evidence: &PinnedRelationEvidence<'_>,
) -> Result<(), Box<dyn Error>> {
    let analysis = [selector, &["--view", "analysis", "--depth", "2"]].concat();
    let mut base_request = request.clone();
    base_request["view"] = json!("analysis");
    base_request["depth"] = json!(2);
    for (mode, cli_flag, request_flag, findings) in [
        (
            "architecture",
            "--include-cycles",
            "include_cycles",
            &["dependency_cycle"][..],
        ),
        (
            "impact",
            "--include-dead-code",
            "include_dead_code",
            &["impact", "dead_code"][..],
        ),
    ] {
        let mut flags = vec!["--analysis-mode", mode, cli_flag];
        let mut request = base_request.clone();
        request["analysis_mode"] = json!(mode);
        request[request_flag] = json!(true);
        if mode == "impact" {
            flags.extend(["--vcs", "index"]);
            request["vcs"] = json!("index");
        }
        let cli = run_packaged_cli_json(
            executable,
            repo,
            database,
            &[analysis.as_slice(), flags.as_slice()].concat(),
        )?;
        let wire: Value =
            toon_format::decode_default(&mcp.call_tool("atlas_symbol_relations", &request)?)?;
        for response in [&cli, &wire] {
            for kind in findings {
                require_pinned_analysis_finding(response, kind, "inconclusive")?;
                let outcomes = response["symbol_relations"]["findings"]
                    .as_array()
                    .ok_or("pinned analysis omitted its findings")?;
                if outcomes
                    .iter()
                    .any(|f| f["kind"] == *kind && f["status"] != "inconclusive")
                {
                    return Err(format!(
                        "pinned analysis reported {kind} beyond its fixture evidence"
                    )
                    .into());
                }
            }
            if evidence.has_unresolved_witness {
                require_pinned_analysis_finding(response, "resolution_gap", "inconclusive")?;
            }
        }
    }

    for target in &evidence.targets {
        let mut request = base_request.clone();
        request["analysis_mode"] = json!("trace");
        let anchor = match target["kind"].as_str() {
            Some("file") => {
                request["trace_target_file"] = target["path"].clone();
                json!({"kind":"file", "file":target["path"]})
            }
            Some("symbol") => {
                let symbol = &target["symbol"];
                request["trace_target_file"] = symbol["file"].clone();
                request["trace_target"] = symbol["name"].clone();
                request["trace_target_kind"] = symbol["kind"].clone();
                request["trace_target_parent"] = symbol["parent"].clone();
                request["trace_target_signature"] = symbol["signature"].clone();
                json!({
                    "kind":"symbol", "file":symbol["file"], "name":symbol["name"],
                    "symbol_kind":symbol["kind"], "parent":symbol["parent"], "signature":symbol["signature"],
                })
            }
            _ => return Err("expected a pinned source file or declaration target".into()),
        }.to_string();
        let cli = run_packaged_cli_json(
            executable,
            repo,
            database,
            &[
                analysis.as_slice(),
                &[
                    "--analysis-mode",
                    "trace",
                    "--trace-target",
                    anchor.as_str(),
                ],
            ]
            .concat(),
        )?;
        let wire: Value =
            toon_format::decode_default(&mcp.call_tool("atlas_symbol_relations", &request)?)?;
        for response in [&cli, &wire] {
            let trace = require_pinned_analysis_finding(response, "static_trace", "confirmed")?;
            let nodes = trace["nodes"]
                .as_array()
                .ok_or("pinned trace omitted its nodes")?;
            let path: Vec<_> = nodes
                .iter()
                .map(|node| &node["node"]["entity"]["selector"])
                .collect();
            if path != [evidence.source, *target] {
                return Err(format!("pinned trace returned an unexpected path: {path:?}").into());
            }
        }
    }
    Ok(())
}

/// Require an exact analysis outcome without treating partial traversal as absence.
fn require_pinned_analysis_finding<'a>(
    response: &'a Value,
    kind: &str,
    status: &str,
) -> Result<&'a Value, Box<dyn Error>> {
    response["symbol_relations"]["findings"]
        .as_array()
        .and_then(|findings| {
            findings
                .iter()
                .find(|f| f["kind"] == kind && f["status"] == status)
        })
        .ok_or_else(|| format!("pinned analysis expected {kind} with status {status}").into())
}

#[test]
fn legacy_graphs_report_exact_cycles_paths_and_impact() -> Result<(), Box<dyn Error>> {
    let executable = mcp_contract_executable();
    for (anchor, target, relation, source, target_source, edit, occurrence_span) in [
        (
            json!({"kind":"symbol","file":"worker.abap","name":"first","symbol_kind":"method","parent":"lcl_worker","signature":"METHOD first."}),
            json!({"kind":"symbol","file":"worker.abap","name":"second","symbol_kind":"method","parent":"lcl_worker","signature":"METHOD second."}),
            "calls",
            "CLASS lcl_worker DEFINITION.\n  PRIVATE SECTION.\n    CLASS-METHODS first.\n    CLASS-METHODS second.\nENDCLASS.\nCLASS lcl_worker IMPLEMENTATION.\n  METHOD first.\n    lcl_worker=>second( ).\n  ENDMETHOD.\n  METHOD second.\n    lcl_worker=>first( ).\n  ENDMETHOD.\nENDCLASS.\n",
            "",
            "\" impact fixture\n",
            (8, 4, 22),
        ),
        (
            json!({"kind":"symbol","file":"worker.cbl","name":"first-paragraph","symbol_kind":"function","parent":"worker","signature":"first-paragraph."}),
            json!({"kind":"symbol","file":"worker.cbl","name":"second-paragraph","symbol_kind":"function","parent":"worker","signature":"second-paragraph."}),
            "calls",
            "       identification division.\n       program-id. worker.\n       procedure division.\n           goback.\n       first-paragraph.\n           perform second-paragraph.\n       second-paragraph.\n           perform first-paragraph.\n",
            "",
            "      * impact fixture\n",
            (6, 19, 35),
        ),
        (
            json!({"kind":"symbol","file":"left.f90","name":"left","symbol_kind":"module","parent":null,"signature":"module left"}),
            json!({"kind":"symbol","file":"right.f90","name":"right","symbol_kind":"module","parent":null,"signature":"module right"}),
            "imports",
            "module left\n  use right\nend module left\n",
            "module right\n  use left\nend module right\n",
            "! impact fixture\n",
            (2, 2, 11),
        ),
        (
            json!({"kind":"file","file":"left.rb"}),
            json!({"kind":"file","file":"right.rb"}),
            "imports",
            "require_relative 'right'\n",
            "require_relative 'left'\n",
            "# impact fixture\n",
            (1, 0, 24),
        ),
        (
            json!({"kind":"symbol","file":"worker.sqlite","name":"first","symbol_kind":"struct","parent":null,"signature":"first"}),
            json!({"kind":"symbol","file":"worker.sqlite","name":"second","symbol_kind":"struct","parent":null,"signature":"second"}),
            "depends-on",
            "CREATE TABLE first(id INTEGER PRIMARY KEY, peer INTEGER REFERENCES second(id));\nCREATE TABLE second(id INTEGER PRIMARY KEY, peer INTEGER REFERENCES first(id));\n",
            "",
            "-- impact fixture\n",
            (1, 67, 73),
        ),
    ] {
        let fixture = tempfile::tempdir()?;
        let repo = fixture.path();
        let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
        let file = anchor["file"]
            .as_str()
            .ok_or("missing legacy source path")?;
        let target_file = target["file"]
            .as_str()
            .ok_or("missing legacy target path")?;
        fs::write(repo.join(file), source)?;
        let changed_source = if target_file == file {
            source
        } else {
            fs::write(repo.join(target_file), target_source)?;
            target_source
        };
        commit_legacy_fixture_baseline(repo, &[file, target_file])?;
        run_scan(repo, &database)?;
        fs::write(repo.join(target_file), format!("{changed_source}{edit}"))?;
        run_watch_once(repo, &database)?;

        let expected = [
            legacy_analysis_fixture_selector(&anchor),
            legacy_analysis_fixture_selector(&target),
        ];
        let mut cli = vec![
            "symbols",
            "relations",
            "--file",
            file,
            "--relation",
            relation,
        ];
        for (field, flag) in [
            ("name", "--symbol"),
            ("symbol_kind", "--symbol-kind"),
            ("parent", "--symbol-parent"),
            ("signature", "--symbol-signature"),
        ] {
            if let Some(value) = anchor[field].as_str() {
                cli.extend([flag, value]);
            }
        }
        let request = json!({
            "file": file, "symbol": anchor["name"], "symbol_kind": anchor["symbol_kind"],
            "symbol_parent": anchor["parent"], "symbol_signature": anchor["signature"], "relation": relation,
        });
        let mut mcp = McpContractSession::spawn(&executable, repo, &database)?;
        let result = (|| {
            let mut detailed = request.clone();
            detailed["include_occurrences"] = json!(true);
            let direct = run_packaged_cli_json(
                &executable,
                repo,
                &database,
                &[cli.as_slice(), &["--include-occurrences"]].concat(),
            )?;
            let wire: Value =
                toon_format::decode_default(&mcp.call_tool("atlas_symbol_relations", &detailed)?)?;
            for output in [&direct, &wire] {
                let rows = &output["symbol_relations"]["rows"];
                require_json_array_len(rows, &[], 1)?;
                require_json_string(rows, &["0", "relation", "resolution", "status"], "resolved")?;
                let occurrences = &rows[0]["occurrences"];
                require_json_array_len(occurrences, &[], 1)?;
                let occurrence = &occurrences[0];
                require_json_string(occurrence, &["file"], file)?;
                let (line, start, end) = occurrence_span;
                for (field, expected) in [
                    ("start_line", line),
                    ("end_line", line),
                    ("start_column", start),
                    ("end_column", end),
                ] {
                    require_json_usize(occurrence, &["span", field], expected)?;
                }
                if rows[0]["target"]["entity"]["selector"] != expected[1] {
                    return Err(format!("{file}: direct edge returned an unexpected target").into());
                }
            }

            let trace_target = target.to_string();
            for (mode, flags, extra) in [
                (
                    "architecture",
                    &["--include-cycles"][..],
                    json!({"include_cycles":true}),
                ),
                (
                    "trace",
                    &["--trace-target", trace_target.as_str()][..],
                    json!({
                        "trace_target_file": target_file, "trace_target": target["name"],
                        "trace_target_kind": target["symbol_kind"], "trace_target_parent": target["parent"],
                        "trace_target_signature": target["signature"],
                    }),
                ),
                (
                    "impact",
                    &["--vcs", "working-tree"][..],
                    json!({"vcs":"working_tree"}),
                ),
            ] {
                let direct = run_packaged_cli_json(
                    &executable,
                    repo,
                    &database,
                    &[
                        cli.as_slice(),
                        &[
                            "--view",
                            "analysis",
                            "--analysis-mode",
                            mode,
                            "--depth",
                            "3",
                        ],
                        flags,
                    ]
                    .concat(),
                )?;
                let mut wire_request = request.clone();
                wire_request["view"] = json!("analysis");
                wire_request["analysis_mode"] = json!(mode);
                wire_request["depth"] = json!(3);
                for (key, value) in extra.as_object().ok_or("missing analysis options")? {
                    wire_request[key] = value.clone();
                }
                let wire: Value = toon_format::decode_default(
                    &mcp.call_tool("atlas_symbol_relations", &wire_request)?,
                )?;
                for output in [&direct, &wire] {
                    verify_legacy_graph_finding(
                        output,
                        mode,
                        &expected,
                        u64::from(file != target_file),
                    )
                    .map_err(|error| format!("{file} {mode}: {error}"))?;
                }
            }
            Ok(())
        })();
        complete_mcp_test_after_shutdown(result, || mcp.shutdown())?;
    }
    Ok(())
}

/// Project the fixture's exact trace target into the graph's selector representation.
fn legacy_analysis_fixture_selector(anchor: &Value) -> Value {
    if anchor["kind"] == "file" {
        json!({"kind":"file","path":anchor["file"]})
    } else {
        json!({
            "kind":"symbol","symbol":{
                "file":anchor["file"],"name":anchor["name"],"kind":anchor["symbol_kind"],
                "parent":anchor["parent"],"signature":anchor["signature"],
            },
        })
    }
}

/// Check the exact nodes and changed-path distances in each supported analysis view.
fn verify_legacy_graph_finding(
    payload: &Value,
    mode: &str,
    expected: &[Value; 2],
    impact_hops: u64,
) -> Result<(), Box<dyn Error>> {
    if mode == "impact" {
        return verify_legacy_impact(payload, &[(&expected[0], impact_hops), (&expected[1], 0)]);
    }
    let (kind, status) = if mode == "trace" {
        ("static_trace", "confirmed")
    } else {
        ("dependency_cycle", "candidate")
    };
    let finding = require_pinned_analysis_finding(payload, kind, status)?;
    let nodes = &finding["nodes"];
    require_json_array_len(nodes, &[], 2)?;
    let found = [
        &nodes[0]["node"]["entity"]["selector"],
        &nodes[1]["node"]["entity"]["selector"],
    ];
    if found != [&expected[0], &expected[1]]
        && (mode == "trace" || found != [&expected[1], &expected[0]])
    {
        return Err(format!("unexpected {kind} nodes: {found:?}").into());
    }
    Ok(())
}

/// Verify that each expected selector and distance appears once with no other impact findings.
fn verify_legacy_impact(payload: &Value, expected: &[(&Value, u64)]) -> Result<(), Box<dyn Error>> {
    let findings = payload["symbol_relations"]["findings"]
        .as_array()
        .ok_or("missing impact findings")?;
    let mut actual = Vec::new();
    for impact in findings
        .iter()
        .filter(|finding| finding["kind"] == "impact")
    {
        require_json_string(impact, &["status"], "candidate")?;
        let nodes = &impact["nodes"];
        require_json_array_len(nodes, &[], 1)?;
        actual.push((
            &nodes[0]["node"]["entity"]["selector"],
            impact["metric"].as_u64().ok_or("missing impact distance")?,
        ));
    }
    if actual.len() != expected.len()
        || expected
            .iter()
            .any(|entry| actual.iter().filter(|observed| *observed == entry).count() != 1)
    {
        return Err(format!("expected exact impacts {expected:?}; observed {actual:?}").into());
    }
    Ok(())
}

/// Record only the chosen baseline files in a fresh fixture-owned Git repository.
fn commit_legacy_fixture_baseline(repo: &Path, baseline: &[&str]) -> Result<(), Box<dyn Error>> {
    if repo.join(".git").exists() || repo.join(".gitignore").exists() {
        return Err("legacy navigation proof requires freshly prepared fixture directories".into());
    }
    fs::write(repo.join(".gitignore"), ".projectatlas/\n")?;
    git_success(repo, &["init", "--quiet"])?;
    git_success(repo, &[&["add", "--", ".gitignore"], baseline].concat())?;
    git_success(
        repo,
        &[
            "-c",
            "user.name=ProjectAtlas Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=",
            "commit",
            "--quiet",
            "-m",
            "Record the fixture baseline",
        ],
    )
}

#[test]
fn incomplete_usage_keeps_exact_dead_code_candidates_inconclusive() -> Result<(), Box<dyn Error>> {
    let executable = mcp_contract_executable();
    for (file, source, caller_file, caller_source, kind, parent, signatures, invocation) in [
        (
            "worker.rb",
            "class Worker\n  private\n  def referenced\n  end\n  def spare\n  end\nend\n",
            "reader.rb",
            "class Worker\n  def caller\n    referenced()\n  end\nend\n",
            "method",
            Some("Worker"),
            ["def referenced end", "def spare end"],
            "    referenced()\n",
        ),
        (
            "worker.f90",
            "program worker\n  implicit none\ncontains\n  subroutine referenced()\n  end subroutine referenced\n  subroutine caller()\n    call referenced()\n  end subroutine caller\n  subroutine spare()\n  end subroutine spare\nend program worker\n",
            "worker.f90",
            "",
            "function",
            Some("worker"),
            ["subroutine referenced()", "subroutine spare()"],
            "    call referenced()\n",
        ),
        (
            "worker.f90",
            "subroutine referenced()\nend subroutine referenced\nsubroutine spare()\nend subroutine spare\n",
            "launcher.f90",
            "program launcher\n  include 'hidden.inc'\nend program launcher\n",
            "function",
            None,
            ["subroutine referenced()", "subroutine spare()"],
            "  include 'hidden.inc'\n",
        ),
    ] {
        let fixture = tempfile::tempdir()?;
        let repo = fixture.path();
        let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
        fs::write(repo.join(file), source)?;
        let caller_source = if caller_file == file {
            source
        } else {
            fs::write(repo.join(caller_file), caller_source)?;
            caller_source
        };
        let omitted_call = parent.is_none();
        if omitted_call {
            fs::write(repo.join("hidden.inc"), "  call referenced()\n")?;
        }
        run_scan(repo, &database)?;
        let [referenced, spare] = signatures;
        let mut mcp = McpContractSession::spawn(&executable, repo, &database)?;
        let result = (|| {
            let call = run_packaged_cli_json(
                &executable,
                repo,
                &database,
                &[
                    "symbols",
                    "relations",
                    "--file",
                    caller_file,
                    "--symbol",
                    if omitted_call { "launcher" } else { "caller" },
                    "--relation",
                    "calls",
                    "--include-occurrences",
                ],
            )?;
            let rows = &call["symbol_relations"]["rows"];
            if omitted_call {
                require_json_array_len(rows, &[], 0)?;
                require_json_string(
                    &call,
                    &["symbol_relations", "anchor", "coverage", "0", "state"],
                    "failed",
                )?;
            } else {
                require_json_array_len(rows, &[], 1)?;
                require_json_string(
                    rows,
                    &["0", "relation", "resolution", "status"],
                    "unresolved",
                )?;
                require_json_string(
                    rows,
                    &["0", "relation", "resolution", "reference"],
                    "referenced",
                )?;
            }
            for (name, signature, expected, remove_call) in [
                ("referenced", referenced, "inconclusive", false),
                ("spare", spare, "inconclusive", false),
                ("spare", spare, "candidate", true),
            ] {
                if remove_call {
                    fs::write(
                        repo.join(caller_file),
                        caller_source.replace(invocation, ""),
                    )?;
                    run_watch_once(repo, &database)?;
                }
                let mut args = vec![
                    "symbols",
                    "relations",
                    "--file",
                    file,
                    "--symbol",
                    name,
                    "--symbol-kind",
                    kind,
                    "--symbol-signature",
                    signature,
                    "--view",
                    "analysis",
                    "--analysis-mode",
                    "impact",
                    "--direction",
                    "inbound",
                    "--minimum-confidence",
                    "low",
                    "--resolution",
                    "resolved",
                    "--include-dead-code",
                ];
                if let Some(parent) = parent {
                    args.extend(["--symbol-parent", parent]);
                }
                let cli = run_packaged_cli_json(&executable, repo, &database, &args)?;
                let wire: Value = toon_format::decode_default(&mcp.call_tool(
                    "atlas_symbol_relations",
                    &json!({
                        "file": file, "symbol": name, "symbol_kind": kind,
                        "symbol_parent": parent, "symbol_signature": signature,
                        "view": "analysis", "analysis_mode": "impact", "direction": "inbound",
                        "minimum_confidence": "low", "resolution": "resolved", "include_dead_code": true,
                    }),
                )?)?;
                for response in [&cli, &wire] {
                    require_pinned_analysis_finding(response, "dead_code", expected)
                        .map_err(|error| format!("{file} {name}: {error}"))?;
                }
            }
            Ok(())
        })();
        complete_mcp_test_after_shutdown(result, || mcp.shutdown())?;
    }
    Ok(())
}

#[test]
fn fortran_defined_assignment_keeps_cross_file_dead_code_inconclusive() -> Result<(), Box<dyn Error>>
{
    const FILE: &str = "conversions.f90";
    const TARGET: &str = "assign_from_int";
    const SIGNATURE: &str = "subroutine assign_from_int(lhs, rhs)";
    let fixture = tempfile::tempdir()?;
    let repo = fixture.path();
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let caller_path = repo.join("main.f90");
    let module = r"module conversions
  implicit none
  private
  public :: receiver, assignment(=)
  type :: receiver
    integer :: value
  end type receiver
  interface assignment(=)
    module procedure assign_from_int
  end interface
contains
  subroutine assign_from_int(lhs, rhs)
    type(receiver), intent(out) :: lhs
    integer, intent(in) :: rhs
    lhs%value = rhs + 1
  end subroutine assign_from_int
end module conversions
";
    let program = r"program demo
  use conversions
  implicit none
  type(receiver) :: lhs
  lhs = 7
  if (lhs%value /= 8) stop 2
end program demo
";
    fs::write(repo.join(FILE), module)?;
    fs::write(&caller_path, program)?;
    run_scan(repo, &database)?;
    let executable = mcp_contract_executable();
    let mut mcp = McpContractSession::spawn(&executable, repo, &database)?;
    let result = (|| {
        for expected in ["inconclusive", "candidate"] {
            if expected == "candidate" {
                fs::write(
                    repo.join(FILE),
                    module.replace(", assignment(=)", "").replace(
                        "  interface assignment(=)\n    module procedure assign_from_int\n  end interface\n",
                        "",
                    ),
                )?;
                fs::write(&caller_path, program.replace("lhs = 7", "lhs%value = 8"))?;
                run_watch_once(repo, &database)?;
            }
            let cli = run_packaged_cli_json(
                &executable,
                repo,
                &database,
                &[
                    "symbols",
                    "relations",
                    "--file",
                    FILE,
                    "--symbol",
                    TARGET,
                    "--symbol-kind",
                    "function",
                    "--symbol-parent",
                    "conversions",
                    "--symbol-signature",
                    SIGNATURE,
                    "--view",
                    "analysis",
                    "--analysis-mode",
                    "impact",
                    "--direction",
                    "inbound",
                    "--minimum-confidence",
                    "low",
                    "--resolution",
                    "resolved",
                    "--include-dead-code",
                ],
            )?;
            let wire: Value = toon_format::decode_default(&mcp.call_tool(
                "atlas_symbol_relations",
                &json!({
                    "file": FILE, "symbol": TARGET, "symbol_kind": "function",
                    "symbol_parent": "conversions", "symbol_signature": SIGNATURE,
                    "view": "analysis", "analysis_mode": "impact", "direction": "inbound",
                    "minimum_confidence": "low", "resolution": "resolved", "include_dead_code": true,
                }),
            )?)?;
            for response in [&cli, &wire] {
                require_pinned_analysis_finding(response, "dead_code", expected)?;
            }
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || mcp.shutdown())
}

#[test]
fn ruby_static_imports_and_method_dispatch_survive_cli_mcp_and_watch() -> Result<(), Box<dyn Error>>
{
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let filename = "client.rb";
    let fixture = r"class Client
  def run; end; def self.run; end
end
";
    let static_loads = r"require_relative 'present'
require_relative 'feature.v1'
require_relative 'feature.RB'
";
    fs::write(repo.join(filename), format!("{static_loads}{fixture}"))?;
    for name in ["present.rb", "feature.v1.rb", "feature.RB", "feature.RB.rb"] {
        fs::write(repo.join(name), "PRESENT = true\n")?;
    }
    let executable = mcp_contract_executable();
    run_scan(&repo, &database)?;

    let mut mcp = McpContractSession::spawn(&executable, &repo, &database)?;
    let result = (|| {
        let revised = r"Object.send(:define_method, :require_relative) { |path| nil }
class Client
  def run; end; def self.run; end
  class << self
    def self.second_level; end
    class EigenClass; end
    [1].each do
      module EigenModule; end
    end
  end
  Other.class_eval do
    def foreign; end
  end
end
";
        let explicit_loads = static_loads.replace("require_relative", "::Kernel.require_relative");
        for (source, imports) in [
            (None, 3),
            (Some(format!("{revised}{static_loads}")), 0),
            (
                Some(format!(
                    "Object.send(:attr_accessor, :other, :require_relative)\n{static_loads}{fixture}"
                )),
                0,
            ),
            (
                Some(format!(
                    "Object.send(:attr_writer, :require_relative)\n{static_loads}{fixture}"
                )),
                3,
            ),
            (
                Some(format!(
                    "::Kernel.private_class_method(:puts, :require_relative)\n{explicit_loads}{fixture}"
                )),
                0,
            ),
        ] {
            if let Some(source) = source {
                fs::write(repo.join(filename), source)?;
                run_watch_once(&repo, &database)?;
            }
            let cli_symbols = run_packaged_cli_json(
                &executable,
                &repo,
                &database,
                &["symbols", "list", "--file", filename],
            )?;
            let mcp_symbols: Value = toon_format::decode_default(&mcp.call_tool(
                "atlas_symbols",
                &json!({"file": filename, "content_selection": "source"}),
            )?)?;
            for symbols in [&cli_symbols, &mcp_symbols["symbols"]] {
                require_json_array_len(symbols, &[], 3)?;
                require_json_string(symbols, &["1", "method_dispatch"], "instance")?;
                require_json_string(symbols, &["2", "method_dispatch"], "singleton")?;
            }
            let cli_relations = run_packaged_cli_json(
                &executable,
                &repo,
                &database,
                &[
                    "symbols",
                    "relations",
                    "--file",
                    filename,
                    "--relation",
                    "imports",
                ],
            )?;
            let mcp_relations: Value = toon_format::decode_default(&mcp.call_tool(
                "atlas_symbol_relations",
                &json!({"file": filename, "relation": "imports"}),
            )?)?;
            for relations in [&cli_relations, &mcp_relations] {
                require_json_usize(relations, &["symbol_relations", "returned"], imports)?;
                if imports != 0 {
                    let rows = relations["symbol_relations"]["rows"]
                        .as_array()
                        .ok_or("missing Ruby import rows")?;
                    let resolved_paths = rows
                        .iter()
                        .map(|row| row["target"]["entity"]["selector"]["path"].as_str())
                        .collect::<BTreeSet<_>>();
                    let expected = BTreeSet::from([
                        Some("present.rb"),
                        Some("feature.v1.rb"),
                        Some("feature.RB.rb"),
                    ]);
                    if resolved_paths != expected {
                        return Err(format!("Ruby import paths differ: {resolved_paths:?}").into());
                    }
                }
            }
            let method_signatures = [
                cli_symbols[1]["signature"]
                    .as_str()
                    .ok_or("missing Ruby instance signature")?,
                cli_symbols[2]["signature"]
                    .as_str()
                    .ok_or("missing Ruby singleton signature")?,
            ];
            assert_ruby_method_containment(
                &executable,
                &repo,
                &database,
                filename,
                &mut mcp,
                method_signatures,
            )?;
        }
        fs::write(
            repo.join(filename),
            "class Client\n  def keep\n    1\n  end\n  def broken(\n    other()\nend\n",
        )?;
        run_watch_once(&repo, &database)?;
        assert_malformed_language_outline(
            &executable,
            &repo,
            &database,
            &mut mcp,
            filename,
            "keep",
            "failed",
        )
    })();
    complete_mcp_test_after_shutdown(result, || mcp.shutdown())
}

/// Verify that both installed surfaces label recovered declarations and keep call coverage incomplete.
fn assert_malformed_language_outline(
    executable: &Path,
    repo: &Path,
    database: &Path,
    mcp: &mut McpContractSession,
    file: &str,
    recovered_name: &str,
    coverage_state: &str,
) -> Result<(), Box<dyn Error>> {
    let cli = run_packaged_cli_json(
        executable,
        repo,
        database,
        &["symbols", "list", "--file", file],
    )?;
    let wire: Value = toon_format::decode_default(&mcp.call_tool(
        "atlas_symbols",
        &json!({"file": file, "content_selection": "source"}),
    )?)?;
    for symbols in [&cli, &wire["symbols"]] {
        let declaration = symbols
            .as_array()
            .into_iter()
            .flatten()
            .find(|row| row["name"] == recovered_name)
            .ok_or_else(|| {
                io::Error::other(format!(
                    "missing recovered declaration {recovered_name} in {file}"
                ))
            })?;
        require_json_string(declaration, &["parser"], "fallback")?;
    }
    let cli = run_packaged_cli_json(
        executable,
        repo,
        database,
        &[
            "symbols",
            "relations",
            "--file",
            file,
            "--relation",
            "calls",
        ],
    )?;
    let wire: Value = toon_format::decode_default(&mcp.call_tool(
        "atlas_symbol_relations",
        &json!({"file": file, "relation": "calls", "content_selection": "source"}),
    )?)?;
    for graph in [&cli, &wire] {
        require_json_usize(graph, &["symbol_relations", "returned"], 0)?;
        require_json_string(
            graph,
            &["symbol_relations", "anchor", "coverage", "0", "state"],
            coverage_state,
        )?;
    }
    Ok(())
}

/// Require both same-line declarations to have their own resolved target.
fn assert_ruby_method_containment(
    executable: &Path,
    repo: &Path,
    database: &Path,
    filename: &str,
    mcp: &mut McpContractSession,
    method_signatures: [&str; 2],
) -> Result<(), Box<dyn Error>> {
    let cli = run_packaged_cli_json(
        executable,
        repo,
        database,
        &[
            "symbols",
            "relations",
            "--file",
            filename,
            "--symbol",
            "Client",
            "--relation",
            "contains",
            "--output-bytes",
            "65536",
        ],
    )?;
    let mcp_result: Value = toon_format::decode_default(&mcp.call_tool(
        "atlas_symbol_relations",
        &json!({"file": filename, "symbol": "Client", "relation": "contains", "output_bytes": 65536}),
    )?)?;
    for relations in [&cli, &mcp_result] {
        let rows = relations["symbol_relations"]["rows"]
            .as_array()
            .ok_or("missing Ruby containment rows")?;
        require_json_array_len(relations, &["symbol_relations", "rows"], 2)?;
        let mut signatures = BTreeSet::new();
        for row in rows {
            require_json_string(row, &["relation", "resolution", "status"], "resolved")?;
            let source = &row["source"]["entity"]["selector"]["symbol"];
            let target = &row["target"]["entity"]["selector"]["symbol"];
            require_json_string(source, &["name"], "Client")?;
            require_json_string(target, &["name"], "run")?;
            let signature = target["signature"]
                .as_str()
                .ok_or("missing Ruby target signature")?;
            signatures.insert(signature);
        }
        if signatures != BTreeSet::from(method_signatures) {
            return Err(
                format!("Ruby containment target signatures differ: {signatures:?}").into(),
            );
        }
    }
    Ok(())
}

#[test]
fn fortran_module_nature_and_target_changes_survive_cli_mcp_and_watch() -> Result<(), Box<dyn Error>>
{
    const CONSUMER_FILE: &str = "consumer.F90";
    const PROVIDER_FILE: &str = "repository.f90";

    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let source = "program Consumer\n  use, NON_INTRINSIC :: ISO_C_BINDING, only: fixture_value\nend program Consumer\n\
                  program ImplicitNature\n  use ISO_C_BINDING\nend program ImplicitNature\n\
                  program IntrinsicNature\n  use, INTRINSIC :: ISO_C_BINDING\nend program IntrinsicNature\n";
    let module = "module iso_c_binding\n  integer, parameter :: fixture_value = 1\nend module iso_c_binding\n";
    let consumer_expression = source.replace(
        "end program Consumer",
        "  print *, abs(-1)\nend program Consumer",
    );
    let preceding_expression =
        format!("program earlier\n  print *, abs(-1)\nend program earlier\n{source}");
    let provider_expression = module.replace(" = 1", " = abs(-1)");
    let consumer_include = source.replace(
        "end program Consumer",
        "  include 'missing.inc'\nend program Consumer",
    );
    let provider_include = module.replace("end module", "  include 'missing.inc'\nend module");
    let malformed_provider = format!("{module}program broken\n  print *, (\nend program broken\n");
    let renamed_provider = module.replace("iso_c_binding", "renamed_module");
    fs::write(repo.join(CONSUMER_FILE), source)?;
    let provider = repo.join(PROVIDER_FILE);
    fs::write(&provider, module)?;
    let executable = mcp_contract_executable();
    run_scan(&repo, &database)?;

    let mut mcp = McpContractSession::spawn(&executable, &repo, &database)?;
    let result = (|| {
        let duplicate = repo.join("duplicate.f90");
        for (consumer, definition, expected, coverage) in [
            (source, module, "resolved", "complete"),
            (&consumer_expression, module, "resolved", "partial"),
            (&preceding_expression, module, "resolved", "partial"),
            (source, &provider_expression, "resolved", "complete"),
            (
                &consumer_expression,
                &provider_expression,
                "ambiguous",
                "partial",
            ),
            (source, &renamed_provider, "unresolved", "complete"),
            (&consumer_include, module, "unresolved", "partial"),
            (source, &provider_include, "unresolved", "complete"),
            (source, &malformed_provider, "unresolved", "complete"),
            (source, module, "resolved", "complete"),
        ] {
            if expected == "ambiguous" {
                fs::write(&duplicate, module.to_ascii_uppercase())?;
            } else if duplicate.is_file() {
                fs::remove_file(&duplicate)?;
            }
            fs::write(repo.join(CONSUMER_FILE), consumer)?;
            fs::write(&provider, definition)?;
            run_watch_once(&repo, &database)?;

            for (symbol, status) in [
                ("Consumer", expected),
                ("ImplicitNature", "unresolved"),
                ("IntrinsicNature", "unresolved"),
            ] {
                let cli: Value = run_packaged_cli_json(
                    &executable,
                    &repo,
                    &database,
                    &[
                        "symbols",
                        "relations",
                        "--file",
                        CONSUMER_FILE,
                        "--symbol",
                        symbol,
                        "--relation",
                        "imports",
                    ],
                )?;
                let wire: Value = toon_format::decode_default(&mcp.call_tool(
                    "atlas_symbol_relations",
                    &json!({"file": CONSUMER_FILE, "symbol": symbol, "relation": "imports"}),
                )?)?;
                for response in [&cli, &wire] {
                    require_json_string(
                        response,
                        &["symbol_relations", "anchor", "coverage", "0", "state"],
                        coverage,
                    )?;
                    let rows = &response["symbol_relations"]["rows"];
                    require_json_array_len(rows, &[], 1)?;
                    require_json_string(rows, &["0", "relation", "resolution", "status"], status)?;
                    if status == "resolved" {
                        require_json_string(
                            rows,
                            &["0", "target", "entity", "selector", "symbol", "file"],
                            PROVIDER_FILE,
                        )?;
                    } else if status == "ambiguous" {
                        require_json_usize(
                            rows,
                            &["0", "relation", "resolution", "candidates"],
                            2,
                        )?;
                    }
                }
            }
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || mcp.shutdown())
}

#[test]
fn fortran_direct_calls_keep_scope_and_fixed_form_positions() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let free = "program driver\n  implicit none\n  call wRiTe_It()\n  block\n    procedure(write_it), pointer :: routine\n    routine => write_it\n    call routine()\n  end block\n  print *, abs(-1)\ncontains\n  subroutine write_it()\n  end subroutine\nend program\nsubroutine write_it()\nend subroutine\n";
    let fixed = "      PROGRAM LEGACY\n      CALL REPORT\n      CONTAINS\n      SUBROUTINE REPORT\n      END SUBROUTINE REPORT\n      END PROGRAM LEGACY\n";
    fs::write(repo.join("driver.F90"), free)?;
    fs::write(repo.join("legacy.FOR"), fixed)?;
    let generic = "generic_dispatch.f90";
    fs::write(
        repo.join(generic),
        "program dispatch\n  implicit none\n  interface visit\n    procedure visit, visit_real\n  end interface\n  call visit(1.5)\ncontains\n  subroutine visit(value)\n    integer, intent(in) :: value\n  end subroutine visit\n  subroutine visit_real(value)\n    real, intent(in) :: value\n  end subroutine visit_real\nend program dispatch\n",
    )?;
    let recursive = "recursive_procedure.f90";
    fs::write(
        repo.join(recursive),
        "module walker\n  use constants, only: initial_depth\ncontains\n  recursive subroutine traverse(depth)\n    integer, intent(in) :: depth\n    integer :: index\n    do index = 1, depth\n      call traverse(depth - index)\n    end do\n  end subroutine traverse\nend module walker\n",
    )?;
    let caller = "expression_caller.f90";
    let callee = "expression_callee.f90";
    let callee_signature = "integer function measure()";
    fs::write(
        repo.join(caller),
        "program reporter\n  integer, external :: measure\n  print *, measure()\nend program reporter\n",
    )?;
    fs::write(
        repo.join(callee),
        format!("{callee_signature}\n  measure = 2\nend function measure\n"),
    )?;
    run_scan(&repo, &database)?;

    let executable = mcp_contract_executable();
    let mut mcp = McpContractSession::spawn(&executable, &repo, &database)?;
    let result = (|| {
        for (file, host, occurrence_line, target_status) in [
            ("driver.F90", "driver", 3, "resolved"),
            ("legacy.FOR", "LEGACY", 2, "resolved"),
            ("driver.F90", "driver", 3, "unresolved"),
        ] {
            if target_status == "unresolved" {
                fs::write(
                    repo.join(file),
                    free.replace("  subroutine write_it()", "  subroutine another_name()"),
                )?;
                run_watch_once(&repo, &database)?;
            }
            let cli = run_packaged_cli_json(
                &executable,
                &repo,
                &database,
                &[
                    "symbols",
                    "relations",
                    "--file",
                    file,
                    "--symbol",
                    host,
                    "--relation",
                    "calls",
                    "--include-occurrences",
                ],
            )?;
            let wire: Value = toon_format::decode_default(&mcp.call_tool(
                "atlas_symbol_relations",
                &json!({"file": file, "symbol": host, "relation": "calls", "include_occurrences": true}),
            )?)?;
            for response in [&cli, &wire] {
                let relation_rows = &response["symbol_relations"]["rows"];
                let expected_rows = if file == "driver.F90" { 2 } else { 1 };
                require_json_array_len(relation_rows, &[], expected_rows)?;
                let rows = relation_rows
                    .as_array()
                    .ok_or_else(|| io::Error::other("Fortran calls omitted relation rows"))?;
                let call = rows
                    .iter()
                    .find(|row| row["occurrences"][0]["span"]["start_line"] == occurrence_line)
                    .ok_or_else(|| io::Error::other("Fortran call omitted its physical line"))?;
                require_json_string(call, &["relation", "resolution", "status"], target_status)?;
                if target_status == "resolved" {
                    require_json_string(
                        call,
                        &["target", "entity", "selector", "symbol", "parent"],
                        host,
                    )?;
                }
                if file == "driver.F90" {
                    let pointer = rows
                        .iter()
                        .find(|row| row["occurrences"][0]["span"]["start_line"] == 7)
                        .ok_or_else(|| {
                            io::Error::other("Fortran pointer call omitted its source")
                        })?;
                    require_json_string(
                        pointer,
                        &["relation", "resolution", "status"],
                        "unresolved",
                    )?;
                } else {
                    require_json_usize(call, &["occurrences", "0", "span", "start_column"], 6)?;
                    require_json_usize(call, &["occurrences", "0", "span", "end_column"], 17)?;
                }
            }
        }
        let cli = run_packaged_cli_json(
            &executable,
            &repo,
            &database,
            &["symbols", "relations", "--file", caller],
        )?;
        let wire: Value = toon_format::decode_default(
            &mcp.call_tool("atlas_symbol_relations", &json!({"file": caller}))?,
        )?;
        for response in [&cli, &wire] {
            require_json_string(
                response,
                &["symbol_relations", "anchor", "coverage", "0", "state"],
                "partial",
            )?;
            require_json_array_len(response, &["symbol_relations", "rows"], 0)?;
        }
        let cli = run_packaged_cli_json(
            &executable,
            &repo,
            &database,
            &[
                "symbols",
                "relations",
                "--file",
                generic,
                "--symbol",
                "dispatch",
                "--relation",
                "calls",
                "--include-occurrences",
            ],
        )?;
        let wire: Value = toon_format::decode_default(&mcp.call_tool(
            "atlas_symbol_relations",
            &json!({"file":generic,"symbol":"dispatch","relation":"calls","include_occurrences":true}),
        )?)?;
        for response in [&cli, &wire] {
            let rows = &response["symbol_relations"]["rows"];
            require_json_array_len(rows, &[], 1)?;
            let row = &rows[0];
            require_json_string(row, &["relation", "resolution", "status"], "unresolved")?;
            require_json_string(row, &["relation", "resolution", "reference"], "visit")?;
            require_json_usize(row, &["occurrences", "0", "span", "start_line"], 6)?;
        }
        let cli = run_packaged_cli_json(
            &executable,
            &repo,
            &database,
            &[
                "symbols",
                "relations",
                "--file",
                recursive,
                "--symbol",
                "traverse",
                "--relation",
                "calls",
                "--view",
                "analysis",
                "--analysis-mode",
                "architecture",
                "--include-cycles",
            ],
        )?;
        let wire: Value = toon_format::decode_default(&mcp.call_tool(
            "atlas_symbol_relations",
            &json!({"file":recursive,"symbol":"traverse","relation":"calls","view":"analysis","analysis_mode":"architecture","include_cycles":true}),
        )?)?;
        for response in [&cli, &wire] {
            let cycle = require_pinned_analysis_finding(response, "dependency_cycle", "candidate")?;
            require_json_usize(cycle, &["metric"], 1)?;
            require_json_array_len(cycle, &["nodes"], 1)?;
            let selector = &cycle["nodes"][0]["node"]["entity"]["selector"]["symbol"];
            require_json_string(selector, &["file"], recursive)?;
            require_json_string(selector, &["name"], "traverse")?;
            require_json_string(selector, &["parent"], "walker")?;
            require_json_string(
                selector,
                &["signature"],
                "recursive subroutine traverse(depth)",
            )?;
        }
        let cli = run_packaged_cli_json(
            &executable,
            &repo,
            &database,
            &[
                "symbols",
                "relations",
                "--file",
                callee,
                "--symbol",
                "measure",
                "--symbol-kind",
                "function",
                "--symbol-signature",
                callee_signature,
                "--direction",
                "inbound",
                "--resolution",
                "resolved",
                "--view",
                "analysis",
                "--analysis-mode",
                "impact",
                "--include-dead-code",
            ],
        )?;
        let wire: Value = toon_format::decode_default(&mcp.call_tool(
            "atlas_symbol_relations",
            &json!({"file": callee, "symbol": "measure", "symbol_kind": "function",
                "symbol_signature": callee_signature, "direction": "inbound", "resolution": "resolved",
                "view": "analysis", "analysis_mode": "impact", "include_dead_code": true}),
        )?)?;
        for response in [&cli, &wire] {
            let finding = require_pinned_analysis_finding(response, "dead_code", "inconclusive")?;
            require_json_string(
                finding,
                &["summary"],
                "Fortran function references in expressions are not resolved",
            )?;
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || mcp.shutdown())
}

#[test]
fn sql_structural_name_selectors_follow_cli_mcp_and_watch() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let file = "schema.sql";
    let source = "-- déclaration\r\n/* λ */ CREATE TABLE sales.\"Données\"(id int);\r\nCREATE VIEW \"Résumé\" AS SELECT 1;\r\n";
    fs::write(repo.join(file), source)?;
    run_scan(&repo, &database)?;

    let executable = mcp_contract_executable();
    let mut mcp = McpContractSession::spawn(&executable, &repo, &database)?;
    let result = (|| {
        for name in ["\"Résumé\"", "\"Vue Renommée\""] {
            let current = source.replace("\"Résumé\"", name);
            if name != "\"Résumé\"" {
                fs::write(repo.join(file), &current)?;
                run_watch_once(&repo, &database)?;
            }
            let cli = run_packaged_cli_json(
                &executable,
                &repo,
                &database,
                &["symbols", "list", "--file", file],
            )?;
            let wire: Value = toon_format::decode_default(&mcp.call_tool(
                "atlas_symbols",
                &json!({"file": file, "content_selection": "source"}),
            )?)?;
            for symbols in [&cli, &wire["symbols"]] {
                require_json_array_len(symbols, &[], 2)?;
                for (ordinal, label, line) in [("0", "sales.\"Données\"", 2), ("1", name, 3)] {
                    let start = current
                        .find(label)
                        .ok_or_else(|| io::Error::other("missing fixture name"))?;
                    require_json_string(symbols, &[ordinal, "name"], label)?;
                    require_json_string(symbols, &[ordinal, "parser"], "structural")?;
                    require_json_usize(symbols, &[ordinal, "start"], line)?;
                    require_json_usize(
                        symbols,
                        &[ordinal, "source_selector", "byte_start"],
                        start,
                    )?;
                    require_json_usize(
                        symbols,
                        &[ordinal, "source_selector", "byte_end"],
                        start + label.len(),
                    )?;
                }
            }
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || mcp.shutdown())
}

#[test]
fn sql_sqlite_closed_schema_dependencies_feed_installed_analyses() -> Result<(), Box<dyn Error>> {
    let fixture = tempfile::tempdir()?;
    let repo = fixture.path();
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let file = "schema.sqlite";
    let schema = r#"CREATE TABLE main.first(id INTEGER PRIMARY KEY, peer INTEGER REFERENCES second(id));
CREATE TABLE "SECOND"(id INTEGER PRIMARY KEY, peer INTEGER REFERENCES "FiRsT"(id));
"#;
    let target = r#""SECOND""#;
    let executable = mcp_contract_executable();
    fs::write(repo.join(file), schema)?;
    run_scan(repo, &database)?;
    let symbols = run_packaged_cli_json(
        &executable,
        repo,
        &database,
        &["symbols", "list", "--file", file],
    )?;
    let declaration = symbols
        .as_array()
        .ok_or("missing SQLite declarations")?
        .iter()
        .find(|symbol| symbol["name"] == target)
        .ok_or("missing SQLite foreign-key target declaration")?;
    let parent = declaration["parent"]
        .as_str()
        .filter(|parent| !parent.is_empty());
    let target_anchor = json!({
        "kind":"symbol","file":file,"name":target,"symbol_kind":declaration["kind"],
        "signature":declaration["signature"],"parent":parent,
    });
    let target_json = target_anchor.to_string();
    let mut mcp = McpContractSession::spawn(&executable, repo, &database)?;
    let result = (|| {
        let selector = [
            "symbols",
            "relations",
            "--file",
            file,
            "--symbol",
            "main.first",
            "--relation",
            "depends-on",
        ];
        for (change, status) in [
            (None, "resolved"),
            (
                Some(r#"ALTER TABLE "SECOND" RENAME TO renamed;"#),
                "unresolved",
            ),
            (Some(""), "resolved"),
        ] {
            if let Some(change) = change {
                fs::write(repo.join(file), format!("{schema}{change}\n"))?;
                run_watch_once(repo, &database)?;
            }
            let cli = run_packaged_cli_json(
                &executable,
                repo,
                &database,
                &[selector.as_slice(), &["--include-occurrences"]].concat(),
            )?;
            let wire: Value = toon_format::decode_default(&mcp.call_tool("atlas_symbol_relations", &json!({
                "file":file,"symbol":"main.first","relation":"depends-on","include_occurrences":true,
            }))?)?;
            for response in [&cli, &wire] {
                let rows = &response["symbol_relations"]["rows"];
                require_json_array_len(rows, &[], 1)?;
                let row = &rows[0];
                require_json_string(row, &["relation", "resolution", "status"], status)?;
                require_json_usize(row, &["occurrences", "0", "span", "start_line"], 1)?;
                if status == "resolved" {
                    require_json_string(
                        row,
                        &["target", "entity", "selector", "symbol", "name"],
                        target,
                    )?;
                } else {
                    require_json_string(row, &["relation", "resolution", "reference"], "second")?;
                }
            }
            for (mode, finding_kind, expected_status, flag) in [
                (
                    "trace",
                    "static_trace",
                    "confirmed",
                    &["--trace-target", target_json.as_str()][..],
                ),
                (
                    "architecture",
                    "dependency_cycle",
                    "candidate",
                    &["--include-cycles"][..],
                ),
            ] {
                let cli = run_packaged_cli_json(
                    &executable,
                    repo,
                    &database,
                    &[
                        selector.as_slice(),
                        &[
                            "--view",
                            "analysis",
                            "--depth",
                            "3",
                            "--analysis-mode",
                            mode,
                        ],
                        flag,
                    ]
                    .concat(),
                )?;
                let mut request = json!({
                    "file":file,"symbol":"main.first","relation":"depends-on","view":"analysis",
                    "depth":3,"analysis_mode":mode,
                });
                if mode == "trace" {
                    request["trace_target"] = json!(target);
                    request["trace_target_file"] = json!(file);
                    request["trace_target_kind"] = declaration["kind"].clone();
                    request["trace_target_parent"] = json!(parent);
                    request["trace_target_signature"] = declaration["signature"].clone();
                } else {
                    request["include_cycles"] = json!(true);
                }
                let wire: Value = toon_format::decode_default(
                    &mcp.call_tool("atlas_symbol_relations", &request)?,
                )?;
                for response in [&cli, &wire] {
                    let findings = response["symbol_relations"]["findings"]
                        .as_array()
                        .ok_or("missing SQLite graph findings")?;
                    let finding = findings
                        .iter()
                        .find(|f| f["kind"] == finding_kind)
                        .ok_or("missing requested SQLite graph finding")?;
                    if status == "resolved" {
                        require_json_string(finding, &["status"], expected_status)?;
                        let names = finding["nodes"]
                            .as_array()
                            .ok_or("missing SQLite analysis nodes")?
                            .iter()
                            .map(|n| {
                                n["node"]["entity"]["selector"]["symbol"]["name"]
                                    .as_str()
                                    .ok_or("missing SQLite analysis symbol")
                            })
                            .collect::<Result<Vec<_>, _>>()?;
                        let expected = ["main.first", target];
                        let matches_expected = if mode == "trace" {
                            names == expected
                        } else {
                            names.len() == expected.len()
                                && names.iter().copied().collect::<BTreeSet<_>>()
                                    == BTreeSet::from(expected)
                        };
                        if !matches_expected {
                            return Err(format!("unexpected SQLite {mode} nodes: {names:?}").into());
                        }
                    } else {
                        require_json_string(finding, &["status"], "inconclusive")?;
                    }
                }
            }
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || mcp.shutdown())
}

#[test]
fn sql_mariadb_reference_follows_the_live_cli_and_mcp_source() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let file = "schema.mariadb";
    let ddl = |table| {
        format!(
            "CREATE TABLE parent (id BIGINT AUTO_INCREMENT PRIMARY KEY);\r\nCREATE TABLE {table} (parent_id BIGINT);\r\nALTER TABLE {table} ADD FOREIGN KEY (parent_id) REFERENCES parent(id);\r\n"
        )
    };
    fs::write(repo.join(file), ddl("`child`"))?;
    run_scan(&repo, &database)?;
    let executable = mcp_contract_executable();
    let mut mcp = McpContractSession::spawn(&executable, &repo, &database)?;
    let result = (|| {
        for table in ["`child`", "`updated_child`"] {
            if table != "`child`" {
                fs::write(repo.join(file), ddl(table))?;
                run_watch_once(&repo, &database)?;
            }
            let cli_symbols = run_packaged_cli_json(
                &executable,
                &repo,
                &database,
                &["symbols", "list", "--file", file],
            )?;
            let wire_symbols: Value = toon_format::decode_default(&mcp.call_tool(
                "atlas_symbols",
                &json!({"file": file, "content_selection": "source"}),
            )?)?;
            for symbols in [&cli_symbols, &wire_symbols["symbols"]] {
                require_json_array_len(symbols, &[], 2)?;
                require_json_string(symbols, &["1", "name"], table)?;
                require_json_string(symbols, &["1", "parser"], "structural")?;
            }
            let cli = run_packaged_cli_json(
                &executable,
                &repo,
                &database,
                &[
                    "symbols",
                    "relations",
                    "--file",
                    file,
                    "--symbol",
                    table,
                    "--relation",
                    "depends-on",
                    "--include-occurrences",
                ],
            )?;
            let wire: Value = toon_format::decode_default(&mcp.call_tool(
                "atlas_symbol_relations",
                &json!({"file": file, "symbol": table, "relation": "depends-on", "include_occurrences": true}),
            )?)?;
            for response in [&cli, &wire] {
                let rows = &response["symbol_relations"]["rows"];
                require_json_array_len(rows, &[], 1)?;
                require_json_string(
                    rows,
                    &["0", "source", "entity", "selector", "symbol", "name"],
                    table,
                )?;
                require_json_string(
                    rows,
                    &["0", "relation", "resolution", "reference"],
                    "parent",
                )?;
                require_json_string(
                    rows,
                    &["0", "relation", "resolution", "status"],
                    "unresolved",
                )?;
                let occurrences = &rows[0]["occurrences"];
                require_json_array_len(occurrences, &[], 1)?;
                require_json_usize(occurrences, &["0", "span", "start_line"], 3)?;
            }
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || mcp.shutdown())
}

#[test]
fn sql_declared_dependencies_keep_distinct_source_occurrences() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let file = "schema.postgresql";
    let definition = "  a INT REFERENCES sales.parent(id), b INT REFERENCES sales.parent(id),";
    let alter =
        "ALTER TABLE sales.child ADD CONSTRAINT fk FOREIGN KEY (a) REFERENCES sales.parent(id);";
    let migration = "migration.postgresql";
    fs::write(
        repo.join(file),
        format!(
            "CREATE TABLE sales.parent (id INT);\r\nCREATE TABLE sales.child (\r\n{definition}\r\n  label VARCHAR(80) DEFAULT 'REFERENCES fake');\r\nCREATE TABLE sales.unrelated (id INT);\r\n{alter}\r\n"
        ),
    )?;
    fs::write(
        repo.join(migration),
        "ALTER TABLE pending ADD CONSTRAINT fk FOREIGN KEY (a) REFERENCES migration_parent(id);\r\nBROKEN STATEMENT;",
    )?;
    run_scan(&repo, &database)?;
    let executable = mcp_contract_executable();
    let cli = run_packaged_cli_json(
        &executable,
        &repo,
        &database,
        &[
            "symbols",
            "relations",
            "--file",
            file,
            "--symbol",
            "sales.child",
            "--relation",
            "depends-on",
            "--include-occurrences",
        ],
    )?;
    let mut mcp = McpContractSession::spawn(&executable, &repo, &database)?;
    let result = (|| {
        let wire: Value = toon_format::decode_default(&mcp.call_tool(
            "atlas_symbol_relations",
            &json!({"file": file, "symbol": "sales.child", "relation": "depends-on", "include_occurrences": true}),
        )?)?;
        for response in [&cli, &wire] {
            let rows = &response["symbol_relations"]["rows"];
            require_json_array_len(rows, &[], 1)?;
            require_json_string(
                rows,
                &["0", "relation", "resolution", "status"],
                "unresolved",
            )?;
            require_json_string(
                rows,
                &["0", "relation", "resolution", "reference"],
                "sales.parent",
            )?;
            require_json_string(
                rows,
                &["0", "source", "entity", "selector", "symbol", "name"],
                "sales.child",
            )?;
            let occurrences = &rows[0]["occurrences"];
            require_json_array_len(occurrences, &[], 3)?;
            let spans = [(3, definition), (6, alter)]
                .into_iter()
                .flat_map(|(line, text)| {
                    text.match_indices("sales.parent")
                        .map(move |(column, reference)| (line, column, reference))
                });
            for (index, (line, column, reference)) in spans.enumerate() {
                let ordinal = index.to_string();
                require_json_usize(occurrences, &[&ordinal, "span", "start_line"], line)?;
                require_json_usize(occurrences, &[&ordinal, "span", "start_column"], column)?;
                require_json_usize(
                    occurrences,
                    &[&ordinal, "span", "end_column"],
                    column + reference.len(),
                )?;
            }
        }
        let cli = run_packaged_cli_json(
            &executable,
            &repo,
            &database,
            &[
                "symbols",
                "relations",
                "--file",
                migration,
                "--relation",
                "depends-on",
                "--include-occurrences",
            ],
        )?;
        let wire: Value = toon_format::decode_default(&mcp.call_tool(
            "atlas_symbol_relations",
            &json!({"file": migration, "relation": "depends-on", "include_occurrences": true}),
        )?)?;
        for response in [&cli, &wire] {
            let rows = &response["symbol_relations"]["rows"];
            require_json_array_len(rows, &[], 1)?;
            require_json_string(rows, &["0", "source", "entity", "selector", "kind"], "file")?;
            require_json_string(
                rows,
                &["0", "source", "entity", "selector", "path"],
                migration,
            )?;
            require_json_string(
                rows,
                &["0", "relation", "resolution", "reference"],
                "migration_parent",
            )?;
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || mcp.shutdown())
}

#[test]
fn abap_outline_keeps_exact_declarations_and_partial_relation_coverage()
-> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let file = "zcl_worker.ABAP";
    let source = concat!(
        "CLASS zcl_worker DEFINITION.\r\n",
        "  PUBLIC SECTION.\r\n",
        "    INTERFACES zif_remote.\r\n",
        "    METHODS run.\r\n",
        "    CLASS-METHODS check.\r\n",
        "ENDCLASS.\r\n",
        "CLASS zcl_worker IMPLEMENTATION.\r\n",
        "  METHOD run.\r\n",
        "    CALL METHOD (unknown).\r\n",
        "    zcl_remote=>check( ).\r\n",
        "    ZCL_WORKER=>CHECK( ).\r\n",
        "  ENDMETHOD.\r\n",
        "  METHOD check. ENDMETHOD.\r\n",
        "ENDCLASS.\r\n",
    );
    fs::write(repo.join(file), source)?;
    run_scan(&repo, &database)?;
    let executable = mcp_contract_executable();
    let cli = run_packaged_cli_json(
        &executable,
        &repo,
        &database,
        &["symbols", "list", "--file", file],
    )?;
    let cli_graph = run_packaged_cli_json(
        &executable,
        &repo,
        &database,
        &[
            "symbols",
            "relations",
            "--file",
            file,
            "--symbol",
            "run",
            "--symbol-signature",
            "METHOD run.",
            "--relation",
            "calls",
            "--include-occurrences",
        ],
    )?;
    let mut mcp = McpContractSession::spawn(&executable, &repo, &database)?;
    let result = (|| {
        let wire: Value = toon_format::decode_default(&mcp.call_tool(
            "atlas_symbols",
            &json!({"file": file, "content_selection": "source"}),
        )?)?;
        let arguments = json!({
            "file": file, "symbol": "run", "symbol_signature": "METHOD run.",
            "relation": "calls", "include_occurrences": true,
        });
        let wire_graph: Value =
            toon_format::decode_default(&mcp.call_tool("atlas_symbol_relations", &arguments)?)?;
        let interfaces: Value = toon_format::decode_default(&mcp.call_tool(
            "atlas_symbol_relations",
            &json!({"file": file, "symbol": "zcl_worker", "relation": "depends-on", "include_occurrences": true}),
        )?)?;
        for symbols in [&cli, &wire["symbols"]] {
            require_json_array_len(symbols, &[], 5)?;
            require_json_string(symbols, &["0", "name"], "zcl_worker")?;
            require_json_string(symbols, &["0", "parser"], "tree-sitter")?;
            require_json_string(symbols, &["3", "name"], "run")?;
            require_json_string(symbols, &["3", "parent"], "zcl_worker")?;
            let start = source
                .find("METHOD run.")
                .ok_or_else(|| io::Error::other("missing ABAP body"))?;
            require_json_usize(symbols, &["3", "start"], 8)?;
            require_json_usize(symbols, &["3", "source_selector", "byte_start"], start)?;
        }
        for graph in [&cli_graph, &wire_graph] {
            require_json_usize(graph, &["symbol_relations", "returned"], 2)?;
            require_json_string(
                graph,
                &["symbol_relations", "anchor", "coverage", "0", "state"],
                "partial",
            )?;
            let rows = graph["symbol_relations"]["rows"]
                .as_array()
                .ok_or_else(|| io::Error::other("expected ABAP relation rows"))?;
            let unresolved = rows
                .iter()
                .find(|row| row["relation"]["resolution"]["status"] == "unresolved")
                .ok_or_else(|| io::Error::other("expected unresolved remote method"))?;
            require_json_string(
                unresolved,
                &["relation", "resolution", "reference"],
                "zcl_remote=>check",
            )?;
            require_json_usize(unresolved, &["occurrences", "0", "span", "start_line"], 10)?;
            let resolved = rows
                .iter()
                .find(|row| row["relation"]["resolution"]["status"] == "resolved")
                .ok_or_else(|| io::Error::other("expected the local method body"))?;
            require_json_string(
                resolved,
                &["target", "entity", "selector", "symbol", "name"],
                "check",
            )?;
            require_json_usize(resolved, &["occurrences", "0", "span", "start_line"], 11)?;
        }
        let rows = &interfaces["symbol_relations"]["rows"];
        require_json_array_len(rows, &[], 1)?;
        require_json_string(
            rows,
            &["0", "source", "entity", "selector", "symbol", "name"],
            "zcl_worker",
        )?;
        require_json_string(
            rows,
            &["0", "relation", "resolution", "reference"],
            "zif_remote",
        )?;
        require_json_usize(rows, &["0", "occurrences", "0", "span", "start_line"], 3)?;
        fs::write(
            repo.join(file),
            source.replace("METHOD check. ENDMETHOD.", "METHOD missing. ENDMETHOD."),
        )?;
        run_packaged_cli_json(&executable, &repo, &database, &["watch", "--once"])?;
        let current: Value =
            toon_format::decode_default(&mcp.call_tool("atlas_symbol_relations", &arguments)?)?;
        let rows = current["symbol_relations"]["rows"]
            .as_array()
            .ok_or_else(|| io::Error::other("expected refreshed ABAP relation rows"))?;
        if !rows.iter().any(|row| {
            row["relation"]["resolution"]["status"] == "unresolved"
                && row["relation"]["resolution"]["reference"] == "ZCL_WORKER=>CHECK"
        }) {
            return Err(
                io::Error::other("removed ABAP method body retained a resolved call").into(),
            );
        }
        let malformed = concat!(
            "CLASS zcl_worker DEFINITION.\n",
            "  PUBLIC SECTION.\n",
            "  METHODS keep. METHODS broken.\n",
            "ENDCLASS.\n",
            "CLASS zcl_worker IMPLEMENTATION.\n",
            "  METHOD keep. ENDMETHOD.\n",
            "  METHOD broken.\n",
            "    CALL METHOD\n",
        );
        fs::write(repo.join(file), malformed)?;
        run_watch_once(&repo, &database)?;
        assert_malformed_language_outline(
            &executable,
            &repo,
            &database,
            &mut mcp,
            file,
            "keep",
            "partial",
        )
    })();
    complete_mcp_test_after_shutdown(result, || mcp.shutdown())
}

#[test]
fn cobol_outline_is_default_and_keeps_exact_partial_coverage() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let file = "orders.CBL";
    let source = concat!(
        "000100 IDENTIFICATION DIVISION.\r\n",
        "000200 PROGRAM-ID. ORDERS.\r\n",
        "000250* café\r\n",
        "000300 PROCEDURE DIVISION.\r\n",
        "000400 MAIN-PARAGRAPH.\r\n",
        "000500     PERFORM work-item.\r\n",
        "000600     GOBACK.\r\n",
        "000700 WORK-ITEM.\r\n",
        "000800     EXIT.\r\n",
    );
    fs::write(repo.join(file), source)?;
    fs::write(
        repo.join("other.cbl"),
        source.replace("PROGRAM-ID. ORDERS.", "PROGRAM-ID. OTHER-PROGRAM."),
    )?;
    run_scan(&repo, &database)?;
    let executable = mcp_contract_executable();
    let symbols = run_packaged_cli_json(
        &executable,
        &repo,
        &database,
        &["symbols", "list", "--file", file],
    )?;
    let cli = run_packaged_cli_json(
        &executable,
        &repo,
        &database,
        &[
            "symbols",
            "relations",
            "--file",
            file,
            "--symbol",
            "MAIN-PARAGRAPH",
            "--relation",
            "calls",
            "--include-occurrences",
        ],
    )?;
    let mut mcp = McpContractSession::spawn(&executable, &repo, &database)?;
    let result = (|| {
        let wire: Value = toon_format::decode_default(&mcp.call_tool(
            "atlas_symbols",
            &json!({"file": file, "content_selection": "source"}),
        )?)?;
        for (symbol, start, end, instruction) in [
            ("ORDERS", 2, 9, "000800     EXIT."),
            ("MAIN-PARAGRAPH", 5, 7, "000600     GOBACK."),
            ("WORK-ITEM", 8, 9, "000800     EXIT."),
        ] {
            let cli = run_packaged_cli_json(
                &executable,
                &repo,
                &database,
                &["symbols", "slice", file, symbol],
            )?;
            let wire: Value = toon_format::decode_default(
                &mcp.call_tool("atlas_slice", &json!({"file": file, "symbol": symbol}))?,
            )?;
            for slice in [&cli, &wire["slice"]] {
                require_json_usize(slice, &["start_line"], start)?;
                require_json_usize(slice, &["end_line"], end)?;
                require_json_contains(slice, &["content"], instruction)?;
            }
        }
        let position = source
            .find("MAIN-PARAGRAPH")
            .ok_or_else(|| io::Error::other("missing COBOL paragraph"))?;
        for rows in [&symbols, &wire["symbols"]] {
            require_json_array_len(rows, &[], 3)?;
            require_json_string(rows, &["0", "name"], "ORDERS")?;
            require_json_string(rows, &["1", "name"], "MAIN-PARAGRAPH")?;
            require_json_string(rows, &["1", "parser"], "structural")?;
            require_json_usize(rows, &["1", "source_selector", "byte_start"], position)?;
        }
        let arguments = json!({
            "file": file, "symbol": "MAIN-PARAGRAPH", "relation": "calls", "include_occurrences": true,
        });
        let graph: Value =
            toon_format::decode_default(&mcp.call_tool("atlas_symbol_relations", &arguments)?)?;
        for result in [&cli, &graph] {
            require_json_string(
                result,
                &["symbol_relations", "anchor", "coverage", "0", "state"],
                "partial",
            )?;
            let rows = &result["symbol_relations"]["rows"];
            require_json_array_len(rows, &[], 1)?;
            require_json_string(rows, &["0", "relation", "resolution", "status"], "resolved")?;
            require_json_string(
                rows,
                &["0", "target", "entity", "selector", "symbol", "name"],
                "WORK-ITEM",
            )?;
            require_json_string(
                rows,
                &["0", "target", "entity", "selector", "symbol", "file"],
                file,
            )?;
            require_json_usize(rows, &["0", "occurrences", "0", "span", "start_column"], 19)?;
        }
        fs::write(
            repo.join(file),
            source.replace("000700 WORK-ITEM.", "000700 NEW-NAME."),
        )?;
        run_packaged_cli_json(&executable, &repo, &database, &["watch", "--once"])?;
        let current: Value =
            toon_format::decode_default(&mcp.call_tool("atlas_symbol_relations", &arguments)?)?;
        require_json_string(
            &current,
            &[
                "symbol_relations",
                "rows",
                "0",
                "relation",
                "resolution",
                "status",
            ],
            "unresolved",
        )?;
        let (prefix, suffix) = source.split_once('é').ok_or("missing UTF-8 comment")?;
        let invalid = [prefix.as_bytes(), &[0xe9], suffix.as_bytes()].concat();
        fs::write(repo.join(file), invalid)?;
        run_watch_once(&repo, &database)?;
        let output = StdCommand::new(&executable)
            .current_dir(&repo)
            .env("PROJECTATLAS_NO_TELEMETRY", "1")
            .args([
                "--require-version",
                env!("CARGO_PKG_VERSION"),
                "--format",
                "json",
                "--db",
            ])
            .arg(&database)
            .args(["summary", file])
            .output()?;
        if output.status.success() {
            return Err(io::Error::other("COBOL summary admitted invalid UTF-8 source").into());
        }
        let cli_error: Value = serde_json::from_slice(&output.stderr)?;
        let mcp_error: Value = toon_format::decode_default(&mcp.call_tool_error(
            "atlas_file_summary",
            &json!({"file": file, "content_selection": "source"}),
        )?)?;
        for error in [&cli_error, &mcp_error] {
            require_json_string(error, &["error", "kind"], "verification_incomplete")?;
            require_json_string(
                error,
                &["error", "verification_incomplete", "reason"],
                "source_inspection_failed",
            )?;
        }
        let cli = run_packaged_cli_json(
            &executable,
            &repo,
            &database,
            &["symbols", "list", "--file", file],
        )?;
        let wire: Value = toon_format::decode_default(&mcp.call_tool(
            "atlas_symbols",
            &json!({"file": file, "content_selection": "source"}),
        )?)?;
        require_json_array_len(&cli, &[], 0)?;
        require_json_array_len(&wire, &["symbols"], 0)?;
        fs::write(repo.join(file), source)?;
        run_watch_once(&repo, &database)?;
        let restored: Value =
            toon_format::decode_default(&mcp.call_tool("atlas_symbol_relations", &arguments)?)?;
        require_json_string(
            &restored,
            &[
                "symbol_relations",
                "rows",
                "0",
                "relation",
                "resolution",
                "status",
            ],
            "resolved",
        )?;
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || mcp.shutdown())
}

#[test]
fn cobol_qualified_data_scopes_survive_navigation_and_watch() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let file = "contacts.cpy";
    let source = concat!(
        "       01 CUSTOMER.\r\n",
        "          05 ADDRESS.\r\n",
        "             10 CITY PIC X(24).\r\n",
        "             10 ADDRESS.\r\n",
        "                15 ZIP-CODE PIC 9(5).\r\n",
        "       01 VENDOR.\r\n",
        "          05 ADDRESS.\r\n",
        "             10 CITY PIC X(24).\r\n",
    );
    fs::write(repo.join(file), source)?;
    run_scan(&repo, &database)?;
    let executable = mcp_contract_executable();
    let mut mcp = McpContractSession::spawn(&executable, &repo, &database)?;
    let require = |condition, message| {
        if condition {
            Ok(())
        } else {
            Err(io::Error::other(message))
        }
    };
    let result = (|| {
        let check_anchors = |mcp: &mut McpContractSession, customer: &str| {
            let mut keys = Vec::new();
            for (record, line) in [(customer, 3), ("VENDOR", 8)] {
                let parent = format!("{record}::ADDRESS");
                let cli = run_packaged_cli_json(
                    &executable,
                    &repo,
                    &database,
                    &[
                        "symbols",
                        "relations",
                        "--file",
                        file,
                        "--symbol",
                        "CITY",
                        "--symbol-parent",
                        &parent,
                    ],
                )?;
                let wire: Value = toon_format::decode_default(&mcp.call_tool(
                    "atlas_symbol_relations",
                    &json!({"file": file, "symbol": "CITY", "symbol_parent": parent}),
                )?)?;
                let entity = &cli["symbol_relations"]["anchor"]["entity"];
                require(
                    entity == &wire["symbol_relations"]["anchor"]["entity"],
                    "COBOL graph identity differs across interfaces",
                )?;
                require_json_string(entity, &["selector", "symbol", "parent"], &parent)?;
                keys.push(
                    entity["key"]["stable"]["digest"]
                        .as_str()
                        .ok_or("missing graph key")?
                        .to_owned(),
                );

                let slice = run_packaged_cli_json(
                    &executable,
                    &repo,
                    &database,
                    &["symbols", "slice", file, "CITY", "--symbol-parent", &parent],
                )?;
                let wire: Value = toon_format::decode_default(&mcp.call_tool(
                    "atlas_slice",
                    &json!({"file": file, "symbol": "CITY", "symbol_parent": parent}),
                )?)?;
                for response in [&slice, &wire["slice"]] {
                    require_json_usize(response, &["start_line"], line)?;
                    require_json_usize(response, &["end_line"], line)?;
                    require_json_string(response, &["content"], "             10 CITY PIC X(24).")?;
                }
            }
            require(
                keys[0] != keys[1],
                "the two COBOL fields share a graph identity",
            )?;
            Ok::<_, Box<dyn Error>>(keys)
        };
        let before = check_anchors(&mut mcp, "CUSTOMER")?;

        for (start, line) in [(4, 4), (2, 3)] {
            let query = line.to_string();
            let slice = run_packaged_cli_json(
                &executable,
                &repo,
                &database,
                &["symbols", "slice", file, "ADDRESS", "--symbol-line", &query],
            )?;
            let wire: Value = toon_format::decode_default(&mcp.call_tool(
                "atlas_slice",
                &json!({"file": file, "symbol": "ADDRESS", "symbol_line": line}),
            )?)?;
            for response in [&slice, &wire["slice"]] {
                require_json_usize(response, &["start_line"], start)?;
                require_json_usize(response, &["end_line"], 5)?;
            }
        }

        fs::write(repo.join(file), source.replacen("CUSTOMER", "CLIENT", 1))?;
        run_packaged_cli_json(&executable, &repo, &database, &["watch", "--once"])?;
        let after = check_anchors(&mut mcp, "CLIENT")?;
        require(
            before[0] != after[0],
            "renamed COBOL record retained its old graph key",
        )?;
        require(
            before[1] == after[1],
            "unmodified COBOL record lost its stable graph key",
        )?;
        let retired = run_packaged_cli_json(
            &executable,
            &repo,
            &database,
            &[
                "symbols",
                "relations",
                "--file",
                file,
                "--symbol",
                "CITY",
                "--symbol-parent",
                "CUSTOMER::ADDRESS",
            ],
        );
        let Err(error) = retired else {
            return Err("retired COBOL parent remains selectable".into());
        };
        require(
            error
                .to_string()
                .contains("graph symbol anchor is not available"),
            "retired COBOL anchor returned an unrelated error",
        )?;
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || mcp.shutdown())
}

#[test]
fn cobol_copy_reference_retains_its_exact_owner_after_watch() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let file = "copy-user.cbl";
    let prefix = concat!(
        "       IDENTIFICATION DIVISION.\r\n",
        "       PROGRAM-ID. COPY-USER.\r\n",
        "       DATA DIVISION.\r\n",
        "       WORKING-STORAGE SECTION.\r\n",
    );
    let suffix = "       PROCEDURE DIVISION.\r\n           GOBACK.\r\n";
    let source = |file_name| format!("{prefix}       COPY \"{file_name}\".\r\n{suffix}");
    for book in ["customer.cpy", "replacement.cpy"] {
        fs::write(repo.join(book), "       01 CUSTOMER-ID PIC 9.\r\n")?;
    }
    let original = "customer.cpy";
    let replacement = "replacement.cpy";
    fs::write(repo.join(file), source(original))?;
    run_scan(&repo, &database)?;
    let executable = mcp_contract_executable();
    let cli = run_packaged_cli_json(
        &executable,
        &repo,
        &database,
        &[
            "symbols",
            "relations",
            "--file",
            file,
            "--symbol",
            "WORKING-STORAGE",
            "--relation",
            "depends-on",
            "--include-occurrences",
        ],
    )?;
    let check = |response: &Value, target: &str| -> Result<(), Box<dyn Error>> {
        let rows = &response["symbol_relations"]["rows"];
        require_json_array_len(rows, &[], 1)?;
        require_json_string(
            rows,
            &["0", "source", "entity", "selector", "symbol", "name"],
            "WORKING-STORAGE",
        )?;
        require_json_string(
            rows,
            &["0", "relation", "resolution", "status"],
            "unresolved",
        )?;
        require_json_string(rows, &["0", "relation", "resolution", "reference"], target)?;
        require_json_array_len(rows, &["0", "occurrences"], 1)?;
        require_json_usize(rows, &["0", "occurrences", "0", "span", "start_line"], 5)?;
        require_json_usize(rows, &["0", "occurrences", "0", "span", "start_column"], 12)?;
        require_json_usize(
            rows,
            &["0", "occurrences", "0", "span", "end_column"],
            12 + target.len() + 2,
        )?;
        Ok(())
    };
    check(&cli, original)?;
    let mut mcp = McpContractSession::spawn(&executable, &repo, &database)?;
    let result = (|| {
        let arguments = json!({
            "file": file, "symbol": "WORKING-STORAGE", "relation": "depends-on", "include_occurrences": true,
        });
        let old: Value =
            toon_format::decode_default(&mcp.call_tool("atlas_symbol_relations", &arguments)?)?;
        check(&old, original)?;
        fs::write(repo.join(file), source(replacement))?;
        run_packaged_cli_json(&executable, &repo, &database, &["watch", "--once"])?;
        let current: Value =
            toon_format::decode_default(&mcp.call_tool("atlas_symbol_relations", &arguments)?)?;
        check(&current, replacement)
    })();
    complete_mcp_test_after_shutdown(result, || mcp.shutdown())
}

#[test]
fn parenthesized_python_imports_resolve_and_converge_after_refresh() -> Result<(), Box<dyn Error>> {
    let require = |condition: bool, message: &str| -> Result<(), io::Error> {
        if condition {
            Ok(())
        } else {
            Err(io::Error::other(message))
        }
    };
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir_all(repo.join("example"))?;
    fs::write(repo.join("example/__init__.py"), "")?;
    fs::write(repo.join(".gitignore"), ".projectatlas/\n")?;
    fs::write(
        repo.join("example/token_contract.py"),
        "def validate_token():\n    return True\n\ndef persist_token():\n    return True\n",
    )?;
    fs::write(
        repo.join("example/redaction.py"),
        "def redact_token():\n    return '***'\n",
    )?;
    fs::write(
        repo.join("example/unicode_helper.py"),
        "def a\u{301}():\n    return True\n\ndef run():\n    return True\n",
    )?;
    let unicode_caller = "example/unicode_refresh.py";
    fs::write(
        repo.join(unicode_caller),
        "from example.unicode_helper import a\u{301}, run\n\ndef refresh_unicode():\n    return a\u{301}(), run()\n",
    )?;
    let caller = "example/token_refresh.py";
    let source = |imports: &str| {
        format!(
            "from example.token_contract import {imports}\nfrom example.redaction import redact_token\n\ndef refresh_token():\n    if check():\n        persist_token()\n    return redact_token()\n"
        )
    };
    fs::write(
        repo.join(caller),
        source("validate_token as check, persist_token"),
    )?;
    let db = temp.path().join("python-imports.db");
    run_scan(&repo, &db)?;
    Command::new(mcp_contract_executable())
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args([
            "purpose",
            "set",
            caller,
            "Refresh tokens using the local contract.",
        ])
        .assert()
        .success();
    let identity = AtlasStore::open_read_only(&db)?.project_instance_id()?;
    let purposes = authored_purpose_paths(&db)?;
    require(
        purposes.contains(caller),
        "Python authored purpose was not stored",
    )?;
    for (checkpoint, imports) in [
        ("single-line", "(validate_token as check, persist_token)"),
        (
            "multiline",
            "(\n    validate_token as check,\n    persist_token,\n)",
        ),
    ] {
        fs::write(repo.join(caller), source(imports))?;
        if checkpoint == "multiline" {
            fs::write(
                repo.join(unicode_caller),
                "from example.unicode_helper import (\n    a\u{301} as r\u{301},\n    run,\n)\n\ndef refresh_unicode():\n    return r\u{301}(), run()\n",
            )?;
        }
        run_watch_once_report(&repo, &db)?;
        for (query_file, expected_targets) in [
            (
                caller,
                BTreeSet::from([
                    "example/token_contract.py".to_owned(),
                    "example/redaction.py".to_owned(),
                ]),
            ),
            (
                unicode_caller,
                BTreeSet::from(["example/unicode_helper.py".to_owned()]),
            ),
        ] {
            let output = Command::new(mcp_contract_executable())
                .current_dir(&repo)
                .arg("--db")
                .arg(&db)
                .args([
                    "--format",
                    "json",
                    "symbols",
                    "relations",
                    "--view",
                    "detailed",
                    "--file",
                    query_file,
                    "--relation",
                    "imports",
                    "--direction",
                    "outbound",
                    "--limit",
                    "10",
                ])
                .output()?;
            require(
                output.status.success(),
                &String::from_utf8_lossy(&output.stderr),
            )?;
            let report: Value = serde_json::from_slice(&output.stdout)?;
            let rows = report["symbol_relations"]["rows"]
                .as_array()
                .ok_or_else(|| io::Error::other("Python import rows missing"))?;
            require(
                rows.len() == expected_targets.len(),
                "Python import count differs from the expected targets",
            )?;
            let mut targets = BTreeSet::new();
            for row in rows {
                require(
                    row["relation"]["resolution"]["status"] == "resolved",
                    "Python import remained unresolved",
                )?;
                let target = row["target"]["entity"]["selector"]["path"]
                    .as_str()
                    .ok_or_else(|| io::Error::other("resolved Python target missing"))?;
                targets.insert(target.to_owned());
            }
            require(
                targets == expected_targets,
                "Python imports resolved to wrong files",
            )?;
        }
        for (file, function) in [
            ("example/token_contract.py", "validate_token"),
            ("example/token_contract.py", "persist_token"),
            ("example/redaction.py", "redact_token"),
        ] {
            assert_summary_called_by(
                &repo,
                &db,
                file,
                function,
                "example/token_refresh.py::refresh_token",
            )?;
        }
        for function in ["a\u{301}", "run"] {
            assert_summary_called_by(
                &repo,
                &db,
                "example/unicode_helper.py",
                function,
                "example/unicode_refresh.py::refresh_unicode",
            )?;
        }
        assert_clean_scan_convergence(&repo, &db, temp.path(), checkpoint)?;
        let store = AtlasStore::open_read_only(&db)?;
        require(
            store.project_instance_id()? == identity,
            "Python refresh changed project identity",
        )?;
        require(
            authored_purpose_paths(&db)? == purposes,
            "Python refresh changed authored purposes",
        )?;
        let generation = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("Python publication missing"))?
            .generation;
        drop(store);
        run_watch_once_report(&repo, &db)?;
        require(
            AtlasStore::open_read_only(&db)?
                .index_publication()?
                .ok_or_else(|| io::Error::other("Python publication missing after no-op"))?
                .generation
                == generation,
            "Unchanged Python refresh created another publication",
        )?;
    }
    Ok(())
}

#[test]
fn ranked_files_and_next_include_bounded_reasons() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    fs::create_dir(repo.join(SRC_DIR_NAME))?;
    fs::create_dir(repo.join(TESTS_DIR_NAME))?;
    fs::write(
        repo.join(SRC_DIR_NAME).join(INSTALLER_RS_FILE_NAME),
        "pub fn install_runtime() { let _marker = \"hiddenNeedle\"; }\n",
    )?;
    fs::write(
        repo.join(TESTS_DIR_NAME).join(INSTALLER_RS_FILE_NAME),
        "#[test]\nfn installer_pair() {}\n",
    )?;
    let db = temp.path().join("projectatlas.db");

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .assert()
        .success();
    {
        let store = AtlasStore::open(&db)?;
        store.set_purpose(
            SRC_DIR_NAME,
            "Installer runtime source folder for navigation tests.",
            PurposeSource::Agent,
        )?;
        store.set_purpose(
            "src/installer.rs",
            "Installer runtime implementation for navigation tests.",
            PurposeSource::Agent,
        )?;
    }

    let raw_files = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args([
            "files",
            "installer runtime hiddenNeedle",
            "--include-content",
            "--limit",
            "2",
        ])
        .output()?;
    if !raw_files.status.success() {
        return Err(io::Error::other(format!(
            "json files command with reasons failed: {}",
            String::from_utf8_lossy(&raw_files.stderr)
        ))
        .into());
    }
    let files_json: Value = serde_json::from_slice(&raw_files.stdout)?;
    let file_entry = files_json
        .as_array()
        .and_then(|entries| {
            entries
                .iter()
                .find(|entry| entry["path"] == "src/installer.rs")
        })
        .ok_or_else(|| io::Error::other("reasoned installer file entry was missing"))?;
    require_json_string(
        file_entry,
        &["file_purpose"],
        "Installer runtime implementation for navigation tests.",
    )?;
    require_json_string(file_entry, &["purpose_source"], "agent")?;
    require_json_bool(file_entry, &["purpose_agent_reviewed"], true)?;
    require_json_contains(file_entry, &["reasons", "0"], "path matched")?;
    require_json_string(file_entry, &["next_call", "capability"], "summary")?;
    require_json_string(file_entry, &["next_call", "path"], "src/installer.rs")?;
    require_json_bool(file_entry, &["connections_truncated"], false)?;
    let file_reasons = json_at(file_entry, &["reasons"])?
        .as_array()
        .ok_or_else(|| io::Error::other("file reasons were not an array"))?;
    if file_reasons.len() > 6
        || !file_reasons.iter().any(|reason| {
            reason
                .as_str()
                .is_some_and(|text| text.contains("indexed text matched"))
        })
    {
        return Err(io::Error::other(format!(
            "file reasons did not stay bounded or include indexed text: {file_reasons:?}"
        ))
        .into());
    }

    let raw_next = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args(["next", "installer runtime hiddenNeedle", "--limit", "2"])
        .output()?;
    if !raw_next.status.success() {
        return Err(io::Error::other(format!(
            "json next command failed: {}",
            String::from_utf8_lossy(&raw_next.stderr)
        ))
        .into());
    }
    let next_json: Value = serde_json::from_slice(&raw_next.stdout)?;
    require_json_string(&next_json, &["query"], "installer runtime hiddenNeedle")?;
    require_json_string(&next_json, &["files", "0", "path"], "src/installer.rs")?;
    require_json_contains(&next_json, &["files", "0", "reasons", "0"], "path matched")?;
    require_json_string(
        &next_json,
        &["files", "0", "next_call", "capability"],
        "summary",
    )?;
    let suggestions = json_at(&next_json, &["suggestions"])?
        .as_array()
        .ok_or_else(|| io::Error::other("next suggestions were not an array"))?;
    if !suggestions.iter().any(|suggestion| {
        suggestion
            .as_str()
            .is_some_and(|text| text == "projectatlas summary src/installer.rs --limit 25")
    }) {
        return Err(io::Error::other(format!(
            "next suggestions did not include top-file summary command: {suggestions:?}"
        ))
        .into());
    }
    Ok(())
}

#[test]
fn cli_navigation_rows_propagate_nonempty_typed_graph_evidence() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir_all(repo.join(SRC_DIR_NAME))?;
    fs::create_dir_all(repo.join(TESTS_DIR_NAME))?;
    fs::write(
        repo.join("Cargo.toml"),
        "[package]\nname = \"adapter-navigation\"\nversion = \"0.1.0\"\n",
    )?;
    for path in [
        "src/navigation_owner.rs",
        "src/navigation_local.rs",
        "src/navigation_unresolved.rs",
        "tests/navigation_owner.rs",
    ] {
        fs::write(repo.join(path), "pub fn navigation_fixture() {}\n")?;
    }
    let db = temp.path().join("projectatlas.db");
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .assert()
        .success();
    publish_cli_navigation_graph(&db)?;

    let json_output = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args(["files", "navigation", "--limit", "10"])
        .output()?;
    if !json_output.status.success() {
        return Err(io::Error::other(format!(
            "graph-enriched JSON files failed: {}",
            String::from_utf8_lossy(&json_output.stderr)
        ))
        .into());
    }
    let files: Value = serde_json::from_slice(&json_output.stdout)?;
    let rows = files
        .as_array()
        .ok_or_else(|| io::Error::other("graph-enriched files payload is not an array"))?;
    let owner = rows
        .iter()
        .find(|row| row["path"] == "src/navigation_owner.rs")
        .ok_or_else(|| io::Error::other("graph-enriched owner row is missing"))?;
    require_json_bool(owner, &["connections_truncated"], true)?;
    require_json_string(owner, &["next_call", "capability"], "relations")?;
    let families = rows
        .iter()
        .flat_map(|row| {
            row["connection_counts"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|count| count["kind"].as_str())
        })
        .collect::<BTreeSet<_>>();
    if families
        != BTreeSet::from([
            "package",
            "import",
            "call",
            "reference",
            "test",
            "route",
            "config",
        ])
    {
        return Err(io::Error::other(format!(
            "CLI graph families were not propagated: {families:?}"
        ))
        .into());
    }
    let target_kinds = rows
        .iter()
        .flat_map(|row| {
            row["connections"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|connection| connection["target"]["kind"].as_str())
        })
        .collect::<BTreeSet<_>>();
    for expected in ["local", "package", "external", "unresolved"] {
        if !target_kinds.contains(expected) {
            return Err(io::Error::other(format!(
                "CLI graph targets omitted {expected}: {target_kinds:?}"
            ))
            .into());
        }
    }

    let toon = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["files", "navigation", "--limit", "10"])
        .output()?;
    if !toon.status.success() {
        return Err(io::Error::other(format!(
            "graph-enriched TOON files failed: {}",
            String::from_utf8_lossy(&toon.stderr)
        ))
        .into());
    }
    let toon = String::from_utf8(toon.stdout)?;
    for expected in [
        "connection_counts",
        "connections",
        "connections_truncated: true",
        "capability: relations",
    ] {
        if !toon.contains(expected) {
            return Err(io::Error::other(format!(
                "TOON graph evidence omitted {expected:?}: {toon}"
            ))
            .into());
        }
    }

    let summary_output = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args(["summary", "src/navigation_owner.rs", "--limit", "10"])
        .output()?;
    if !summary_output.status.success() {
        return Err(io::Error::other(format!(
            "coverage-enriched summary failed: {}",
            String::from_utf8_lossy(&summary_output.stderr)
        ))
        .into());
    }
    let summary: Value = serde_json::from_slice(&summary_output.stdout)?;
    require_json_bool(&summary, &["coverage", "available"], true)?;
    require_json_string(&summary, &["coverage", "trust"], "partial")?;
    require_json_string(&summary, &["coverage", "next_call", "capability"], "health")?;

    let coverage_output = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args([
            "health-check",
            "--coverage",
            "--relation",
            "calls",
            "--coverage-state",
            "failed",
            "--reason",
            "parser failed",
            "--limit",
            "1",
        ])
        .output()?;
    if !coverage_output.status.success() {
        return Err(io::Error::other(format!(
            "filtered JSON coverage failed: {}",
            String::from_utf8_lossy(&coverage_output.stderr)
        ))
        .into());
    }
    let coverage: Value = serde_json::from_slice(&coverage_output.stdout)?;
    require_json_usize(&coverage, &["returned"], 1)?;
    require_json_string(&coverage, &["total", "state"], "exact")?;
    require_json_string(&coverage, &["rows", "0", "state"], "failed")?;
    require_json_string(
        &coverage,
        &["rows", "0", "next_call", "capability"],
        "health",
    )?;
    require_json_usize(&coverage, &["output_bytes"], coverage_output.stdout.len())?;

    let parsed_coverage = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args([
            "health-check",
            "--coverage",
            "--path-prefix",
            "src/navigation_owner.rs",
            "--parser",
            "tree-sitter",
            "--provider",
            "tree-sitter",
            "--coverage-state",
            "partial",
            "--limit",
            "1",
        ])
        .output()?;
    if !parsed_coverage.status.success() {
        return Err(io::Error::other(format!(
            "filtered TOON coverage failed: {}",
            String::from_utf8_lossy(&parsed_coverage.stderr)
        ))
        .into());
    }
    let parsed_coverage = String::from_utf8(parsed_coverage.stdout)?;
    for expected in [
        "coverage:",
        "returned: 1",
        "state: partial",
        "parser: \"tree-sitter\"",
        "provider: \"tree-sitter\"",
        "capability: summary",
        "output_bytes:",
    ] {
        if !parsed_coverage.contains(expected) {
            return Err(io::Error::other(format!(
                "TOON coverage omitted {expected:?}: {parsed_coverage}"
            ))
            .into());
        }
    }
    let toon_output_bytes = parsed_coverage
        .lines()
        .find_map(|line| line.trim().strip_prefix("output_bytes: "))
        .ok_or_else(|| io::Error::other("TOON coverage omitted numeric output_bytes"))?
        .parse::<usize>()?;
    if toon_output_bytes != parsed_coverage.len() {
        return Err(io::Error::other(format!(
            "TOON coverage output_bytes mismatch: expected {}, got {toon_output_bytes}",
            parsed_coverage.len()
        ))
        .into());
    }
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["health-check", "--coverage", "--coverage-state", "unknown"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("invalid coverage state"));
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["health-check", "--parser", "tree-sitter"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--coverage"));
    Ok(())
}

fn publish_cli_navigation_graph(db: &Path) -> Result<(), Box<dyn Error>> {
    let mut store = AtlasStore::open(db)?;
    let project = store
        .project_instance_id()?
        .ok_or_else(|| io::Error::other("CLI navigation project identity is missing"))?;
    let current_publication = store
        .index_publication()?
        .ok_or_else(|| io::Error::other("CLI navigation publication is missing"))?;
    let fingerprint = current_publication
        .contract_fingerprint
        .clone()
        .ok_or_else(|| io::Error::other("CLI navigation fingerprint is missing"))?;
    let generation = current_publication
        .generation
        .checked_next()
        .ok_or_else(|| io::Error::other("CLI navigation generation overflow"))?;
    let file_entity = |path: &str| {
        GraphEntity::new(
            project,
            EntitySelector::File {
                path: RepositoryFilePath::new(Path::new(path))?,
            },
            generation,
        )
    };
    let owner = file_entity("src/navigation_owner.rs")?;
    let local = file_entity("src/navigation_local.rs")?;
    let unresolved = file_entity("src/navigation_unresolved.rs")?;
    let test = file_entity("tests/navigation_owner.rs")?;
    let package = GraphEntity::new(
        project,
        EntitySelector::Package {
            package: PackageSelector {
                manager: GraphIdentityText::new("cargo")?,
                name: GraphIdentityText::new("adapter-navigation")?,
                manifest: RepositoryFilePath::new(Path::new("Cargo.toml"))?,
            },
        },
        generation,
    )?;
    let external = GraphEntity::new(
        project,
        EntitySelector::External {
            external: ExternalSelector {
                system: GraphIdentityText::new("crates.io")?,
                identity: GraphIdentityText::new("serde@1")?,
            },
        },
        generation,
    )?;
    let resolved = |source: &GraphEntity, kind, target: &GraphEntity| {
        Ok::<_, Box<dyn Error>>(LogicalRelation::new(
            source,
            kind,
            RelationResolution::resolved(target)?,
            ConfidenceClass::Exact,
            Completeness::Complete,
            generation,
        )?)
    };
    let unresolved_relation = |source: &GraphEntity, kind, reference: &str| {
        Ok::<_, Box<dyn Error>>(LogicalRelation::new(
            source,
            kind,
            RelationResolution::Unresolved {
                reference: GraphIdentityText::new(reference)?,
            },
            ConfidenceClass::High,
            Completeness::Partial,
            generation,
        )?)
    };
    let relations = vec![
        resolved(
            &owner,
            GraphRelationKind::Legacy(RelationKind::DependsOn),
            &package,
        )?,
        LogicalRelation::new(
            &owner,
            GraphRelationKind::Legacy(RelationKind::Imports),
            RelationResolution::external(&external)?,
            ConfidenceClass::Exact,
            Completeness::Complete,
            generation,
        )?,
        resolved(
            &owner,
            GraphRelationKind::Legacy(RelationKind::Calls),
            &local,
        )?,
        unresolved_relation(
            &unresolved,
            GraphRelationKind::Extended(ExtendedRelationKind::References),
            "navigation-reference",
        )?,
        resolved(
            &test,
            GraphRelationKind::Extended(ExtendedRelationKind::Tests),
            &owner,
        )?,
        resolved(
            &owner,
            GraphRelationKind::Extended(ExtendedRelationKind::RoutesTo),
            &local,
        )?,
        unresolved_relation(
            &owner,
            GraphRelationKind::Extended(ExtendedRelationKind::Configures),
            "NAVIGATION_MODE",
        )?,
    ];
    let coverage = vec![
        CoverageRecord::new(
            CoverageScope::Path {
                path: RepositoryNodePath::new(Path::new("src/navigation_owner.rs"))?,
            },
            None,
            CoverageState::Partial,
            4,
            1,
            generation,
            Some(GraphIdentityText::new("one fallback fact omitted")?),
            Some(GraphLimitKind::Rows),
        )?,
        CoverageRecord::new(
            CoverageScope::Project,
            Some(GraphRelationKind::Legacy(RelationKind::Calls)),
            CoverageState::Failed,
            0,
            1,
            generation,
            Some(GraphIdentityText::new("parser failed")?),
            None,
        )?,
    ];
    let nodes = store
        .load_nodes()?
        .into_iter()
        .map(|node| node.node)
        .collect::<Vec<_>>();
    {
        let mut publication = store.begin_index_publication(&fingerprint)?;
        publication.begin_scan_replacement()?;
        publication.upsert_scan_node_batch(&nodes)?;
        publication.finish_scan_replacement()?;
        publication.replace_repository_graph(
            project,
            &[owner, local, unresolved, test, package, external],
            &relations,
            &[],
            &coverage,
        )?;
        publication.complete()?;
    }
    store.set_purpose(
        SRC_DIR_NAME,
        "Navigation graph folder",
        PurposeSource::Agent,
    )?;
    store.set_purpose(
        "src/navigation_owner.rs",
        "Navigation graph owner",
        PurposeSource::Agent,
    )?;
    store.set_purpose(
        "src/navigation_unresolved.rs",
        "Navigation unresolved graph owner",
        PurposeSource::Agent,
    )?;
    Ok(())
}

#[test]
fn document_target_prefixes_preserve_cli_mcp_and_operator_roots() -> Result<(), Box<dyn Error>> {
    /// Exercise native directory links; unsupported Windows privilege uses a junction.
    fn directory_link(target: &Path, link: &Path) -> io::Result<()> {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link)
        }
        #[cfg(windows)]
        {
            match std::os::windows::fs::symlink_dir(target, link) {
                Ok(()) => Ok(()),
                Err(source) if source.raw_os_error() == Some(1314) => {
                    let output = StdCommand::new("cmd")
                        .args(["/d", "/c", "mklink", "/J"])
                        .arg(link)
                        .arg(target)
                        .output()?;
                    if output.status.success() {
                        Ok(())
                    } else {
                        Err(io::Error::other(format!(
                            "document fixture junction failed: {}",
                            String::from_utf8_lossy(&output.stderr)
                        )))
                    }
                }
                Err(source) => Err(source),
            }
        }
    }
    /// Compare the existing closed document reasons without losing raw references.
    fn check_rows(response: &Value) -> Result<(), Box<dyn Error>> {
        let rows = response
            .pointer("/symbol_relations/rows")
            .and_then(Value::as_array)
            .ok_or_else(|| io::Error::other("document prefix relation rows missing"))?;
        let mut reasons = BTreeMap::<&str, usize>::new();
        for row in rows {
            let reason = row
                .get("document_unresolved_reason")
                .and_then(Value::as_str);
            let status = row
                .pointer("/relation/resolution/status")
                .and_then(Value::as_str);
            if reason.is_some() {
                if status != Some("unresolved") {
                    return Err(io::Error::other(format!(
                        "document refusal retained an exact target: {row:?}"
                    ))
                    .into());
                }
            } else if status != Some("resolved")
                || row
                    .pointer("/target/entity/selector/path")
                    .and_then(Value::as_str)
                    != Some("real/target.md")
            {
                return Err(io::Error::other(format!(
                    "ordinary document target lost its exact identity: {row:?}"
                ))
                .into());
            }
            *reasons.entry(reason.unwrap_or("resolved")).or_default() += 1;
        }
        let expected = BTreeMap::from([
            ("outside_root", 3),
            ("ignored", 1),
            ("missing", 1),
            ("unsupported", 1),
            ("resolved", 1),
        ]);
        if reasons != expected {
            return Err(io::Error::other(format!(
                "document prefix outcomes differ: {reasons:?}; rows={rows:?}"
            ))
            .into());
        }
        Ok(())
    }
    const GUIDE: &str = "guide.md";
    const IGNORE: &str = ".ignore";
    const TARGET: &str = "target.md";
    let temp = tempfile::tempdir()?;
    let root = temp.path().join(TEST_REPO_DIR);
    let real = root.join("real");
    let outside = temp.path().join("other");
    let selected = temp.path().join("selected");
    fs::create_dir_all(&real)?;
    fs::create_dir_all(&outside)?;
    fs::write(root.join(".gitignore"), ".projectatlas/\n")?;
    fs::write(root.join(IGNORE), "ignored.md\n")?;
    fs::write(root.join("ignored.md"), "# Ignored\n")?;
    fs::write(real.join(TARGET), "# Admitted\n")?;
    fs::write(outside.join(IGNORE), "target.md\n")?;
    fs::write(outside.join(TARGET), "# Outside sentinel\n")?;
    directory_link(&outside, &root.join("link"))?;
    directory_link(&real, &outside.join("back"))?;
    directory_link(&real, &root.join("alias"))?;
    directory_link(&root, &selected)?;
    fs::write(
        root.join(GUIDE),
        concat!(
            "# Guide\n\n",
            "[outside](link/target.md)\n",
            "[outside missing](link/missing.md)\n",
            "[leave and return](link/back/target.md)\n",
            "[ordinary](real/target.md)\n",
            "[ignored](ignored.md)\n",
            "[missing](missing.md)\n",
            "[inside alias](alias/target.md)\n",
        ),
    )?;
    let database = root.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let executable = mcp_contract_executable();
    run_packaged_cli_json(&executable, &root, &database, &["init"])?;
    let identity = AtlasStore::open_read_only(&database)?.project_instance_id()?;
    let before = AtlasStore::open_read_only(&database)?.index_publication()?;
    let mut session = McpContractSession::spawn(&executable, &root, &database)?;
    let result = (|| -> Result<(), Box<dyn Error>> {
        for changed in [false, true] {
            if changed {
                fs::write(outside.join(IGNORE), "other.md\n")?;
                let noop =
                    run_packaged_cli_json(&executable, &root, &database, &["watch", "--once"])?;
                require_json_usize(&noop, &["last_symbols", "parsed"], 0)?;
            }
            for selected_root in [&root, &selected] {
                let selected_database = selected_root.join(ATLAS_DIR_NAME).join("projectatlas.db");
                let cli = run_packaged_cli_json(
                    &executable,
                    selected_root,
                    &selected_database,
                    &[
                        "symbols",
                        "relations",
                        "--view",
                        "detailed",
                        "--file",
                        GUIDE,
                        "--relation",
                        "documents",
                        "--output-bytes",
                        "262144",
                        "--limit",
                        "20",
                    ],
                )?;
                check_rows(&cli)?;
                let text = session.call_tool(
                    "atlas_symbol_relations",
                    &json!({
                        "project_path": selected_root, "view": "detailed", "file": GUIDE,
                        "relation": "documents", "limit": 20, "output_bytes": 262_144,
                    }),
                )?;
                let mcp: Value = toon_format::decode_default(&text)?;
                check_rows(&mcp)?;
            }
            if AtlasStore::open_read_only(&database)?.project_instance_id()? != identity
                || AtlasStore::open_read_only(&database)?.index_publication()? != before
            {
                return Err(io::Error::other(
                    "document queries or outside policy edit changed project state",
                )
                .into());
            }
        }
        if fs::read_to_string(outside.join(TARGET))? != "# Outside sentinel\n" {
            return Err(io::Error::other("outside document sentinel changed").into());
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || session.shutdown())
}

/// Exercise the shipped directional recipe with actual specification and source bytes.
fn verify_specification_links(root: &Path) -> Result<(), Box<dyn Error>> {
    const SOURCE: &str = "crates/projectatlas-service/src/relations.rs";
    const GRAPH: &str = "openspec/changes/connect-classified-documentation-graph/specs/documentation-graph-relations/spec.md";
    const FILES: &str = "openspec/changes/restore-document-file-traversal/specs/document-file-graph-coverage/spec.md";
    const ORIGINAL: &str = "Compose bounded relation pages";
    const UPDATED: &str = "Hydrate exact relation endpoints and approved purposes";
    let executable = mcp_contract_executable();
    let database = root.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let fixtures = [
        (
            SOURCE,
            include_str!("../../projectatlas-service/src/relations.rs"),
            ORIGINAL,
        ),
        (
            GRAPH,
            include_str!(
                "../../../openspec/changes/connect-classified-documentation-graph/specs/documentation-graph-relations/spec.md"
            ),
            "Define canonical documentation facts",
        ),
        (
            FILES,
            include_str!(
                "../../../openspec/changes/restore-document-file-traversal/specs/document-file-graph-coverage/spec.md"
            ),
            "Specify file-first navigation",
        ),
    ];
    for (path, content, _) in fixtures {
        let destination = root.join(path);
        fs::create_dir_all(
            destination
                .parent()
                .ok_or_else(|| io::Error::other("missing fixture parent"))?,
        )?;
        fs::write(destination, content)?;
    }
    let cli = |args: &[&str]| run_packaged_cli_json(&executable, root, &database, args);
    cli(&["init"])?;
    for (path, _, purpose) in fixtures {
        cli(&["purpose", "set", path, purpose])?;
    }
    let args = [
        "symbols",
        "relations",
        "--view",
        "detailed",
        "--file",
        SOURCE,
        "--direction",
        "inbound",
        "--relation",
        "documents",
        "--content-selection",
        "both",
        "--include-occurrences",
        "--limit",
        "1",
    ];
    let first = cli(&args)?;
    let first = &first["symbol_relations"];
    require_json_string(first, &["anchor", "purpose", "purpose"], ORIGINAL)?;
    let cursor = json_string_at(first, &["continuation"])?;
    cli(&["purpose", "set", SOURCE, UPDATED])?;
    let rejected = StdCommand::new(&executable)
        .current_dir(root)
        .args(args)
        .args(["--cursor", cursor])
        .output()?;
    if rejected.status.success()
        || !String::from_utf8_lossy(&rejected.stderr).contains("authored-purpose revision")
    {
        return Err(
            io::Error::other("stale specification cursor was not explicitly rejected").into(),
        );
    }
    let mut session = McpContractSession::spawn(&executable, root, &database)?;
    let result = (|| -> Result<(), Box<dyn Error>> {
        // Compare exactly the requested bounded page, without relying on a
        // particular project-specific call ordering or adapter byte overhead.
        let mut query = |file: &str,
                         direction: &str,
                         documents: bool|
         -> Result<Value, Box<dyn Error>> {
            let selection = if documents { "both" } else { "source" };
            let limit = if documents { 10 } else { 1 };
            let limit_text = limit.to_string();
            let mut request = json!({
                "project_path":root,"view":"detailed","file":file,"direction":direction,
                "content_selection":selection,"limit":limit,"output_bytes":131_072
            });
            let mut args = vec![
                "symbols",
                "relations",
                "--view",
                "detailed",
                "--file",
                file,
                "--direction",
                direction,
                "--content-selection",
                selection,
                "--limit",
                &limit_text,
                "--output-bytes",
                "131072",
            ];
            if documents {
                request["relation"] = json!("documents");
                request["include_occurrences"] = json!(true);
                args.extend(["--relation", "documents", "--include-occurrences"]);
            } else {
                request["resolution"] = json!("resolved");
                request["relation"] = json!("calls");
                request["edge_limit"] = json!(128);
                args.extend([
                    "--resolution",
                    "resolved",
                    "--relation",
                    "calls",
                    "--edge-limit",
                    "128",
                ]);
            }
            let response = cli(&args)?;
            let page = &response["symbol_relations"];
            let toon = StdCommand::new(&executable)
                .current_dir(root)
                .args(["--format", "toon"])
                .args(&args)
                .output()?;
            if !toon.status.success() {
                return Err(
                    io::Error::other(String::from_utf8_lossy(&toon.stderr).into_owned()).into(),
                );
            }
            let decoded: Value = toon_format::decode_default(std::str::from_utf8(&toon.stdout)?)?;
            let mcp: Value = toon_format::decode_default(
                &session.call_tool("atlas_symbol_relations", &request)?,
            )?;
            for observed in [&decoded, &mcp] {
                for field in [
                    "generation",
                    "authored_purpose_revision",
                    "rows",
                    "truncated",
                ] {
                    if !json_values_equivalent(&page[field], &observed["symbol_relations"][field]) {
                        return Err(io::Error::other(format!(
                            "specification adapter drift in {direction} {file} {field}"
                        ))
                        .into());
                    }
                }
            }
            Ok(response)
        };
        let dependencies = query(SOURCE, "outbound", false)?;
        let dependency = &dependencies["symbol_relations"]["rows"][0];
        require_json_string(dependency, &["relation", "kind", "value"], "calls")?;
        require_json_string(
            dependency,
            &["relation", "resolution", "status"],
            "resolved",
        )?;
        require_json_string(
            dependency,
            &["target", "entity", "selector", "symbol", "file"],
            SOURCE,
        )?;
        let inbound = query(SOURCE, "inbound", true)?;
        let page = &inbound["symbol_relations"];
        require_json_usize(page, &["returned"], 2)?;
        require_json_bool(page, &["truncated"], false)?;
        if first["generation"] != page["generation"]
            || first["authored_purpose_revision"] == page["authored_purpose_revision"]
            || dependencies["symbol_relations"]["generation"] != page["generation"]
            || dependencies["symbol_relations"]["authored_purpose_revision"]
                != page["authored_purpose_revision"]
        {
            return Err(
                io::Error::other("specification recipe mixed graph or purpose revisions").into(),
            );
        }
        for (path, content, purpose) in &fixtures[1..] {
            let row = page["rows"]
                .as_array()
                .and_then(|rows| {
                    rows.iter()
                        .find(|r| r["source"]["entity"]["selector"]["path"] == *path)
                })
                .ok_or_else(|| io::Error::other(format!("missing inbound specification {path}")))?;
            require_json_string(row, &["inbound_view"], "documented_by")?;
            for (endpoint, owner, text) in
                [("source", *path, *purpose), ("target", SOURCE, UPDATED)]
            {
                require_json_string(row, &[endpoint, "purpose", "path"], owner)?;
                require_json_string(row, &[endpoint, "purpose", "purpose"], text)?;
                require_json_string(row, &[endpoint, "purpose", "state"], "approved")?;
                require_json_string(row, &[endpoint, "purpose", "source"], "agent")?;
            }
            let outbound = query(path, "outbound", true)?;
            let reverse = outbound["symbol_relations"]["rows"]
                .as_array()
                .and_then(|rows| {
                    rows.iter()
                        .find(|r| r["target"]["entity"]["selector"]["path"] == SOURCE)
                })
                .ok_or_else(|| io::Error::other(format!("missing outbound link from {path}")))?;
            let link = format!("[relation service](../../../../../{SOURCE})");
            let (line, column) = content
                .lines()
                .enumerate()
                .find_map(|(i, text)| text.find(&link).map(|pos| (i + 1, pos)))
                .ok_or_else(|| io::Error::other(format!("missing authored link in {path}")))?;
            require_json_string(row, &["occurrences", "0", "file"], path)?;
            let span = &row["occurrences"][0]["span"];
            require_json_usize(span, &["start_line"], line)?;
            require_json_usize(span, &["end_line"], line)?;
            require_json_usize(span, &["start_column"], column)?;
            require_json_usize(span, &["end_column"], column + link.len())?;
            if row["relation"] != reverse["relation"]
                || row["occurrences"] != reverse["occurrences"]
            {
                return Err(io::Error::other(
                    "canonical specification evidence differs by direction",
                )
                .into());
            }
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || session.shutdown())
}

#[test]
fn classified_document_navigation_agrees_across_cli_and_mcp() -> Result<(), Box<dyn Error>> {
    #[cfg(target_os = "macos")]
    let temp = tempfile::tempdir_in("/var/tmp")?;
    #[cfg(not(target_os = "macos"))]
    let temp = tempfile::tempdir()?;
    verify_specification_links(&temp.path().join("trace"))?;
    let repo = temp.path().join("classified-document-navigation");
    fs::create_dir_all(repo.join("docs"))?;
    fs::create_dir_all(repo.join(SRC_DIR_NAME))?;
    fs::write(
        repo.join(GUIDE_MD_PATH),
        "# Guide\n\nSee [the invalid source](<../src/missing.rs\u{1}>).\nSee [the current source](../src/lib.rs).\n",
    )?;
    fs::write(
        repo.join("docs/empty.md"),
        "# Notes\n\nThis document deliberately contains no repository reference.\n",
    )?;
    fs::write(
        repo.join("docs/missing.md"),
        "# Missing\n\nSee [the absent source](../src/missing.rs).\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME).join(LIB_RS_FILE_NAME),
        "pub fn api() {}\n",
    )?;
    let outside = temp.path().join("outside-documents");
    fs::create_dir_all(&outside)?;
    let sentinel = outside.join("sentinel.md");
    let sentinel_contents = "# External sentinel\n\nMust not be indexed or changed.\n";
    fs::write(&sentinel, sentinel_contents)?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(&sentinel, repo.join("docs/linked.md"))?;

    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    run_scan(&repo, &database)?;
    let canonical_repo = repo.canonicalize()?;
    let canonical_database = database.canonicalize()?;
    #[cfg(target_os = "macos")]
    if !repo.starts_with("/var/tmp") || !canonical_repo.starts_with("/private/var/tmp") {
        return Err(io::Error::other("macOS fixture did not exercise the real /var alias").into());
    }
    let canonical_root = projectatlas_core::normalize_native_path_display(&canonical_repo);
    let mut project_instance_id: Option<String> = None;
    for root in [&repo, &canonical_repo] {
        let routed_database = root.join(ATLAS_DIR_NAME).join("projectatlas.db");
        if routed_database.canonicalize()? != canonical_database {
            return Err(io::Error::other("root alias selected a second database").into());
        }
        let root_output = Command::new(mcp_contract_executable())
            .current_dir(root)
            .args(["--format", "json", "--db"])
            .arg(&routed_database)
            .args(["root", "show"])
            .output()?;
        if !root_output.status.success() {
            return Err(io::Error::other(format!(
                "root alias failed: {}",
                String::from_utf8_lossy(&root_output.stderr)
            ))
            .into());
        }
        let root_json: Value = serde_json::from_slice(&root_output.stdout)?;
        require_json_bool(&root_json, &["verified"], true)?;
        require_json_string(&root_json, &["root"], &canonical_root)?;
        let identity = root_json["project_instance_id"]
            .as_str()
            .filter(|value| !value.is_empty())
            .ok_or_else(|| io::Error::other("root alias omitted project identity"))?;
        if let Some(expected) = &project_instance_id {
            require_json_string(&root_json, &["project_instance_id"], expected)?;
        } else {
            project_instance_id = Some(identity.to_owned());
        }
        let files_output = Command::new(mcp_contract_executable())
            .current_dir(root)
            .args(["--format", "json", "--db"])
            .arg(&routed_database)
            .args([
                "files",
                "--file-pattern",
                "docs/*",
                "--content-selection",
                "documentation",
                "--limit",
                "10",
            ])
            .output()?;
        if !files_output.status.success() {
            return Err(io::Error::other(format!(
                "document alias navigation failed: {}",
                String::from_utf8_lossy(&files_output.stderr)
            ))
            .into());
        }
        let files: Value = serde_json::from_slice(&files_output.stdout)?;
        let rows = files
            .as_array()
            .ok_or_else(|| io::Error::other("CLI files omitted rows"))?;
        let mut paths: Vec<_> = rows.iter().filter_map(|row| row["path"].as_str()).collect();
        paths.sort_unstable();
        if paths != ["docs/empty.md", "docs/guide.md", "docs/missing.md"] {
            return Err(io::Error::other(format!(
                "CLI document selection followed a symlink or lost documents: {files}"
            ))
            .into());
        }
    }

    let symbols_output = Command::new(mcp_contract_executable())
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&database)
        .args([
            "symbols",
            "list",
            "--file",
            "docs/guide.md",
            "--content-selection",
            "documentation",
            "--limit",
            "10",
        ])
        .output()?;
    if !symbols_output.status.success() {
        return Err(io::Error::other(format!(
            "classified CLI symbols failed: {}",
            String::from_utf8_lossy(&symbols_output.stderr)
        ))
        .into());
    }
    let symbols: Value = serde_json::from_slice(&symbols_output.stdout)?;
    require_json_string(&symbols, &["0", "classification"], "documentation")?;
    require_json_string(&symbols, &["0", "kind"], "heading")?;
    require_json_string(&symbols, &["0", "name"], "Guide")?;
    require_json_usize(&symbols, &["0", "source_selector", "byte_start"], 0)?;
    require_json_usize(&symbols, &["0", "source_selector", "byte_end"], 7)?;
    let symbols_toon_output = Command::new(mcp_contract_executable())
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .arg("--format")
        .arg("toon")
        .arg("--db")
        .arg(&database)
        .args([
            "symbols",
            "list",
            "--file",
            "docs/guide.md",
            "--content-selection",
            "documentation",
            "--limit",
            "10",
        ])
        .output()?;
    if !symbols_toon_output.status.success() {
        return Err(io::Error::other(format!(
            "classified CLI TOON symbols failed: {}",
            String::from_utf8_lossy(&symbols_toon_output.stderr)
        ))
        .into());
    }
    let symbols_toon: Value =
        toon_format::decode_default(&String::from_utf8(symbols_toon_output.stdout)?)?;
    require_json_string(
        &symbols_toon,
        &["symbols", "0", "classification"],
        "documentation",
    )?;
    require_json_usize(
        &symbols_toon,
        &["symbols", "0", "source_selector", "byte_end"],
        7,
    )?;

    let relation_arguments = [
        "symbols",
        "relations",
        "--view",
        "detailed",
        "--file",
        "docs/guide.md",
        "--direction",
        "outbound",
        "--relation",
        "documents",
        "--content-selection",
        "documentation",
        "--limit",
        "10",
    ];
    let relations_output = Command::new(mcp_contract_executable())
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&database)
        .args(relation_arguments)
        .output()?;
    if !relations_output.status.success() {
        return Err(io::Error::other(format!(
            "classified CLI relation failed: {}",
            String::from_utf8_lossy(&relations_output.stderr)
        ))
        .into());
    }
    let cli_relation: Value = serde_json::from_slice(&relations_output.stdout)?;
    require_json_string(
        &cli_relation,
        &["symbol_relations", "content_selection"],
        "documentation",
    )?;
    require_json_string(
        &cli_relation,
        &["symbol_relations", "rows", "0", "relation", "kind", "scope"],
        "extended",
    )?;
    require_json_string(
        &cli_relation,
        &["symbol_relations", "rows", "0", "relation", "kind", "value"],
        "documents",
    )?;
    require_json_string(
        &cli_relation,
        &["symbol_relations", "rows", "0", "source", "classification"],
        "documentation",
    )?;
    require_json_string(
        &cli_relation,
        &["symbol_relations", "rows", "0", "target", "classification"],
        "source",
    )?;
    require_json_string(
        &cli_relation,
        &["symbol_relations", "rows", "0", "next_call", "capability"],
        "summary",
    )?;
    require_json_string(
        &cli_relation,
        &["symbol_relations", "anchor", "entity", "selector", "kind"],
        "file",
    )?;
    require_json_string(
        &cli_relation,
        &["symbol_relations", "anchor", "entity", "selector", "path"],
        "docs/guide.md",
    )?;
    require_json_string(
        &cli_relation,
        &[
            "symbol_relations",
            "rows",
            "0",
            "next_call",
            "content_selection",
        ],
        "source",
    )?;
    let cli_document_coverage =
        json_at(&cli_relation, &["symbol_relations", "anchor", "coverage"])?
            .as_array()
            .and_then(|coverage| {
                coverage.iter().find(|row| {
                    row.pointer("/relation/value").and_then(Value::as_str) == Some("documents")
                })
            })
            .ok_or_else(|| io::Error::other("CLI guide document coverage row missing"))?;
    require_json_string(cli_document_coverage, &["state"], "complete")?;
    require_json_usize(cli_document_coverage, &["covered"], 1)?;
    require_json_usize(cli_document_coverage, &["omitted"], 0)?;

    let inbound_output = Command::new(mcp_contract_executable())
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&database)
        .args([
            "symbols",
            "relations",
            "--view",
            "detailed",
            "--file",
            "src/lib.rs",
            "--direction",
            "inbound",
            "--relation",
            "documents",
            "--content-selection",
            "source",
            "--limit",
            "10",
        ])
        .output()?;
    if !inbound_output.status.success() {
        return Err(io::Error::other(format!(
            "classified CLI inbound relation failed: {}",
            String::from_utf8_lossy(&inbound_output.stderr)
        ))
        .into());
    }
    let cli_inbound: Value = serde_json::from_slice(&inbound_output.stdout)?;
    require_json_usize(&cli_inbound, &["symbol_relations", "returned"], 1)?;
    require_json_string(
        &cli_inbound,
        &["symbol_relations", "rows", "0", "inbound_view"],
        "documented_by",
    )?;
    require_json_string(
        &cli_inbound,
        &["symbol_relations", "rows", "0", "relation", "kind", "value"],
        "documents",
    )?;
    require_json_string(
        &cli_inbound,
        &[
            "symbol_relations",
            "rows",
            "0",
            "source",
            "entity",
            "selector",
            "path",
        ],
        "docs/guide.md",
    )?;
    require_json_string(
        &cli_inbound,
        &["symbol_relations", "rows", "0", "source", "classification"],
        "documentation",
    )?;
    require_json_string(
        &cli_inbound,
        &[
            "symbol_relations",
            "rows",
            "0",
            "next_call",
            "content_selection",
        ],
        "documentation",
    )?;

    let no_candidate_output = Command::new(mcp_contract_executable())
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&database)
        .args([
            "symbols",
            "relations",
            "--view",
            "detailed",
            "--file",
            "docs/empty.md",
            "--direction",
            "outbound",
            "--relation",
            "documents",
            "--content-selection",
            "documentation",
            "--limit",
            "10",
        ])
        .output()?;
    if !no_candidate_output.status.success() {
        return Err(io::Error::other(format!(
            "no-candidate CLI relation failed: {}",
            String::from_utf8_lossy(&no_candidate_output.stderr)
        ))
        .into());
    }
    let no_candidate_relation: Value = serde_json::from_slice(&no_candidate_output.stdout)?;
    require_json_usize(&no_candidate_relation, &["symbol_relations", "returned"], 0)?;
    require_json_string(
        &no_candidate_relation,
        &["symbol_relations", "total", "state"],
        "exact",
    )?;
    require_json_usize(
        &no_candidate_relation,
        &["symbol_relations", "total", "value"],
        0,
    )?;
    let cli_document_coverage = json_at(
        &no_candidate_relation,
        &["symbol_relations", "anchor", "coverage"],
    )?
    .as_array()
    .and_then(|coverage| {
        coverage
            .iter()
            .find(|row| row.pointer("/relation/value").and_then(Value::as_str) == Some("documents"))
    })
    .ok_or_else(|| io::Error::other("CLI document coverage row missing"))?;
    require_json_string(cli_document_coverage, &["state"], "no_candidates")?;

    let unresolved_output = Command::new(mcp_contract_executable())
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&database)
        .args([
            "symbols",
            "relations",
            "--view",
            "detailed",
            "--file",
            "docs/missing.md",
            "--direction",
            "outbound",
            "--relation",
            "documents",
            "--resolution",
            "unresolved",
            "--content-selection",
            "documentation",
            "--limit",
            "10",
        ])
        .output()?;
    if !unresolved_output.status.success() {
        return Err(io::Error::other(format!(
            "unresolved CLI relation failed: {}",
            String::from_utf8_lossy(&unresolved_output.stderr)
        ))
        .into());
    }
    let unresolved_relation: Value = serde_json::from_slice(&unresolved_output.stdout)?;
    require_json_usize(&unresolved_relation, &["symbol_relations", "returned"], 1)?;
    require_json_string(
        &unresolved_relation,
        &[
            "symbol_relations",
            "rows",
            "0",
            "relation",
            "resolution",
            "status",
        ],
        "unresolved",
    )?;
    require_json_string(
        &unresolved_relation,
        &[
            "symbol_relations",
            "rows",
            "0",
            "document_unresolved_reason",
        ],
        "missing",
    )?;
    let relations_toon_output = Command::new(mcp_contract_executable())
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .arg("--format")
        .arg("toon")
        .arg("--db")
        .arg(&database)
        .args(relation_arguments)
        .output()?;
    if !relations_toon_output.status.success() {
        return Err(io::Error::other(format!(
            "classified CLI TOON relation failed: {}",
            String::from_utf8_lossy(&relations_toon_output.stderr)
        ))
        .into());
    }
    let relations_toon: Value =
        toon_format::decode_default(&String::from_utf8(relations_toon_output.stdout)?)?;
    require_json_string(
        &relations_toon,
        &["symbol_relations", "rows", "0", "relation", "kind", "value"],
        "documents",
    )?;
    require_json_string(
        &relations_toon,
        &[
            "symbol_relations",
            "rows",
            "0",
            "next_call",
            "content_selection",
        ],
        "source",
    )?;

    let guide_health_output = Command::new(mcp_contract_executable())
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&database)
        .args([
            "health-check",
            "--coverage",
            "--path-prefix",
            GUIDE_MD_PATH,
            "--relation",
            "documents",
            "--limit",
            "10",
        ])
        .output()?;
    if !guide_health_output.status.success() {
        return Err(io::Error::other(format!(
            "classified CLI guide coverage failed: {}",
            String::from_utf8_lossy(&guide_health_output.stderr)
        ))
        .into());
    }
    let guide_health: Value = serde_json::from_slice(&guide_health_output.stdout)?;
    require_json_usize(&guide_health, &["returned"], 1)?;
    let guide_health_row = &guide_health["rows"][0];
    require_json_string(guide_health_row, &["state"], "complete")?;
    require_json_usize(guide_health_row, &["covered"], 1)?;
    require_json_usize(guide_health_row, &["omitted"], 0)?;
    let guide_rejections = guide_health_row["identity_rejections"]
        .as_array()
        .ok_or_else(|| io::Error::other("CLI guide coverage omitted rejection details"))?;
    require_json_string(&guide_rejections[0], &["path"], GUIDE_MD_PATH)?;
    require_json_string(&guide_rejections[0], &["parser"], "structural")?;
    require_json_string(&guide_rejections[0], &["field"], "relation.target")?;
    require_json_string(&guide_rejections[0], &["reason"], "control-characters")?;
    require_json_usize(&guide_rejections[0], &["span", "start_line"], 3)?;
    require_json_usize(&guide_rejections[0], &["span", "start_column"], 4)?;
    require_json_usize(&guide_rejections[0], &["span", "end_line"], 3)?;
    require_json_usize(&guide_rejections[0], &["span", "end_column"], 46)?;
    if guide_rejections.len() != 1
        || String::from_utf8_lossy(&guide_health_output.stdout).contains("missing.rs")
    {
        return Err(io::Error::other(format!(
            "CLI guide coverage retained invalid Markdown identity: {guide_health}"
        ))
        .into());
    }

    fs::write(
        repo.join(SRC_DIR_NAME).join(LIB_RS_FILE_NAME),
        "pub fn api() {}\n\npub fn current_saved_source() {}\n",
    )?;
    let before_invalid_cli = mcp_database_snapshot(&database)?;
    let invalid_cli = Command::new(mcp_contract_executable())
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .arg("--db")
        .arg(&database)
        .args(["files", "--content-selection", "prose"])
        .output()?;
    if invalid_cli.status.success() || mcp_database_snapshot(&database)? != before_invalid_cli {
        return Err(io::Error::other(
            "invalid CLI content selection refreshed or changed SQLite state",
        )
        .into());
    }

    let executable = mcp_contract_executable();
    let mut session = McpContractSession::spawn(&executable, &repo, &database)?;
    let operation_result = (|| -> Result<(), Box<dyn Error>> {
        for root in [&canonical_repo, &repo] {
            let root_json: Value = toon_format::decode_default(
                &session.call_tool("atlas_root", &json!({"project_path": root}))?,
            )?;
            require_json_bool(&root_json, &["root", "verified"], true)?;
            require_json_string(&root_json, &["root", "root"], &canonical_root)?;
            require_json_string(&root_json, &["root", "db_project_root"], &canonical_root)?;
            require_json_string(
                &root_json,
                &["root", "project_instance_id"],
                project_instance_id
                    .as_deref()
                    .ok_or_else(|| io::Error::other("CLI project identity missing"))?,
            )?;
            let files: Value = toon_format::decode_default(&session.call_tool(
                "atlas_files", &json!({"project_path": root, "file_pattern": "docs/*", "content_selection": "documentation", "limit": 10}),
            )?)?;
            let rows = files["files"]
                .as_array()
                .ok_or_else(|| io::Error::other(format!("MCP files omitted rows: {files}")))?;
            let mut paths: Vec<_> = rows.iter().filter_map(|row| row["path"].as_str()).collect();
            paths.sort_unstable();
            if paths != ["docs/empty.md", "docs/guide.md", "docs/missing.md"] {
                return Err(io::Error::other(format!(
                    "MCP document selection followed a symlink or lost documents: {files}"
                ))
                .into());
            }
        }
        if fs::read_to_string(&sentinel)? != sentinel_contents
            || outside.join(ATLAS_DIR_NAME).exists()
        {
            return Err(io::Error::other("document navigation changed external state").into());
        }
        let mcp_symbols: Value = toon_format::decode_default(&session.call_tool(
            "atlas_symbols",
            &serde_json::json!({
                "project_path": repo.as_path(),
                "file": "docs/guide.md",
                "content_selection": "documentation",
                "limit": 10
            }),
        )?)?;
        if mcp_symbols.get("symbols").is_none() {
            return Err(io::Error::other(format!(
                "classified MCP symbols omitted its rows: {mcp_symbols}"
            ))
            .into());
        }
        require_json_string(
            &mcp_symbols,
            &["symbols", "0", "classification"],
            "documentation",
        )?;
        require_json_usize(
            &mcp_symbols,
            &["symbols", "0", "source_selector", "byte_end"],
            7,
        )?;

        let mcp_outbound: Value = toon_format::decode_default(&session.call_tool(
            "atlas_symbol_relations",
            &serde_json::json!({
                "project_path": repo.as_path(),
                "view": "detailed",
                "file": "docs/guide.md",
                "direction": "outbound",
                "relation": "documents",
                "content_selection": "documentation",
                "limit": 10
            }),
        )?)?;
        require_json_string(
            &mcp_outbound,
            &["symbol_relations", "rows", "0", "relation", "kind", "value"],
            "documents",
        )?;
        require_json_string(
            &mcp_outbound,
            &["symbol_relations", "anchor", "entity", "selector", "kind"],
            "file",
        )?;
        require_json_string(
            &mcp_outbound,
            &["symbol_relations", "rows", "0", "target", "classification"],
            "source",
        )?;
        let mcp_document_coverage =
            json_at(&mcp_outbound, &["symbol_relations", "anchor", "coverage"])?
                .as_array()
                .and_then(|coverage| {
                    coverage.iter().find(|row| {
                        row.pointer("/relation/value").and_then(Value::as_str) == Some("documents")
                    })
                })
                .ok_or_else(|| io::Error::other("MCP guide document coverage row missing"))?;
        require_json_string(mcp_document_coverage, &["state"], "complete")?;
        require_json_usize(mcp_document_coverage, &["covered"], 1)?;
        require_json_usize(mcp_document_coverage, &["omitted"], 0)?;

        let mcp_no_candidates: Value = toon_format::decode_default(&session.call_tool(
            "atlas_symbol_relations",
            &serde_json::json!({
                "project_path": repo.as_path(),
                "view": "detailed",
                "file": "docs/empty.md",
                "direction": "outbound",
                "relation": "documents",
                "content_selection": "documentation",
                "limit": 10
            }),
        )?)?;
        require_json_usize(&mcp_no_candidates, &["symbol_relations", "returned"], 0)?;
        require_json_string(
            &mcp_no_candidates,
            &["symbol_relations", "total", "state"],
            "exact",
        )?;
        require_json_usize(
            &mcp_no_candidates,
            &["symbol_relations", "total", "value"],
            0,
        )?;
        let mcp_document_coverage = json_at(
            &mcp_no_candidates,
            &["symbol_relations", "anchor", "coverage"],
        )?
        .as_array()
        .and_then(|coverage| {
            coverage.iter().find(|row| {
                row.pointer("/relation/value").and_then(Value::as_str) == Some("documents")
            })
        })
        .ok_or_else(|| io::Error::other("MCP document coverage row missing"))?;
        require_json_string(mcp_document_coverage, &["state"], "no_candidates")?;

        let mcp_unresolved: Value = toon_format::decode_default(&session.call_tool(
            "atlas_symbol_relations",
            &serde_json::json!({
                "project_path": repo.as_path(),
                "view": "detailed",
                "file": "docs/missing.md",
                "direction": "outbound",
                "relation": "documents",
                "resolution": "unresolved",
                "content_selection": "documentation",
                "limit": 10
            }),
        )?)?;
        require_json_usize(&mcp_unresolved, &["symbol_relations", "returned"], 1)?;
        require_json_string(
            &mcp_unresolved,
            &[
                "symbol_relations",
                "rows",
                "0",
                "relation",
                "resolution",
                "status",
            ],
            "unresolved",
        )?;
        require_json_string(
            &mcp_unresolved,
            &[
                "symbol_relations",
                "rows",
                "0",
                "document_unresolved_reason",
            ],
            "missing",
        )?;

        let mcp_inbound: Value = toon_format::decode_default(&session.call_tool(
            "atlas_symbol_relations",
            &serde_json::json!({
                "project_path": repo.as_path(),
                "view": "detailed",
                "file": "src/lib.rs",
                "direction": "inbound",
                "relation": "documents",
                "content_selection": "source",
                "limit": 10
            }),
        )?)?;
        require_json_string(
            &mcp_inbound,
            &["symbol_relations", "rows", "0", "inbound_view"],
            "documented_by",
        )?;
        require_json_string(
            &mcp_inbound,
            &["symbol_relations", "anchor", "classification"],
            "source",
        )?;
        require_json_string(
            &mcp_inbound,
            &["symbol_relations", "rows", "0", "source", "classification"],
            "documentation",
        )?;

        let mcp_health: Value = toon_format::decode_default(&session.call_tool(
            "atlas_health",
            &serde_json::json!({
                "project_path": repo.as_path(),
                "coverage": true,
                "path_prefix": GUIDE_MD_PATH,
                "relation": "documents",
                "limit": 10
            }),
        )?)?;
        require_json_usize(&mcp_health, &["coverage", "returned"], 1)?;
        let mcp_health_row = &mcp_health["coverage"]["rows"][0];
        require_json_string(mcp_health_row, &["state"], "complete")?;
        require_json_usize(mcp_health_row, &["covered"], 1)?;
        require_json_usize(mcp_health_row, &["omitted"], 0)?;
        let mcp_rejections = mcp_health_row["identity_rejections"]
            .as_array()
            .ok_or_else(|| io::Error::other("MCP guide coverage omitted rejection details"))?;
        require_json_string(&mcp_rejections[0], &["path"], GUIDE_MD_PATH)?;
        require_json_string(&mcp_rejections[0], &["parser"], "structural")?;
        require_json_string(&mcp_rejections[0], &["field"], "relation.target")?;
        require_json_string(&mcp_rejections[0], &["reason"], "control-characters")?;
        require_json_usize(&mcp_rejections[0], &["span", "start_line"], 3)?;
        require_json_usize(&mcp_rejections[0], &["span", "start_column"], 4)?;
        require_json_usize(&mcp_rejections[0], &["span", "end_line"], 3)?;
        require_json_usize(&mcp_rejections[0], &["span", "end_column"], 46)?;
        if mcp_rejections.len() != 1 || serde_json::to_string(&mcp_health)?.contains("missing.rs") {
            return Err(io::Error::other(format!(
                "MCP guide coverage retained invalid Markdown identity: {mcp_health}"
            ))
            .into());
        }

        let source_summary: Value = toon_format::decode_default(&session.call_tool(
            "atlas_file_summary",
            &serde_json::json!({
                "project_path": repo.as_path(),
                "file": "src/lib.rs",
                "content_selection": "source",
                "limit": 10
            }),
        )?)?;
        require_json_contains(
            &source_summary,
            &["file_summary", "content_summary"],
            "current_saved_source",
        )?;
        require_json_string(
            &source_summary,
            &["file_summary", "classification"],
            "source",
        )?;

        let before_invalid_mcp = mcp_database_snapshot(&database)?;
        let invalid_mcp = session.call_tool_error(
            "atlas_files",
            &serde_json::json!({
                "project_path": repo.as_path(),
                "content_selection": "prose"
            }),
        )?;
        if !invalid_mcp.contains("source, documentation, or both")
            || mcp_database_snapshot(&database)? != before_invalid_mcp
        {
            return Err(io::Error::other(format!(
                "invalid MCP content selection changed state or lost allowed values: {invalid_mcp}"
            ))
            .into());
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(operation_result, || session.shutdown())
}

#[test]
fn classified_files_ignore_absent_inferred_test_paths_across_cli_and_mcp()
-> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join("classified-inferred-paths");
    let owner_file = "owner.rs";
    fs::create_dir_all(repo.join(SRC_DIR_NAME))?;
    fs::create_dir_all(repo.join("docs"))?;
    fs::create_dir_all(repo.join("tests").join(owner_file))?;
    fs::write(
        repo.join(SRC_DIR_NAME).join(owner_file),
        "pub fn owner() {}\n",
    )?;
    fs::write(repo.join("docs").join("owner.md"), "# Owner\n")?;
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    run_scan(&repo, &database)?;
    let executable = mcp_contract_executable();

    for (selection, file_pattern, limit, expected) in [
        ("source", "src/*.rs", "1", vec!["src/owner.rs"]),
        ("documentation", "docs/*.md", "1", vec!["docs/owner.md"]),
        ("both", "**/*", "2", vec!["docs/owner.md", "src/owner.rs"]),
    ] {
        let output = Command::new(&executable)
            .current_dir(&repo)
            .env("PROJECTATLAS_NO_TELEMETRY", "1")
            .arg("--format")
            .arg("json")
            .arg("--db")
            .arg(&database)
            .args([
                "files",
                "owner",
                "--file-pattern",
                file_pattern,
                "--content-selection",
                selection,
                "--limit",
                limit,
            ])
            .output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "classified CLI files failed for {selection}: {}",
                String::from_utf8_lossy(&output.stderr)
            ))
            .into());
        }
        let payload: Value = serde_json::from_slice(&output.stdout)?;
        let mut paths = payload
            .as_array()
            .ok_or_else(|| io::Error::other("classified CLI files omitted rows"))?
            .iter()
            .filter_map(|row| row["path"].as_str())
            .collect::<Vec<_>>();
        paths.sort_unstable();
        if paths != expected {
            return Err(io::Error::other(format!(
                "classified CLI files returned unexpected {selection} paths: {paths:?}"
            ))
            .into());
        }
    }

    let mut session = McpContractSession::spawn(&executable, &repo, &database)?;
    let operation_result = (|| -> Result<(), Box<dyn Error>> {
        for (selection, file_pattern, limit, expected) in [
            ("source", "src/*.rs", 1, vec!["src/owner.rs"]),
            ("documentation", "docs/*.md", 1, vec!["docs/owner.md"]),
            ("both", "**/*", 2, vec!["docs/owner.md", "src/owner.rs"]),
        ] {
            let payload: Value = toon_format::decode_default(&session.call_tool(
                "atlas_files",
                &json!({
                    "project_path": repo,
                    "query": "owner",
                    "file_pattern": file_pattern,
                    "content_selection": selection,
                    "limit": limit,
                }),
            )?)?;
            let mut paths = payload["files"]
                .as_array()
                .ok_or_else(|| io::Error::other("classified MCP files omitted rows"))?
                .iter()
                .filter_map(|row| row["path"].as_str())
                .collect::<Vec<_>>();
            paths.sort_unstable();
            if paths != expected {
                return Err(io::Error::other(format!(
                    "classified MCP files returned unexpected {selection} paths: {paths:?}"
                ))
                .into());
            }
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(operation_result, || session.shutdown())
}

#[test]
fn default_scan_indexes_complete_accepted_core_surface() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    let fixture_root = repo.join("all");
    fs::create_dir_all(&fixture_root)?;
    let db = temp.path().join("projectatlas.db");
    let mut expected = Vec::new();

    for (index, extension) in BROAD_SOURCE_EXTENSIONS.iter().enumerate() {
        let file_name = format!("file_{index:03}{extension}");
        let relative_path = format!("all/{file_name}");
        let language =
            detect_language_for_path(&relative_path, Some(extension)).ok_or_else(|| {
                io::Error::other(format!(
                    "language registry has unsupported extension {extension}"
                ))
            })?;
        fs::write(
            fixture_root.join(file_name),
            fixture_content_for_extension(extension),
        )?;
        expected.push((relative_path, language));
    }

    for (relative_path, expected_language, content) in special_language_fixtures() {
        let disk_path = repo.join(relative_path);
        if let Some(parent) = disk_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&disk_path, content)?;
        expected.push((relative_path.to_string(), expected_language.to_string()));
    }

    let raw_scan = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .output()?;
    if !raw_scan.status.success() {
        return Err(io::Error::other(format!(
            "language registry scan failed: {}",
            String::from_utf8_lossy(&raw_scan.stderr)
        ))
        .into());
    }
    let scan_json: Value = serde_json::from_slice(&raw_scan.stdout)?;
    require_json_usize_at_least(&scan_json, &["overview", "files"], expected.len())?;

    let limit = (expected.len() + 10).to_string();
    let raw_files = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args(["files", "--file-pattern", "**/*", "--limit", &limit])
        .output()?;
    if !raw_files.status.success() {
        return Err(io::Error::other(format!(
            "language registry files command failed: {}",
            String::from_utf8_lossy(&raw_files.stderr)
        ))
        .into());
    }
    let files_json: Value = serde_json::from_slice(&raw_files.stdout)?;
    let file_entries = files_json
        .as_array()
        .ok_or_else(|| io::Error::other("files output was not an array"))?;
    let indexed_by_path = file_entries
        .iter()
        .filter_map(|entry| {
            let path = entry["path"].as_str()?;
            Some((path.to_string(), entry))
        })
        .collect::<BTreeMap<_, _>>();

    for (relative_path, expected_language) in &expected {
        let entry = indexed_by_path.get(relative_path.as_str()).ok_or_else(|| {
            io::Error::other(format!("missing indexed language fixture {relative_path}"))
        })?;
        require_json_string(entry, &["language"], expected_language)?;
        if entry
            .get("content_summary")
            .and_then(Value::as_str)
            .is_some_and(|summary| summary.trim().is_empty())
        {
            return Err(io::Error::other(format!(
                "empty summary for indexed language fixture {relative_path}"
            ))
            .into());
        }
        let summary = json_summary_command(&repo, &db, relative_path)?;
        require_json_string(&summary, &["language"], expected_language)?;
        let content_summary = json_at(&summary, &["content_summary"])?
            .as_str()
            .ok_or_else(|| {
                io::Error::other(format!(
                    "content summary for language fixture {relative_path} was not a string"
                ))
            })?;
        if content_summary.trim().is_empty() {
            return Err(io::Error::other(format!(
                "empty content summary for language fixture {relative_path}"
            ))
            .into());
        }
        if is_scanner_byte_summary(content_summary) {
            return Err(io::Error::other(format!(
                "byte-count scanner fallback summary for language fixture {relative_path}: {content_summary}"
            ))
            .into());
        }
        let parser_kind = json_at(&summary, &["parser_kind"])?
            .as_str()
            .ok_or_else(|| {
                io::Error::other(format!(
                    "parser kind for language fixture {relative_path} was not a string"
                ))
            })?;
        if parser_kind == "missing" {
            return Err(io::Error::other(format!(
                "missing parser kind for language fixture {relative_path}"
            ))
            .into());
        }
        let summary_status = json_at(&summary, &["summary_status"])?
            .as_str()
            .ok_or_else(|| {
                io::Error::other(format!(
                    "summary status for language fixture {relative_path} was not a string"
                ))
            })?;
        if summary_status == "missing" {
            return Err(io::Error::other(format!(
                "missing summary status for language fixture {relative_path}"
            ))
            .into());
        }
        if expected_language == "ruby" {
            require_json_string(&summary, &["parser_kind"], "tree-sitter-symbol-graph")?;
            require_json_string(&summary, &["summary_status"], "ok")?;
        }
    }

    Ok(())
}

#[test]
fn language_fixture_summaries_match_baselines() -> Result<(), Box<dyn Error>> {
    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .ok_or_else(|| io::Error::other("workspace root not found"))?;
    let fixture_source = workspace_root.join("fixtures").join("languages");
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    copy_directory_tree(&fixture_source, &repo)?;
    fs::create_dir_all(repo.join("python"))?;
    fs::write(
        repo.join("python").join("builder.py"),
        python_baseline_fixture_source(),
    )?;
    let db = temp.path().join("projectatlas.db");

    let raw_scan = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .output()?;
    if !raw_scan.status.success() {
        return Err(io::Error::other(format!(
            "language fixture scan failed: {}",
            String::from_utf8_lossy(&raw_scan.stderr)
        ))
        .into());
    }
    let scan_json: Value = serde_json::from_slice(&raw_scan.stdout)?;
    require_json_usize_at_least(&scan_json, &["symbols", "parsed"], 18)?;
    require_json_usize_at_least(&scan_json, &["structural_summaries", "summarized"], 7)?;

    for baseline in language_summary_baselines()? {
        let summary = json_summary_command(&repo, &db, &baseline.path)?;
        require_json_string(&summary, &["language"], &baseline.language)?;
        require_json_string(&summary, &["parser_kind"], &baseline.parser_kind)?;
        require_json_string(&summary, &["summary_status"], &baseline.status)?;
        require_json_string(&summary, &["content_summary"], &baseline.summary)?;
        if baseline.minimum_symbol_count > 0 {
            require_json_usize_at_least(
                &summary,
                &["symbol_count"],
                baseline.minimum_symbol_count,
            )?;
        } else {
            require_json_usize(&summary, &["symbol_count"], 0)?;
        }
    }

    Ok(())
}

#[test]
fn map_and_lint_honor_configured_exclude_path_prefixes() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    fs::create_dir_all(repo.join(ATLAS_DIR_NAME))?;
    fs::create_dir(repo.join(SRC_DIR_NAME))?;
    fs::create_dir_all(repo.join("docs").join("api"))?;
    fs::write(
        repo.join(ATLAS_DIR_NAME).join("config.toml"),
        "[project]\nroot = \".\"\n\n[scan]\nexclude_dir_names = [\".git\", \".projectatlas\", \"target\", \"node_modules\"]\nexclude_path_prefixes = [\"docs/api\"]\n",
    )?;
    fs::write(
        repo.join(ATLAS_DIR_NAME)
            .join("projectatlas-nonsource-files.toon"),
        "nonsource_files[]:\n",
    )?;
    fs::write(
        repo.join(".purpose"),
        "Repository root for prefix map tests\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME).join(".purpose"),
        "Rust source folder for prefix map tests\n",
    )?;
    fs::write(
        repo.join("docs").join(".purpose"),
        "Documentation folder for prefix map tests\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("engine.rs"),
        "// Purpose: Active Rust source for prefix map tests.\npub fn indexed_engine() {}\n",
    )?;
    fs::write(
        repo.join("docs").join("api").join("noise.rs"),
        "pub fn excluded_from_map_and_lint() {}\n",
    )?;

    let map_output = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .args(["map", "--force"])
        .output()?;
    if !map_output.status.success() {
        return Err(
            io::Error::other(String::from_utf8_lossy(&map_output.stderr).to_string()).into(),
        );
    }

    let map = String::from_utf8(map_output.stdout)?;
    if repo.join(ATLAS_DIR_NAME).join("projectatlas.toon").exists() {
        return Err(io::Error::other("map unexpectedly wrote a TOON snapshot").into());
    }
    if !map.contains("src/engine.rs") {
        return Err(io::Error::other("map omitted indexed source file").into());
    }
    if map.contains("docs/api/noise.rs") || map.contains("excluded_from_map_and_lint") {
        return Err(io::Error::other("map included excluded path-prefix source").into());
    }

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .args(["lint", "--strict-folders", "--report-untracked"])
        .assert()
        .success()
        .stderr(predicate::str::contains("docs/api/noise.rs").not());
    Ok(())
}

#[test]
fn map_response_preserves_legacy_file_and_separates_format_from_json_sidecar()
-> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let relocated_bin = temp.path().join("relocated").join("bin");
    fs::create_dir_all(&relocated_bin)?;
    let executable = relocated_bin.join(format!("projectatlas{}", std::env::consts::EXE_SUFFIX));
    support::copy_executable_fixture(
        &mcp_contract_executable(),
        &executable,
        |command, _label| {
            assert_cmd::Command::from_std(command)
                .timeout(Duration::from_secs(30))
                .output()
                .map_err(Into::into)
        },
    )?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    fs::create_dir(repo.join(SRC_DIR_NAME))?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("main.rs"),
        "// Purpose: Map response fixture.\nfn main() {}\n",
    )?;
    Command::new(&executable)
        .current_dir(&repo)
        .arg("init")
        .assert()
        .success();

    let atlas = repo.join(ATLAS_DIR_NAME);
    let legacy = atlas.join("archive").join("legacy.toon");
    let sidecar = legacy.with_extension("json");
    fs::create_dir_all(legacy.parent().ok_or("legacy parent missing")?)?;
    let legacy_bytes =
        b"version: 1\nfiles[1]{path,summary,source}:\n  src/main.rs,Legacy purpose,file\n";
    fs::write(&legacy, legacy_bytes)?;
    fs::write(
        atlas.join("config.toml"),
        "[project]\nroot = \".\"\nmap_path = \".projectatlas/archive/legacy.toon\"\n",
    )?;

    let toon = Command::new(&executable)
        .current_dir(&repo)
        .env("CI", "false")
        .env_remove("GITHUB_ACTIONS")
        .args(["--format", "toon", "map", "--json"])
        .output()?;
    if !toon.status.success() || !String::from_utf8_lossy(&toon.stdout).contains("src/main.rs") {
        return Err(io::Error::other(format!(
            "TOON map failed: {}",
            String::from_utf8_lossy(&toon.stderr)
        ))
        .into());
    }
    if !sidecar.exists() || fs::read(&legacy)? != legacy_bytes {
        return Err(io::Error::other(
            "TOON response did not preserve legacy file and write JSON sidecar",
        )
        .into());
    }
    fs::remove_file(&sidecar)?;

    let json_output = Command::new(&executable)
        .current_dir(&repo)
        .env("CI", "false")
        .env_remove("GITHUB_ACTIONS")
        .args(["--format", "json", "map"])
        .output()?;
    let json: Value = serde_json::from_slice(&json_output.stdout)?;
    if !json_output.status.success() || json["files"].as_array().is_none() || sidecar.exists() {
        return Err(io::Error::other(
            "JSON stdout unexpectedly wrote a sidecar or omitted map data",
        )
        .into());
    }

    let ci = Command::new(&executable)
        .current_dir(&repo)
        .env("CI", "true")
        .env_remove("GITHUB_ACTIONS")
        .args(["map", "--json"])
        .output()?;
    if !ci.status.success() || ci.stdout.is_empty() || sidecar.exists() {
        return Err(io::Error::other("CI skipped the map response or wrote its sidecar").into());
    }
    Command::new(&executable)
        .current_dir(&repo)
        .env("CI", "true")
        .env_remove("GITHUB_ACTIONS")
        .args(["map", "--json", "--force"])
        .assert()
        .success();
    if !sidecar.exists() || fs::read(&legacy)? != legacy_bytes {
        return Err(io::Error::other("forced CI sidecar changed the legacy TOON file").into());
    }

    fs::remove_file(&sidecar)?;
    let messages = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"map-response-e2e","version":"0.1.0"}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"atlas_map","arguments":{"json":true}}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"atlas_map","arguments":{"json":true,"force":true}}}"#,
    ];
    let stdout = run_mcp_stdio_with_env(
        &executable,
        &repo,
        &["mcp".to_string()],
        &messages,
        &[("CI", Some("true")), ("GITHUB_ACTIONS", None)],
    )?;
    let skipped: Value = toon_format::decode_default(&mcp_tool_text(&stdout, 2)?)?;
    let forced: Value = toon_format::decode_default(&mcp_tool_text(&stdout, 3)?)?;
    if skipped["map"]["written"] != false
        || skipped["map"]["json_written"] != false
        || skipped["map"]["format"] != "json"
        || !skipped["map"]["content"]
            .as_str()
            .unwrap_or_default()
            .contains("src/main.rs")
        || forced["map"]["json_written"] != true
        || !forced["map"]["content"]
            .as_str()
            .unwrap_or_default()
            .contains("src/main.rs")
        || !sidecar.exists()
        || fs::read(&legacy)? != legacy_bytes
    {
        return Err(io::Error::other(format!(
            "MCP map sidecar contract failed: skipped={skipped}, forced={forced}"
        ))
        .into());
    }

    let other = temp.path().join("other-project");
    fs::create_dir(&other)?;
    fs::write(
        other.join("other.rs"),
        "// Purpose: Other root.\nfn other() {}\n",
    )?;
    let other_call = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": { "name": "atlas_map", "arguments": { "project_path": other } }
    })
    .to_string();
    let other_stdout = run_mcp_stdio(
        &executable,
        &repo,
        &["mcp".to_string()],
        &[messages[0].to_string(), messages[1].to_string(), other_call],
    )?;
    let other_map: Value = toon_format::decode_default(&mcp_tool_text(&other_stdout, 2)?)?;
    let other_content = other_map["map"]["content"].as_str().unwrap_or_default();
    if !other_content.contains("other.rs")
        || other_content.contains("src/main.rs")
        || other.join(ATLAS_DIR_NAME).exists()
    {
        return Err(io::Error::other(format!(
            "MCP map borrowed or initialized the wrong root: {other_map}"
        ))
        .into());
    }
    Ok(())
}

#[test]
fn first_default_scan_skips_stale_legacy_map_purposes() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    fs::create_dir_all(repo.join(ATLAS_DIR_NAME))?;
    fs::create_dir(repo.join(SRC_DIR_NAME))?;
    fs::write(
        repo.join(ATLAS_DIR_NAME).join("config.toml"),
        "[project]\nroot = \".\"\n\n[scan]\nexclude_dir_names = [\".git\", \".projectatlas\", \"target\", \"node_modules\"]\n",
    )?;
    fs::write(
        repo.join(ATLAS_DIR_NAME).join("projectatlas.toon"),
        "version: 1\n\
generated_at: 2026-06-28T00:00:00Z\n\
root: .\n\
folders[2]{path,summary,source}:\n\
  .,Repository root,folder\n\
  stale,Deleted legacy folder,folder\n\
files[2]{path,summary,source}:\n\
  src/main.rs,Rust entrypoint,file\n\
  stale/deleted.rs,Deleted legacy file,file\n",
    )?;
    fs::write(repo.join(SRC_DIR_NAME).join("main.rs"), "fn main() {}\n")?;
    let db = temp.path().join("projectatlas.db");

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .arg("scan")
        .assert()
        .success()
        .stdout(predicate::str::contains("scan:"))
        .stdout(predicate::str::contains("purpose_import:"))
        .stdout(predicate::str::contains("imported: 2"))
        .stdout(predicate::str::contains("skipped_stale: 2"))
        .stderr(predicate::str::contains("Query returned no rows").not());

    let raw_overview = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .arg("overview")
        .output()?;
    if !raw_overview.status.success() {
        return Err(io::Error::other("overview after legacy import scan failed").into());
    }
    let overview_json: Value = serde_json::from_slice(&raw_overview.stdout)?;
    require_json_usize(&overview_json, &["files"], 2)?;
    require_json_usize(&overview_json, &["approved_purposes"], 4)?;
    Ok(())
}

#[test]
fn scan_does_not_overwrite_agent_purpose_with_legacy_header() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    fs::create_dir_all(repo.join(ATLAS_DIR_NAME))?;
    fs::create_dir(repo.join(SRC_DIR_NAME))?;
    fs::write(
        repo.join(ATLAS_DIR_NAME).join("config.toml"),
        "[project]\nroot = \".\"\n\n[scan]\nexclude_dir_names = [\".git\", \".projectatlas\", \"target\"]\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("main.rs"),
        "// Purpose: Legacy header purpose that should only seed empty rows.\nfn main() {}\n",
    )?;
    let db = temp.path().join("projectatlas.db");

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .arg("--config")
        .arg(repo.join(ATLAS_DIR_NAME).join("config.toml"))
        .args(["scan", "."])
        .assert()
        .success()
        .stdout(predicate::str::contains("imported: 1"));

    {
        let store = AtlasStore::open(&db)?;
        store.set_purpose(
            "src/main.rs",
            "Agent-reviewed Rust entry point for the scan preservation test.",
            PurposeSource::Agent,
        )?;
    }

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .arg("--config")
        .arg(repo.join(ATLAS_DIR_NAME).join("config.toml"))
        .args(["scan", "."])
        .assert()
        .success()
        .stdout(predicate::str::contains("imported: 0"))
        .stdout(predicate::str::contains("skipped_existing: 1"));

    let nodes = AtlasStore::open(&db)?.load_nodes_by_paths(&["src/main.rs".to_string()])?;
    let node = nodes
        .first()
        .ok_or_else(|| io::Error::other("indexed source node missing after rescan"))?;
    if node.purpose.source != PurposeSource::Agent {
        return Err(io::Error::other("legacy import downgraded agent-reviewed purpose").into());
    }
    if node.purpose.purpose.as_deref()
        != Some("Agent-reviewed Rust entry point for the scan preservation test.")
    {
        return Err(io::Error::other("legacy import replaced agent-reviewed purpose text").into());
    }
    Ok(())
}

#[test]
fn mcp_config_discovers_flat_config_from_db_root() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    let outside = temp.path().join("outside");
    let unrelated = temp.path().join("unrelated");
    fs::create_dir(&repo)?;
    fs::create_dir(&outside)?;
    fs::create_dir(&unrelated)?;
    fs::create_dir(repo.join(SRC_DIR_NAME))?;
    fs::create_dir_all(repo.join("generated"))?;
    fs::write(
        outside.join("projectatlas.toml"),
        "[project]\nroot = \"../unrelated\"\n\n[scan]\nexclude_dir_names = [\"src\"]\n",
    )?;
    fs::write(
        repo.join("projectatlas.toml"),
        "[project]\nroot = \".\"\n\n[scan]\nexclude_dir_names = [\".git\", \".projectatlas\", \"target\", \"generated\"]\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("engine.rs"),
        "pub fn flat_config_engine() {}\n",
    )?;
    fs::write(
        repo.join("generated").join("noise.rs"),
        "pub fn flat_config_noise() {}\n",
    )?;
    let atlas_dir = repo.join(ATLAS_DIR_NAME);
    fs::create_dir(&atlas_dir)?;
    let db = atlas_dir.join("projectatlas.db");

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .assert()
        .success();

    let raw_config = Command::cargo_bin("projectatlas")?
        .current_dir(&outside)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .arg("mcp-config")
        .output()?;
    if !raw_config.status.success() {
        return Err(io::Error::other("outside mcp-config command failed").into());
    }
    let config_json: Value = serde_json::from_slice(&raw_config.stdout)?;
    let args = config_json["mcpServers"]["projectatlas"]["args"]
        .as_array()
        .ok_or_else(|| io::Error::other("mcp args missing"))?;
    let config_arg = args
        .iter()
        .position(|value| value.as_str() == Some("--config"))
        .ok_or_else(|| io::Error::other("flat config was not emitted"))?;
    let emitted_config = args
        .get(config_arg + 1)
        .and_then(Value::as_str)
        .ok_or_else(|| io::Error::other("flat config path missing"))?;
    if cfg!(windows) && (emitted_config.starts_with(r"\\?\") || emitted_config.starts_with("//?/"))
    {
        return Err(io::Error::other("mcp config path used a Windows extended path prefix").into());
    }
    if std::path::Path::new(emitted_config).canonicalize()?
        != repo.join("projectatlas.toml").canonicalize()?
    {
        return Err(io::Error::other("emitted config was not projectatlas.toml").into());
    }
    let cwd = config_json["mcpServers"]["projectatlas"]["cwd"]
        .as_str()
        .ok_or_else(|| io::Error::other("mcp cwd missing"))?;
    if std::path::Path::new(cwd).canonicalize()? != repo.canonicalize()? {
        return Err(io::Error::other("mcp cwd did not use DB project root").into());
    }
    Ok(())
}

#[test]
fn files_command_normalizes_windows_style_folder_filters() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    fs::create_dir_all(repo.join(SRC_DIR_NAME).join("nested"))?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("nested").join("handler.rs"),
        "fn handler() {}\n",
    )?;
    let db = temp.path().join("projectatlas.db");

    Command::cargo_bin("projectatlas")?
        .arg("--db")
        .arg(&db)
        .args(["scan"])
        .arg(&repo)
        .assert()
        .success();

    Command::cargo_bin("projectatlas")?
        .arg("--db")
        .arg(&db)
        .args(["files", "handler", "--folder", "src\\nested\\"])
        .assert()
        .success()
        .stdout(predicate::str::contains("src/nested/handler.rs"));
    Ok(())
}

#[test]
fn scan_does_not_exclude_repository_under_excluded_parent_name() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join("target").join(TEST_REPO_DIR);
    fs::create_dir_all(repo.join(SRC_DIR_NAME))?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("main.rs"),
        "pub fn main_entry() {}\n",
    )?;
    let db = temp.path().join("projectatlas.db");

    let raw_scan = Command::cargo_bin("projectatlas")?
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args(["scan"])
        .arg(&repo)
        .output()?;
    if !raw_scan.status.success() {
        return Err(io::Error::other("scan under excluded parent failed").into());
    }
    let scan_json: Value = serde_json::from_slice(&raw_scan.stdout)?;
    require_json_usize(&scan_json, &["overview", "files"], 1)?;
    require_json_usize(&scan_json, &["text_index", "indexed"], 1)?;

    Command::cargo_bin("projectatlas")?
        .arg("--db")
        .arg(&db)
        .args(["files", "main"])
        .assert()
        .success()
        .stdout(predicate::str::contains("src/main.rs"));
    Ok(())
}

#[test]
fn compiler_config_utf8_bom_refreshes_through_cli_and_mcp() -> Result<(), Box<dyn Error>> {
    const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";
    const PAGE_TS_FILE: &str = "page.ts";
    const COMPILER_CONFIG: &[u8] =
        br#"{"compilerOptions":{"baseUrl":"src","paths":{"@/*":["*"]}}}"#;
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join("compiler-config-utf8-bom");
    fs::create_dir_all(repo.join(SRC_DIR_NAME))?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("controller.ts"),
        "export function useController(): string { return \"ok\"; }\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME).join(PAGE_TS_FILE),
        "import { useController } from \"@/controller\";\nexport const value = useController();\n",
    )?;
    let config_path = repo.join(TS_CONFIG_FILE_NAME);
    fs::write(&config_path, [UTF8_BOM, COMPILER_CONFIG].concat())?;
    let nested = repo.join(SRC_DIR_NAME).join("nested");
    fs::create_dir_all(&nested)?;
    let nested_config_path = nested.join(TS_CONFIG_FILE_NAME);
    fs::write(&nested_config_path, b"")?;
    fs::write(
        nested.join(PAGE_TS_FILE),
        "import { useController } from \"@/controller\";\nexport const nestedValue = useController();\n",
    )?;

    let executable = mcp_contract_executable();
    let init = Command::new(&executable)
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args(["--format", "json", "init"])
        .output()?;
    if !init.status.success() {
        return Err(io::Error::other(format!(
            "init rejected compiler configurations: {}",
            String::from_utf8_lossy(&init.stderr)
        ))
        .into());
    }
    let db = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    run_scan(&repo, &db)?;
    let current_generation = || -> Result<usize, Box<dyn Error>> {
        let generation = AtlasStore::open(&db)?
            .index_publication()?
            .ok_or_else(|| io::Error::other("compiler-config publication is missing"))?
            .generation;
        Ok(usize::try_from(generation.get())?)
    };
    let bom_relation = detailed_relation_payload(&repo, &db, "src/controller.ts", None, "inbound")?;
    assert_detailed_resolution(&bom_relation, 1, "resolved")?;
    require_json_usize(
        &bom_relation,
        &["symbol_relations", "generation"],
        current_generation()?,
    )?;
    let expected_alias_semantics = detailed_resolution_semantics(&bom_relation)
        .ok_or_else(|| io::Error::other("initial alias relation omitted semantic fields"))?;

    fs::write(&config_path, COMPILER_CONFIG)?;
    run_watch_once(&repo, &db)?;
    let plain_relation =
        detailed_relation_payload(&repo, &db, "src/controller.ts", None, "inbound")?;
    assert_detailed_resolution(&plain_relation, 1, "resolved")?;
    require_json_usize(
        &plain_relation,
        &["symbol_relations", "generation"],
        current_generation()?,
    )?;
    if detailed_resolution_semantics(&plain_relation) != Some(expected_alias_semantics) {
        return Err(io::Error::other(
            "CLI BOM-to-plain refresh changed configured alias semantics",
        )
        .into());
    }

    fs::remove_file(&nested_config_path)?;
    run_watch_once(&repo, &db)?;
    let inherited_relation =
        detailed_relation_payload(&repo, &db, "src/controller.ts", None, "inbound")?;
    assert_detailed_resolution(&inherited_relation, 2, "resolved")?;

    fs::write(&config_path, [UTF8_BOM, COMPILER_CONFIG].concat())?;
    fs::write(
        &nested_config_path,
        [UTF8_BOM, b"\n// Default nested configuration.\n"].concat(),
    )?;
    let mut session = McpContractSession::spawn(&executable, &repo, &db)?;
    let report = session.call_tool(
        "atlas_watch_once",
        &serde_json::json!({"project_path": repo.as_path(), "path": repo.as_path()}),
    )?;
    let mcp_relation: Value = toon_format::decode_default(&session.call_tool(
        "atlas_symbol_relations",
        &serde_json::json!({
            "project_path": repo.as_path(),
            "view": "detailed",
            "compact": true,
            "file": "src/controller.ts",
            "direction": "inbound",
            "limit": 10
        }),
    )?)?;
    session.shutdown()?;
    if !report.contains("watch:") || !report.contains("single-refresh") {
        return Err(io::Error::other(format!(
            "MCP watch did not report a successful compiler configuration refresh: {report}"
        ))
        .into());
    }
    assert_detailed_resolution(&mcp_relation, 1, "resolved")?;
    require_json_usize(
        &mcp_relation,
        &["symbol_relations", "generation"],
        current_generation()?,
    )?;
    if detailed_resolution_semantics(&mcp_relation) != Some(expected_alias_semantics) {
        return Err(io::Error::other(
            "MCP plain-to-BOM refresh changed configured alias semantics",
        )
        .into());
    }
    Ok(())
}

fn detailed_relation_payload(
    repo: &Path,
    db: &Path,
    file: &str,
    symbol: Option<&str>,
    direction: &str,
) -> Result<Value, Box<dyn Error>> {
    let mut command = Command::new(mcp_contract_executable());
    command
        .current_dir(repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .arg("--db")
        .arg(db)
        .args([
            "--format",
            "json",
            "symbols",
            "relations",
            "--view",
            "detailed",
            "--file",
            file,
            "--direction",
            direction,
            "--limit",
            "50",
        ]);
    if let Some(symbol) = symbol {
        command.args(["--symbol", symbol]);
    }
    let output = command.output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "configured alias relation query failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ))
        .into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

fn assert_detailed_resolution(
    payload: &Value,
    expected_total: usize,
    expected_resolution: &str,
) -> Result<(), Box<dyn Error>> {
    require_json_usize(
        payload,
        &["symbol_relations", "total", "value"],
        expected_total,
    )?;
    let rows = payload
        .pointer("/symbol_relations/rows")
        .and_then(Value::as_array)
        .ok_or_else(|| io::Error::other("detailed relation rows are missing"))?;
    if rows.iter().any(|row| {
        row.pointer("/relation/resolution/status")
            .and_then(Value::as_str)
            != Some(expected_resolution)
    }) {
        return Err(io::Error::other(format!(
            "relation rows did not all retain {expected_resolution:?}: {rows:?}"
        ))
        .into());
    }
    Ok(())
}

fn detailed_resolution_semantics(payload: &Value) -> Option<(&Value, &Value)> {
    Some((
        payload.pointer("/symbol_relations/rows/0/relation/kind")?,
        payload.pointer("/symbol_relations/rows/0/relation/resolution/selector")?,
    ))
}

#[test]
fn typed_identity_rejections_are_serialized_by_cli_and_mcp_coverage() -> Result<(), Box<dyn Error>>
{
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir_all(repo.join(SRC_DIR_NAME))?;
    let relative_path = "src/page.ts";
    let source = "import {\n  helper\n} from './LeakedIdentity\0one';\nimport './LeakedIdentity\0two';\nimport * as worker from './worker';\nexport function caller() { worker.run(); }\n";
    fs::write(repo.join(relative_path), source)?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("worker.ts"),
        "export function run() {}\n",
    )?;
    let db = temp.path().join("projectatlas.db");
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .args(["init", "--no-scan"])
        .assert()
        .success();
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .assert()
        .success();
    assert_identity_navigation_survives_invalid_siblings(&db, relative_path)?;
    assert_identity_relation_surfaces(&repo, &db, relative_path)?;
    // A second unchanged full scan must reuse the sanitized persisted graph
    // while carrying its generation-owned typed rejection coverage forward.
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .assert()
        .success();
    assert_identity_navigation_survives_invalid_siblings(&db, relative_path)?;
    assert_identity_relation_surfaces(&repo, &db, relative_path)?;
    let reused_health = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args([
            "health-check",
            "--coverage",
            "--path-prefix",
            relative_path,
            "--limit",
            "10",
        ])
        .output()?;
    if !reused_health.status.success() {
        return Err(io::Error::other(format!(
            "reused identity coverage failed: {}",
            String::from_utf8_lossy(&reused_health.stderr)
        ))
        .into());
    }
    let reused_report: Value = serde_json::from_slice(&reused_health.stdout)?;
    if reused_report["rows"][0]["omitted"] != 2
        || reused_report["rows"][0]["identity_rejections"]
            .as_array()
            .is_none_or(|rows| rows.len() != 6)
    {
        return Err(io::Error::other(format!(
            "reused full scan lost typed identity coverage: {reused_report}"
        ))
        .into());
    }
    let reused_toon = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("toon")
        .arg("--db")
        .arg(&db)
        .args([
            "health-check",
            "--coverage",
            "--path-prefix",
            relative_path,
            "--limit",
            "10",
        ])
        .output()?;
    if !reused_toon.status.success() {
        return Err(io::Error::other(format!(
            "reused identity TOON coverage failed: {}",
            String::from_utf8_lossy(&reused_toon.stderr)
        ))
        .into());
    }
    let reused_toon_report: Value =
        toon_format::decode_default(&String::from_utf8_lossy(&reused_toon.stdout))?;
    if reused_toon_report["coverage"]["rows"][0]["omitted"] != 2
        || reused_toon_report["coverage"]["rows"][0]["identity_rejections"]
            .as_array()
            .is_none_or(|rows| rows.len() != 6)
    {
        return Err(io::Error::other(format!(
            "reused full scan lost typed TOON identity coverage: {reused_toon_report}"
        ))
        .into());
    }
    let reused_mcp_messages = vec![
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"identity-reuse-e2e","version":"0.1.0"}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}"#.to_string(),
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "atlas_health",
                "arguments": {
                    "coverage": true,
                    "path_prefix": relative_path,
                    "limit": 10
                }
            }
        })
        .to_string(),
    ];
    let reused_mcp_stdout = run_mcp_stdio(
        &assert_cmd::cargo::cargo_bin("projectatlas"),
        &repo,
        &[
            "--db".to_string(),
            db.display().to_string(),
            "mcp".to_string(),
        ],
        &reused_mcp_messages,
    )?;
    let reused_mcp_text = mcp_tool_text(&reused_mcp_stdout, 2)?;
    let reused_mcp_report: Value = toon_format::decode_default(&reused_mcp_text)?;
    if reused_mcp_report["coverage"]["rows"][0]["omitted"] != 2
        || reused_mcp_report["coverage"]["rows"][0]["identity_rejections"]
            .as_array()
            .is_none_or(|rows| rows.len() != 6)
        || reused_mcp_text.contains("LeakedIdentity")
    {
        return Err(io::Error::other(format!(
            "reused full scan lost typed MCP identity coverage: {reused_mcp_report}"
        ))
        .into());
    }
    fs::write(
        repo.join(relative_path),
        format!("{source}// watch refresh\n"),
    )?;
    run_watch_once(&repo, &db)?;
    assert_identity_navigation_survives_invalid_siblings(&db, relative_path)?;
    assert_identity_relation_surfaces(&repo, &db, relative_path)?;
    let incremental_health = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args([
            "health-check",
            "--coverage",
            "--path-prefix",
            relative_path,
            "--limit",
            "10",
        ])
        .output()?;
    if !incremental_health.status.success() {
        return Err(io::Error::other(format!(
            "incremental identity coverage failed: {}",
            String::from_utf8_lossy(&incremental_health.stderr)
        ))
        .into());
    }
    let incremental_report: Value = serde_json::from_slice(&incremental_health.stdout)?;
    if incremental_report["rows"][0]["omitted"] != 2
        || incremental_report["rows"][0]["identity_rejections"]
            .as_array()
            .is_none_or(|rows| rows.len() != 6)
    {
        return Err(io::Error::other(format!(
            "incremental identity coverage split paired import facts: {incremental_report}"
        ))
        .into());
    }
    let repaired_source =
        "import * as worker from './worker';\nexport function caller() { worker.run(); }\n";
    fs::write(repo.join(relative_path), repaired_source)?;
    run_watch_once(&repo, &db)?;
    assert_identity_navigation_survives_invalid_siblings(&db, relative_path)?;
    assert_identity_relation_surfaces(&repo, &db, relative_path)?;
    let repaired_health = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args([
            "health-check",
            "--coverage",
            "--path-prefix",
            relative_path,
            "--limit",
            "10",
        ])
        .output()?;
    if !repaired_health.status.success() {
        return Err(io::Error::other(format!(
            "repaired identity coverage failed: {}",
            String::from_utf8_lossy(&repaired_health.stderr)
        ))
        .into());
    }
    let repaired_report: Value = serde_json::from_slice(&repaired_health.stdout)?;
    let repaired_rejections_empty = repaired_report["rows"][0]
        .get("identity_rejections")
        .is_none_or(|value| value.as_array().is_some_and(Vec::is_empty));
    if repaired_report["rows"][0]["omitted"] != 0 || !repaired_rejections_empty {
        return Err(io::Error::other(format!(
            "repaired identity coverage retained rejection detail: {repaired_report}"
        ))
        .into());
    }
    fs::write(repo.join(relative_path), source)?;
    run_watch_once(&repo, &db)?;
    assert_identity_navigation_survives_invalid_siblings(&db, relative_path)?;
    assert_identity_relation_surfaces(&repo, &db, relative_path)?;
    let cli_output = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args([
            "health-check",
            "--coverage",
            "--path-prefix",
            relative_path,
            "--limit",
            "10",
        ])
        .output()?;
    if !cli_output.status.success() {
        return Err(io::Error::other(format!(
            "typed identity CLI coverage failed: {}",
            String::from_utf8_lossy(&cli_output.stderr)
        ))
        .into());
    }
    let cli_report: Value = serde_json::from_slice(&cli_output.stdout)?;
    let identity_rejections = cli_report["rows"][0]["identity_rejections"]
        .as_array()
        .ok_or_else(|| io::Error::other("CLI coverage omitted identity rejection rows"))?;
    let has_first_import_rejection = identity_rejections
        .iter()
        .any(|row| row["span"]["start_line"].as_u64() == Some(1));
    let has_second_import_rejection = identity_rejections
        .iter()
        .any(|row| row["span"]["start_line"].as_u64() == Some(4));
    if cli_report["returned"] != 1
        || cli_report["rows"][0]["reason"] != "parser does not prove complete relationship coverage"
        || cli_report["rows"][0]["omitted"] != 2
        || identity_rejections.len() != 6
        || !has_first_import_rejection
        || !has_second_import_rejection
        || !identity_rejections.iter().all(|row| {
            row["path"] == relative_path
                && row["reason"] == "control-characters"
                && row["parser"] == "tree-sitter"
                && matches!(row["span"]["start_line"].as_u64(), Some(1 | 4))
        })
        || !["relation.target", "signature", "symbol"]
            .into_iter()
            .all(|field| {
                identity_rejections
                    .iter()
                    .filter(|row| row["field"] == field)
                    .count()
                    == 2
            })
    {
        return Err(io::Error::other(format!(
            "CLI coverage omitted typed identity rejection detail: {cli_report}"
        ))
        .into());
    }
    if String::from_utf8_lossy(&cli_output.stdout).contains("LeakedIdentity") {
        return Err(
            io::Error::other("CLI coverage serialized the rejected raw identity value").into(),
        );
    }

    let toon_output = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("toon")
        .arg("--db")
        .arg(&db)
        .args([
            "health-check",
            "--coverage",
            "--path-prefix",
            relative_path,
            "--limit",
            "10",
        ])
        .output()?;
    if !toon_output.status.success() {
        return Err(io::Error::other(format!(
            "typed identity TOON coverage failed: {}",
            String::from_utf8_lossy(&toon_output.stderr)
        ))
        .into());
    }
    let toon_text = String::from_utf8_lossy(&toon_output.stdout);
    let toon_report: Value = toon_format::decode_default(&toon_text)?;
    let toon_coverage = &toon_report["coverage"];
    let toon_rejections = toon_coverage["rows"][0]["identity_rejections"]
        .as_array()
        .ok_or_else(|| {
            io::Error::other(format!(
                "CLI TOON omitted identity rejection rows: {toon_report}"
            ))
        })?;
    if toon_coverage["rows"][0]["omitted"] != 2
        || toon_rejections.len() != 6
        || toon_rejections != identity_rejections
    {
        return Err(io::Error::other(format!(
            "CLI TOON identity rejection detail did not match JSON: {toon_report}"
        ))
        .into());
    }
    if toon_text.contains("LeakedIdentity") {
        return Err(io::Error::other("CLI TOON serialized the rejected raw identity value").into());
    }

    let messages = vec![
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"identity-rejection-e2e","version":"0.1.0"}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}"#.to_string(),
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "atlas_health",
                "arguments": {
                    "coverage": true,
                    "path_prefix": relative_path,
                    "limit": 10
                }
            }
        })
        .to_string(),
    ];
    let executable = assert_cmd::cargo::cargo_bin("projectatlas");
    let stdout = run_mcp_stdio(
        &executable,
        &repo,
        &[
            "--db".to_string(),
            db.display().to_string(),
            "mcp".to_string(),
        ],
        &messages,
    )?;
    let mcp_text = mcp_tool_text(&stdout, 2)?;
    let mcp_report: Value = toon_format::decode_default(&mcp_text)?;
    let mcp_coverage = &mcp_report["coverage"];
    let mcp_rejections = mcp_coverage["rows"][0]["identity_rejections"]
        .as_array()
        .ok_or_else(|| io::Error::other("MCP coverage omitted identity rejection rows"))?;
    if mcp_coverage["rows"][0]["omitted"] != 2
        || mcp_rejections.len() != 6
        || mcp_rejections != identity_rejections
        || mcp_coverage["rows"][0]["reason"]
            != "parser does not prove complete relationship coverage"
    {
        return Err(io::Error::other(format!(
            "MCP coverage identity rejection detail did not match JSON: {mcp_report}"
        ))
        .into());
    }
    if mcp_text.contains("LeakedIdentity") {
        return Err(
            io::Error::other("MCP coverage serialized the rejected raw identity value").into(),
        );
    }
    Ok(())
}

#[test]
fn bounded_identity_rejection_coverage_stays_accessible_across_cli_and_mcp()
-> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir_all(repo.join(SRC_DIR_NAME))?;
    fs::write(
        repo.join("Cargo.toml"),
        "[package]\nname = \"bounded-identity-coverage\"\nversion = \"0.1.0\"\n",
    )?;
    let long_path = (0..4)
        .map(|_| "segment".repeat(7))
        .collect::<Vec<_>>()
        .join("/");
    let relative_path = format!("src/{long_path}/bounded_identity_coverage.ts");
    let later_relative_path = "src/later_identity_coverage.ts".to_string();
    fs::create_dir_all(
        repo.join(
            Path::new(&relative_path)
                .parent()
                .ok_or_else(|| io::Error::other("bounded coverage path has no parent"))?,
        ),
    )?;
    fs::write(
        repo.join(&relative_path),
        "export function bounded_identity_coverage() {}\n",
    )?;
    fs::write(
        repo.join(&later_relative_path),
        "export function later_identity_coverage() {}\n",
    )?;
    let db = temp.path().join("projectatlas.db");
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["init", "--no-scan"])
        .assert()
        .success();
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .assert()
        .success();

    let mut store = AtlasStore::open(&db)?;
    let project = store
        .project_instance_id()?
        .ok_or_else(|| io::Error::other("bounded coverage project identity is missing"))?;
    let current = store
        .index_publication()?
        .ok_or_else(|| io::Error::other("bounded coverage publication is missing"))?;
    let fingerprint = current
        .contract_fingerprint
        .clone()
        .ok_or_else(|| io::Error::other("bounded coverage fingerprint is missing"))?;
    let generation = current
        .generation
        .checked_next()
        .ok_or_else(|| io::Error::other("bounded coverage generation overflow"))?;
    let path = RepositoryNodePath::new(Path::new(&relative_path))?;
    let later_path = RepositoryNodePath::new(Path::new(&later_relative_path))?;
    let coverage = CoverageRecord::new(
        CoverageScope::Path { path: path.clone() },
        None,
        CoverageState::Partial,
        10_000,
        10_000,
        generation,
        Some(GraphIdentityText::new("bounded identity details")?),
        None,
    )?;
    let later_coverage = CoverageRecord::new(
        CoverageScope::Path {
            path: later_path.clone(),
        },
        None,
        CoverageState::Partial,
        1,
        1,
        generation,
        Some(GraphIdentityText::new("bounded identity details evicted")?),
        Some(GraphLimitKind::Rows),
    )?;
    let later_documents_coverage = CoverageRecord::new(
        CoverageScope::Path {
            path: later_path.clone(),
        },
        Some(GraphRelationKind::Extended(ExtendedRelationKind::Documents)),
        CoverageState::Partial,
        1,
        1,
        generation,
        Some(GraphIdentityText::new("bounded identity details evicted")?),
        None,
    )?;
    let rejections = (0..GraphLimits::MAX_ROWS)
        .map(|fact_index| {
            Ok(GraphIdentityRejection {
                path: path.clone(),
                span: SourceSpan::new(fact_index + 1, 0, fact_index + 1, 1)?,
                parser: ParserKind::TreeSitter,
                field: GraphIdentityField::Symbol,
                reason: GraphIdentityRejectionReason::Empty,
                fact_index: u64::from(fact_index),
            })
        })
        .collect::<Result<Vec<_>, projectatlas_core::graph::GraphContractError>>()?;
    let nodes = store
        .load_nodes()?
        .into_iter()
        .map(|node| node.node)
        .collect::<Vec<_>>();
    {
        let mut publication = store.begin_index_publication(&fingerprint)?;
        publication.begin_scan_replacement()?;
        publication.upsert_scan_node_batch(&nodes)?;
        publication.finish_scan_replacement()?;
        publication.replace_symbol_graph(&SymbolGraph {
            path: later_path.as_str().to_string(),
            language: Some("typescript".to_string()),
            parser: ParserKind::Structural,
            symbols: Vec::new(),
            relations: Vec::new(),
        })?;
        publication.replace_repository_graph(
            project,
            &[],
            &[],
            &[],
            &[coverage, later_coverage, later_documents_coverage],
        )?;
        publication.replace_graph_identity_rejections(project, &rejections)?;
        publication.complete()?;
    }
    drop(store);

    let json_output = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args([
            "health-check",
            "--coverage",
            "--path-prefix",
            &relative_path,
            "--limit",
            "1",
        ])
        .output()?;
    if !json_output.status.success() {
        return Err(io::Error::other(format!(
            "bounded JSON coverage failed: {}",
            String::from_utf8_lossy(&json_output.stderr)
        ))
        .into());
    }
    let json_report: Value = serde_json::from_slice(&json_output.stdout)?;
    let json_rejections = json_report["rows"][0]["identity_rejections"]
        .as_array()
        .ok_or_else(|| io::Error::other("bounded JSON coverage omitted rejection details"))?;
    if json_rejections.len() != 200
        || json_report["identity_rejections_truncated"] != true
        || json_report["identity_rejections_limit"] != 200
        || json_report["output_bytes"] != json_output.stdout.len()
        || json_output.stdout.len() > GraphLimits::MAX_OUTPUT_BYTES as usize
    {
        return Err(io::Error::other(format!(
            "bounded JSON coverage was not truthful or exceeded its output bound: {json_report}"
        ))
        .into());
    }

    let later_json_output = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args([
            "health-check",
            "--coverage",
            "--path-prefix",
            &later_relative_path,
            "--relation",
            "documents",
            "--reason",
            "bounded identity details evicted",
            "--limit",
            "1",
        ])
        .output()?;
    if !later_json_output.status.success() {
        return Err(io::Error::other(format!(
            "publication-cap JSON coverage failed: {}",
            String::from_utf8_lossy(&later_json_output.stderr)
        ))
        .into());
    }
    let later_json_report: Value = serde_json::from_slice(&later_json_output.stdout)?;
    let later_json_has_rejections = later_json_report["rows"][0]["identity_rejections"]
        .as_array()
        .is_some_and(|rows| !rows.is_empty());
    if later_json_has_rejections
        || later_json_report["identity_rejections_truncated"] != true
        || later_json_report["identity_rejections_limit"] != 200
        || later_json_report["output_bytes"] != later_json_output.stdout.len()
        || later_json_output.stdout.len() > GraphLimits::MAX_OUTPUT_BYTES as usize
    {
        return Err(io::Error::other(format!(
            "publication-cap JSON coverage was not truthful: {later_json_report}"
        ))
        .into());
    }

    let toon_output = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("toon")
        .arg("--db")
        .arg(&db)
        .args([
            "health-check",
            "--coverage",
            "--path-prefix",
            &relative_path,
            "--limit",
            "1",
        ])
        .output()?;
    if !toon_output.status.success() {
        return Err(io::Error::other(format!(
            "bounded TOON coverage failed: {}",
            String::from_utf8_lossy(&toon_output.stderr)
        ))
        .into());
    }

    let later_toon_output = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("toon")
        .arg("--db")
        .arg(&db)
        .args([
            "health-check",
            "--coverage",
            "--path-prefix",
            &later_relative_path,
            "--relation",
            "documents",
            "--reason",
            "bounded identity details evicted",
            "--limit",
            "1",
        ])
        .output()?;
    if !later_toon_output.status.success() {
        return Err(io::Error::other(format!(
            "publication-cap TOON coverage failed: {}",
            String::from_utf8_lossy(&later_toon_output.stderr)
        ))
        .into());
    }
    let later_toon_text = String::from_utf8(later_toon_output.stdout)?;
    let later_toon_report: Value = toon_format::decode_default(&later_toon_text)?;
    let later_toon_has_rejections = later_toon_report["coverage"]["rows"][0]
        .get("identity_rejections")
        .and_then(Value::as_array)
        .is_some_and(|rows| !rows.is_empty());
    if later_toon_has_rejections
        || later_toon_report["coverage"]["identity_rejections_truncated"] != true
        || later_toon_report["coverage"]["identity_rejections_limit"] != 200
        || later_toon_report["coverage"]["output_bytes"] != later_toon_text.len()
        || later_toon_text.len() > GraphLimits::MAX_OUTPUT_BYTES as usize
    {
        return Err(io::Error::other(format!(
            "publication-cap TOON coverage was not truthful: {later_toon_report}"
        ))
        .into());
    }
    let toon_text = String::from_utf8(toon_output.stdout)?;
    let toon_report: Value = toon_format::decode_default(&toon_text)?;
    let toon_rejections = toon_report["coverage"]["rows"][0]["identity_rejections"]
        .as_array()
        .ok_or_else(|| io::Error::other("bounded TOON coverage omitted rejection details"))?;
    if toon_rejections.len() != 200
        || toon_report["coverage"]["identity_rejections_truncated"] != true
        || toon_report["coverage"]["identity_rejections_limit"] != 200
        || toon_report["coverage"]["output_bytes"] != toon_text.len()
        || toon_text.len() > GraphLimits::MAX_OUTPUT_BYTES as usize
    {
        return Err(io::Error::other(format!(
            "bounded TOON coverage was not truthful or exceeded its output bound: {toon_report}"
        ))
        .into());
    }

    let messages = vec![
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"bounded-identity-coverage-e2e","version":"0.1.0"}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}"#.to_string(),
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "atlas_health",
                "arguments": {
                    "coverage": true,
                    "path_prefix": relative_path,
                    "limit": 1
                }
            }
        })
        .to_string(),
    ];
    let executable = assert_cmd::cargo::cargo_bin("projectatlas");
    let mcp_stdout = run_mcp_stdio(
        &executable,
        &repo,
        &[
            "--db".to_string(),
            db.display().to_string(),
            "mcp".to_string(),
        ],
        &messages,
    )?;
    let mcp_text = mcp_tool_text(&mcp_stdout, 2)?;
    let mcp_report: Value = toon_format::decode_default(&mcp_text)?;
    let mcp_rejections = mcp_report["coverage"]["rows"][0]["identity_rejections"]
        .as_array()
        .ok_or_else(|| io::Error::other("bounded MCP coverage omitted rejection details"))?;
    if mcp_rejections.len() != 200
        || mcp_report["coverage"]["identity_rejections_truncated"] != true
        || mcp_report["coverage"]["identity_rejections_limit"] != 200
        || mcp_report["coverage"]["output_bytes"] != mcp_text.len()
        || mcp_text.len() > GraphLimits::MAX_OUTPUT_BYTES as usize
    {
        return Err(io::Error::other(format!(
            "bounded MCP coverage was not truthful or exceeded its output bound: {mcp_report}"
        ))
        .into());
    }

    let later_messages = vec![
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"publication-cap-coverage-e2e","version":"0.1.0"}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}"#.to_string(),
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "atlas_health",
                "arguments": {
                    "coverage": true,
                    "path_prefix": later_relative_path,
                    "relation": "documents",
                    "reason": "bounded identity details evicted",
                    "limit": 1
                }
            }
        })
        .to_string(),
    ];
    let later_mcp_stdout = run_mcp_stdio(
        &executable,
        &repo,
        &[
            "--db".to_string(),
            db.display().to_string(),
            "mcp".to_string(),
        ],
        &later_messages,
    )?;
    let later_mcp_text = mcp_tool_text(&later_mcp_stdout, 2)?;
    let later_mcp_report: Value = toon_format::decode_default(&later_mcp_text)?;
    let later_mcp_has_rejections = later_mcp_report["coverage"]["rows"][0]["identity_rejections"]
        .as_array()
        .is_some_and(|rows| !rows.is_empty());
    if later_mcp_has_rejections
        || later_mcp_report["coverage"]["identity_rejections_truncated"] != true
        || later_mcp_report["coverage"]["identity_rejections_limit"] != 200
        || later_mcp_report["coverage"]["output_bytes"] != later_mcp_text.len()
        || later_mcp_text.len() > GraphLimits::MAX_OUTPUT_BYTES as usize
    {
        return Err(io::Error::other(format!(
            "publication-cap MCP coverage was not truthful: {later_mcp_report}"
        ))
        .into());
    }
    Ok(())
}

fn assert_identity_relation_surfaces(
    repo: &Path,
    db: &Path,
    caller_path: &str,
) -> Result<(), Box<dyn Error>> {
    let raw_identity = "%LeakedIdentity%";
    let connection = Connection::open(db)?;
    for (label, query) in [
        (
            "symbols",
            "SELECT COUNT(*) FROM symbols WHERE name LIKE ?1 OR signature LIKE ?1 OR parent LIKE ?1",
        ),
        (
            "symbol_relations",
            "SELECT COUNT(*) FROM symbol_relations WHERE source_name LIKE ?1 OR target_name LIKE ?1 OR context LIKE ?1",
        ),
        (
            "summaries",
            "SELECT COUNT(*) FROM summaries WHERE summary LIKE ?1",
        ),
    ] {
        let count: i64 = connection.query_row(query, [raw_identity], |row| row.get(0))?;
        if count != 0 {
            return Err(io::Error::other(format!(
                "rejected raw identity survived in {label}: count={count}"
            ))
            .into());
        }
    }
    drop(connection);

    let detailed = Command::cargo_bin("projectatlas")?
        .current_dir(repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args([
            "--format",
            "json",
            "--db",
            &db.display().to_string(),
            "symbols",
            "relations",
            "--view",
            "detailed",
            "--file",
            caller_path,
            "--relation",
            "imports",
            "--direction",
            "outbound",
            "--limit",
            "10",
        ])
        .output()?;
    if !detailed.status.success() {
        return Err(io::Error::other(format!(
            "detailed identity relation CLI failed: {}",
            String::from_utf8_lossy(&detailed.stderr)
        ))
        .into());
    }
    let detailed_report: Value = serde_json::from_slice(&detailed.stdout)?;
    if detailed_report["symbol_relations"]["returned"] != 1
        || detailed_report.to_string().contains("LeakedIdentity")
        || !detailed_report.to_string().contains("worker")
    {
        return Err(io::Error::other(format!(
            "detailed identity relation CLI lost the valid worker import: {detailed_report}"
        ))
        .into());
    }

    for format in ["json", "toon"] {
        let output = Command::cargo_bin("projectatlas")?
            .current_dir(repo)
            .env("PROJECTATLAS_NO_TELEMETRY", "1")
            .args([
                "--format",
                format,
                "--db",
                &db.display().to_string(),
                "symbols",
                "relations",
                "--view",
                "legacy",
                "--file",
                caller_path,
                "--limit",
                "10",
            ])
            .output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "legacy {format} identity relation CLI failed: {}",
                String::from_utf8_lossy(&output.stderr)
            ))
            .into());
        }
        let text = String::from_utf8_lossy(&output.stdout);
        if text.contains("LeakedIdentity") || !text.contains("worker") {
            return Err(io::Error::other(format!(
                "legacy {format} identity relation CLI exposed or lost identities: {text}"
            ))
            .into());
        }
    }

    let executable = assert_cmd::cargo::cargo_bin("projectatlas");
    for (label, view) in [("legacy", Some("legacy")), ("default", None)] {
        let mut arguments = serde_json::json!({
            "file": caller_path,
            "relation": "imports",
            "direction": "outbound",
            "limit": 10
        });
        if let Some(view) = view {
            arguments["view"] = serde_json::json!(view);
            let object = arguments
                .as_object_mut()
                .ok_or_else(|| io::Error::other("relation arguments are not an object"))?;
            object.remove("relation");
            object.remove("direction");
        }
        let messages = vec![
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"identity-relation-e2e","version":"0.1.0"}}}"#.to_string(),
            r#"{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}"#.to_string(),
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "atlas_symbol_relations",
                    "arguments": arguments
                }
            })
            .to_string(),
        ];
        let stdout = run_mcp_stdio(
            &executable,
            repo,
            &[
                "--db".to_string(),
                db.display().to_string(),
                "mcp".to_string(),
            ],
            &messages,
        )?;
        let mcp_relations_text = mcp_tool_text(&stdout, 2)?;
        let mcp_relations: Value = toon_format::decode_default(&mcp_relations_text)?;
        if view.is_none() {
            require_json_usize(&mcp_relations, &["symbol_relations", "returned"], 1)?;
            require_json_string(
                &mcp_relations,
                &["symbol_relations", "rows", "0", "relation", "kind", "value"],
                "imports",
            )?;
            if mcp_relations_text.contains("LeakedIdentity")
                || !mcp_relations_text.contains("worker")
            {
                return Err(io::Error::other(format!(
                    "MCP default detailed relation surface exposed or lost identities: {mcp_relations}"
                ))
                .into());
            }
            continue;
        }
        let rows = mcp_relations["symbol_relations"]
            .as_array()
            .ok_or_else(|| io::Error::other(format!(
                "MCP {label} relation surface omitted its structured symbol_relations rows: {mcp_relations}"
            )))?;
        if rows.iter().filter(|row| row["kind"] == "imports").count() != 1
            || mcp_relations.to_string().contains("LeakedIdentity")
            || !rows.iter().any(|row| {
                row["kind"] == "imports"
                    && row["target"]
                        .as_str()
                        .is_some_and(|target| target.contains("worker"))
            })
        {
            return Err(io::Error::other(format!(
                "MCP {label} identity relation surface lost the valid worker import: {mcp_relations}"
            ))
            .into());
        }
    }
    Ok(())
}

fn assert_identity_navigation_survives_invalid_siblings(
    db: &Path,
    caller_path: &str,
) -> Result<(), Box<dyn Error>> {
    let require = |condition: bool, message: &str| -> Result<(), Box<dyn Error>> {
        if condition {
            Ok(())
        } else {
            Err(io::Error::other(message).into())
        }
    };
    let store = AtlasStore::open(db)?;
    let project = store
        .project_instance_id()?
        .ok_or_else(|| io::Error::other("identity navigation project identity missing"))?;
    let caller_path = RepositoryNodePath::new(Path::new(caller_path))?;
    let worker_path = RepositoryNodePath::new(Path::new("src/worker.ts"))?;
    let caller_entities = store.repository_graph_entities_by_path(project, &caller_path, 100)?;
    let worker_entities = store.repository_graph_entities_by_path(project, &worker_path, 100)?;
    require(
        !caller_entities.truncated && !worker_entities.truncated,
        "identity navigation entity snapshot was truncated",
    )?;
    require(
        caller_entities.rows.iter().any(|entity| {
            matches!(
                entity.selector(),
                EntitySelector::Symbol { symbol } if symbol.name.as_str() == "caller"
            )
        }),
        "valid caller export was dropped beside invalid imports",
    )?;
    require(
        worker_entities.rows.iter().any(|entity| {
            matches!(
                entity.selector(),
                EntitySelector::Symbol { symbol } if symbol.name.as_str() == "run"
            )
        }),
        "valid worker.run export was dropped beside invalid imports",
    )?;
    let caller_export_path = caller_path.as_str().to_owned();
    let worker_export_path = worker_path.as_str().to_owned();
    let caller_exports = store.repository_export_keys_for_paths(
        project,
        std::slice::from_ref(&caller_export_path),
        100,
    )?;
    let worker_exports = store.repository_export_keys_for_paths(
        project,
        std::slice::from_ref(&worker_export_path),
        100,
    )?;
    require(
        !caller_exports.truncated
            && !worker_exports.truncated
            && !caller_exports.rows.is_empty()
            && !worker_exports.rows.is_empty(),
        "valid caller/run resolution exports were dropped beside invalid imports",
    )?;

    let imports = store.repository_graph_relation_rows(
        RepositoryGraphRelationQuery::Family {
            relation: GraphRelationKind::Legacy(RelationKind::Imports),
        },
        100,
        None,
    )?;
    require(
        !imports.truncated
            && imports.rows.iter().any(|row| {
                matches!(row.source.selector(), EntitySelector::File { path } if path.as_str() == caller_path.as_str())
                    && matches!(
                        row.target.as_ref().map(GraphEntity::selector),
                        Some(EntitySelector::File { path }) if path.as_str() == worker_path.as_str()
                    )
                    && matches!(row.relation.resolution(), RelationResolution::Resolved { .. })
            }),
        "valid ./worker import relation was dropped or unresolved",
    )?;

    let calls = store.repository_graph_relation_rows(
        RepositoryGraphRelationQuery::Family {
            relation: GraphRelationKind::Legacy(RelationKind::Calls),
        },
        100,
        None,
    )?;
    require(
        !calls.truncated
            && calls.rows.iter().any(|row| {
                (matches!(row.source.selector(), EntitySelector::File { path } if path.as_str() == caller_path.as_str())
                    || matches!(
                        row.source.selector(),
                        EntitySelector::Symbol { symbol }
                            if symbol.file.as_str() == caller_path.as_str()
                    ))
                    && matches!(
                        row.target.as_ref().map(GraphEntity::selector),
                        Some(EntitySelector::Symbol { symbol })
                            if symbol.file.as_str() == worker_path.as_str()
                                && symbol.name.as_str() == "run"
                    )
                    && matches!(row.relation.resolution(), RelationResolution::Resolved { .. })
            }),
        "valid caller -> worker.run call was dropped or unresolved",
    )?;
    Ok(())
}

#[test]
fn csharp_symbol_identity_boundary_preserves_full_and_incremental_publication()
-> Result<(), Box<dyn Error>> {
    const REGISTRY_PATH: &str = "src/registry.cs";
    const UNRELATED_PATH: &str = "src/unrelated.rs";
    const GRAPH_IDENTITY_BYTES: usize = 4_096;
    const LEGACY_DECLARATION_BYTES: usize = 4_090;

    let declaration = |entry_count: usize, padding: &str| -> Result<String, std::fmt::Error> {
        let mut entries = String::new();
        for index in 0..entry_count {
            writeln!(entries, "        [\"k{index:03}\"]=\"v\",")?;
        }
        Ok(format!(
            "    public static readonly Dictionary<string, string> D = new()\n    {{\n        /*{padding}*/\n{entries}    }};\n"
        ))
    };
    let compact_bytes = |value: &str| {
        value
            .split_whitespace()
            .enumerate()
            .map(|(index, token)| token.len() + usize::from(index > 0))
            .sum::<usize>()
    };
    let unpadded_declaration = declaration(224, "")?;
    let padding_bytes = LEGACY_DECLARATION_BYTES
        .checked_sub(compact_bytes(&unpadded_declaration))
        .ok_or_else(|| io::Error::other("C# boundary fixture exceeded its target size"))?;
    let padding = "x".repeat(padding_bytes);
    let overbound_parent = "P".repeat(GRAPH_IDENTITY_BYTES + 1);
    let registry_source = |entry_count: usize| -> Result<String, std::fmt::Error> {
        Ok(format!(
            "using System.Collections.Generic;\n\npublic class {overbound_parent}\n{{\n    public void Retained() {{}}\n}}\n\npublic class Registry\n{{\n{}    public int Sibling = 1;\n}}\n",
            declaration(entry_count, &padding)?,
        ))
    };
    let source_224 = registry_source(224)?;
    let source_225 = registry_source(225)?;
    let declaration_224 = declaration(224, &padding)?;
    let declaration_225 = declaration(225, &padding)?;
    if compact_bytes(&declaration_224) != LEGACY_DECLARATION_BYTES
        || compact_bytes(&declaration_225) <= GRAPH_IDENTITY_BYTES
    {
        return Err(io::Error::other(format!(
            "C# fixture did not cross the graph identity boundary: 224={}, 225={}, limit={}",
            compact_bytes(&declaration_224),
            compact_bytes(&declaration_225),
            GRAPH_IDENTITY_BYTES
        ))
        .into());
    }

    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    let db = temp.path().join("csharp-symbol-identity-boundary.db");
    fs::create_dir_all(repo.join(SRC_DIR_NAME))?;
    fs::write(repo.join(".gitignore"), ".projectatlas/\n")?;
    let registry = repo.join(REGISTRY_PATH);
    fs::write(&registry, source_224)?;
    fs::write(
        repo.join(UNRELATED_PATH),
        "pub fn retained_entry() -> u32 { retained_helper() }\nfn retained_helper() -> u32 { 7 }\n",
    )?;

    let assert_published_facts = |snapshot: &DerivedResultSnapshot| -> Result<(), Box<dyn Error>> {
        let registry_symbols = snapshot
            .symbols
            .iter()
            .filter(|symbol| symbol.path == REGISTRY_PATH)
            .collect::<Vec<_>>();
        if !registry_symbols
            .iter()
            .any(|symbol| symbol.name == "D" && symbol.kind == SymbolKind::Value)
            || !registry_symbols
                .iter()
                .any(|symbol| symbol.name == "Sibling")
        {
            return Err(io::Error::other(format!(
                "C# publication omitted D or its valid sibling: {registry_symbols:#?}"
            ))
            .into());
        }
        if registry_symbols.iter().any(|symbol| {
            symbol.name.contains("Dictionary")
                || symbol.name.contains('=')
                || symbol.name == overbound_parent
        }) {
            return Err(
                io::Error::other("invalid C# declaration identity reached publication").into(),
            );
        }
        if !registry_symbols
            .iter()
            .any(|symbol| symbol.name == "Retained" && symbol.parent.is_none())
        {
            return Err(io::Error::other(
                "valid C# child was not retained without its invalid parent",
            )
            .into());
        }
        if !snapshot
            .symbols
            .iter()
            .any(|symbol| symbol.path == UNRELATED_PATH && symbol.name == "retained_entry")
            || !snapshot
                .symbols
                .iter()
                .any(|symbol| symbol.path == UNRELATED_PATH && symbol.name == "retained_helper")
            || !snapshot.symbol_relations.iter().any(|relation| {
                relation.path == UNRELATED_PATH
                    && relation.source_name == "retained_entry"
                    && relation.target_name == "retained_helper"
                    && relation.kind == RelationKind::Calls
            })
        {
            return Err(io::Error::other(
                "publication omitted unrelated Rust symbols or their call relation",
            )
            .into());
        }
        Ok(())
    };

    run_scan(&repo, &db)?;
    let first_publication = AtlasStore::open_read_only(&db)?
        .index_publication()?
        .ok_or_else(|| io::Error::other("initial C# publication missing"))?;
    let initial_snapshot = derived_result_snapshot(&db)?;
    assert_published_facts(&initial_snapshot)?;
    let unrelated_symbols = initial_snapshot
        .symbols
        .iter()
        .filter(|symbol| symbol.path == UNRELATED_PATH)
        .cloned()
        .collect::<Vec<_>>();
    let unrelated_relations = initial_snapshot
        .symbol_relations
        .iter()
        .filter(|relation| relation.path == UNRELATED_PATH)
        .cloned()
        .collect::<Vec<_>>();

    fs::write(&registry, source_225)?;
    run_watch_once(&repo, &db)?;
    let refreshed_publication = AtlasStore::open_read_only(&db)?
        .index_publication()?
        .ok_or_else(|| io::Error::other("incremental C# publication missing"))?;
    if refreshed_publication.generation <= first_publication.generation {
        return Err(io::Error::other("C# boundary edit did not publish a new generation").into());
    }
    let refreshed_snapshot = derived_result_snapshot(&db)?;
    assert_published_facts(&refreshed_snapshot)?;
    if refreshed_snapshot
        .symbols
        .iter()
        .filter(|symbol| symbol.path == UNRELATED_PATH)
        .cloned()
        .collect::<Vec<_>>()
        != unrelated_symbols
        || refreshed_snapshot
            .symbol_relations
            .iter()
            .filter(|relation| relation.path == UNRELATED_PATH)
            .cloned()
            .collect::<Vec<_>>()
            != unrelated_relations
    {
        return Err(io::Error::other(
            "incremental C# publication changed unrelated Rust graph facts",
        )
        .into());
    }
    let listed_symbols = run_packaged_cli_json(
        &mcp_contract_executable(),
        &repo,
        &db,
        &["symbols", "list", "--file", REGISTRY_PATH, "--limit", "20"],
    )?;
    if !listed_symbols
        .as_array()
        .is_some_and(|symbols| symbols.iter().any(|symbol| symbol["name"] == "D"))
    {
        return Err(io::Error::other(format!(
            "CLI navigation did not return the exact D identity: {listed_symbols}"
        ))
        .into());
    }
    assert_clean_scan_convergence(&repo, &db, temp.path(), "csharp-symbol-identity-boundary")?;

    let before_failed_publication = AtlasStore::open_read_only(&db)?
        .index_publication()?
        .ok_or_else(|| io::Error::other("publication missing before failed C# refresh"))?;
    let before_failed_snapshot = derived_result_snapshot(&db)?;
    fs::write(&registry, registry_source(226)?)?;
    Command::new(mcp_contract_executable())
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["watch", ".", "--once", "--timeout-seconds", "0"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("index work deadline was reached"));
    let after_failed_publication = AtlasStore::open_read_only(&db)?
        .index_publication()?
        .ok_or_else(|| io::Error::other("publication missing after failed C# refresh"))?;
    if after_failed_publication != before_failed_publication
        || derived_result_snapshot(&db)? != before_failed_snapshot
    {
        return Err(io::Error::other("failed C# refresh changed the complete publication").into());
    }
    Ok(())
}

#[test]
fn deep_qualified_symbol_parents_preserve_full_and_incremental_publication()
-> Result<(), Box<dyn Error>> {
    const DEEP_PATH: &str = "src/deep.rs";
    const UNRELATED_PATH: &str = "src/unrelated.rs";

    let nested_source = |depth: usize| -> Result<String, std::fmt::Error> {
        let mut source = String::new();
        for index in 0..depth {
            let name = format!("scope{index:02}{}", "x".repeat(233));
            writeln!(source, "mod {name} {{")?;
        }
        source.push_str("pub fn deep_marker() {}\n");
        for _ in 0..depth {
            source.push_str("}\n");
        }
        Ok(source)
    };
    let assert_deep_publication = |snapshot: &DerivedResultSnapshot| -> Result<(), Box<dyn Error>> {
        if !snapshot
            .symbols
            .iter()
            .any(|symbol| symbol.path == DEEP_PATH && symbol.name == "deep_marker")
        {
            return Err(io::Error::other("deep Rust marker was not published").into());
        }
        if !snapshot.graph_entities.iter().any(|entity| {
            entity.contains("deep_marker") && entity.contains("@projectatlas.scope.v1:")
        }) {
            return Err(io::Error::other(
                "deep Rust marker did not receive a bounded qualified graph parent",
            )
            .into());
        }
        Ok(())
    };

    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    let database = temp.path().join("deep-qualified-symbol-parents.db");
    fs::create_dir_all(repo.join(SRC_DIR_NAME))?;
    fs::write(repo.join(".gitignore"), ".projectatlas/\n")?;
    let deep = repo.join(DEEP_PATH);
    fs::write(&deep, nested_source(18)?)?;
    fs::write(
        repo.join(UNRELATED_PATH),
        "pub fn retained_entry() -> u32 { retained_helper() }\nfn retained_helper() -> u32 { 7 }\n",
    )?;

    run_scan(&repo, &database)?;
    let initial_publication = AtlasStore::open_read_only(&database)?
        .index_publication()?
        .ok_or_else(|| io::Error::other("initial deep publication missing"))?;
    let initial = derived_result_snapshot(&database)?;
    assert_deep_publication(&initial)?;
    let unrelated_symbols = initial
        .symbols
        .iter()
        .filter(|symbol| symbol.path == UNRELATED_PATH)
        .cloned()
        .collect::<Vec<_>>();
    let unrelated_relations = initial
        .symbol_relations
        .iter()
        .filter(|relation| relation.path == UNRELATED_PATH)
        .cloned()
        .collect::<Vec<_>>();

    fs::write(&deep, nested_source(19)?)?;
    run_watch_once(&repo, &database)?;
    let refreshed_publication = AtlasStore::open_read_only(&database)?
        .index_publication()?
        .ok_or_else(|| io::Error::other("incremental deep publication missing"))?;
    if refreshed_publication.generation <= initial_publication.generation {
        return Err(io::Error::other("deep-scope edit did not publish a new generation").into());
    }
    let refreshed = derived_result_snapshot(&database)?;
    assert_deep_publication(&refreshed)?;
    if refreshed
        .symbols
        .iter()
        .filter(|symbol| symbol.path == UNRELATED_PATH)
        .cloned()
        .collect::<Vec<_>>()
        != unrelated_symbols
        || refreshed
            .symbol_relations
            .iter()
            .filter(|relation| relation.path == UNRELATED_PATH)
            .cloned()
            .collect::<Vec<_>>()
            != unrelated_relations
    {
        return Err(io::Error::other(
            "deep-scope incremental publication changed unrelated graph facts",
        )
        .into());
    }
    let listed = run_packaged_cli_json(
        &mcp_contract_executable(),
        &repo,
        &database,
        &["symbols", "list", "--file", DEEP_PATH, "--limit", "50"],
    )?;
    if !listed
        .as_array()
        .is_some_and(|symbols| symbols.iter().any(|symbol| symbol["name"] == "deep_marker"))
    {
        return Err(io::Error::other("CLI navigation omitted the deep Rust marker").into());
    }
    assert_clean_scan_convergence(
        &repo,
        &database,
        temp.path(),
        "deep-qualified-symbol-parents",
    )
}

#[test]
fn partial_markdown_limit_persists_without_losing_complete_publication()
-> Result<(), Box<dyn Error>> {
    const DOCUMENT_PATH: &str = "docs/limited.md";

    let label = "l".repeat(projectatlas_symbols::MAX_MARKDOWN_LABEL_BYTES);
    let selector = format!(
        "src/{}.rs",
        "s".repeat(projectatlas_symbols::MAX_DOCUMENT_SELECTOR_BYTES - "src/".len() - ".rs".len())
    );
    let evidence_bytes = label.len() + selector.len();
    let limited_source = format!("[{label}]({selector})\n")
        .repeat(projectatlas_symbols::MAX_MARKDOWN_EVIDENCE_BYTES / evidence_bytes + 1);

    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    let database = temp.path().join("partial-markdown-limit.db");
    fs::create_dir_all(repo.join("docs"))?;
    fs::write(repo.join(".gitignore"), ".projectatlas/\n")?;
    let document = repo.join(DOCUMENT_PATH);
    fs::write(&document, &limited_source)?;

    let assert_partial_coverage = || -> Result<(), Box<dyn Error>> {
        let store = AtlasStore::open_read_only(&database)?;
        let publication = store
            .index_publication()?
            .ok_or_else(|| io::Error::other("Markdown publication missing"))?;
        let project = store
            .project_instance_id()?
            .ok_or_else(|| io::Error::other("Markdown project identity missing"))?;
        let coverage = store.repository_graph_coverage(
            project,
            &CoverageScope::Path {
                path: RepositoryNodePath::new(Path::new(DOCUMENT_PATH))?,
            },
            100,
        )?;
        if publication.state != projectatlas_db::IndexPublicationState::Complete
            || !coverage.rows.iter().any(|row| {
                row.state() == CoverageState::Partial
                    && row.reached_limit() == Some(GraphLimitKind::IntermediateBytes)
            })
        {
            return Err(io::Error::other(format!(
                "Markdown intermediate-byte coverage was not durably published: {coverage:?}"
            ))
            .into());
        }
        Ok(())
    };

    run_scan(&repo, &database)?;
    assert_partial_coverage()?;
    let before_failed_publication = AtlasStore::open_read_only(&database)?
        .index_publication()?
        .ok_or_else(|| io::Error::other("publication missing before failed Markdown refresh"))?;
    let before_failed_snapshot = derived_result_snapshot(&database)?;
    fs::write(
        &document,
        format!("{limited_source}\n[extra](missing.md)\n"),
    )?;
    Command::new(mcp_contract_executable())
        .current_dir(&repo)
        .arg("--db")
        .arg(&database)
        .args(["watch", ".", "--once", "--timeout-seconds", "0"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("index work deadline was reached"));
    let after_failed_publication = AtlasStore::open_read_only(&database)?
        .index_publication()?
        .ok_or_else(|| io::Error::other("publication missing after failed Markdown refresh"))?;
    if after_failed_publication != before_failed_publication
        || derived_result_snapshot(&database)? != before_failed_snapshot
    {
        return Err(io::Error::other(
            "failed Markdown refresh changed the last complete publication",
        )
        .into());
    }

    run_watch_once(&repo, &database)?;
    assert_partial_coverage()?;
    assert_clean_scan_convergence(&repo, &database, temp.path(), "partial-markdown-limit")
}

#[derive(Debug, Eq, PartialEq)]
struct DerivedResultSnapshot {
    nodes: Vec<String>,
    file_classifications: Vec<String>,
    unreviewed_purposes: BTreeMap<String, String>,
    texts: Vec<IndexedFileText>,
    parsers: Vec<String>,
    symbols: Vec<CodeSymbol>,
    symbol_relations: Vec<SymbolRelation>,
    graph_entities: BTreeSet<String>,
    graph_relations: BTreeSet<String>,
    graph_occurrences: BTreeSet<String>,
    graph_coverage: BTreeSet<String>,
    search_symbol_summaries: Vec<String>,
    resolution_keys: Vec<String>,
    entity_exports: Vec<String>,
    relation_dependencies: Vec<String>,
}

#[derive(Debug, Eq, PartialEq)]
struct InternalDerivedSnapshot {
    search_symbol_summaries: Vec<String>,
    resolution_keys: Vec<String>,
    entity_exports: Vec<String>,
    relation_dependencies: Vec<String>,
}

fn run_scan(repo: &Path, db: &Path) -> Result<(), Box<dyn Error>> {
    let output = Command::new(mcp_contract_executable())
        .current_dir(repo)
        .arg("--db")
        .arg(db)
        .args(["scan", "."])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "scan failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ))
        .into());
    }
    Ok(())
}

fn run_watch_once(repo: &Path, db: &Path) -> Result<(), Box<dyn Error>> {
    let _report = run_watch_once_report(repo, db)?;
    Ok(())
}

fn run_watch_once_report(repo: &Path, db: &Path) -> Result<String, Box<dyn Error>> {
    let output = Command::new(mcp_contract_executable())
        .current_dir(repo)
        .arg("--db")
        .arg(db)
        .args(["watch", ".", "--once"])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "watch --once failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ))
        .into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

fn assert_clean_scan_convergence(
    repo: &Path,
    incremental_db: &Path,
    scratch: &Path,
    checkpoint: &str,
) -> Result<(), Box<dyn Error>> {
    let clean_db = scratch.join(format!("clean-{checkpoint}.db"));
    run_scan(repo, &clean_db)?;
    let incremental = derived_result_snapshot(incremental_db)?;
    let mut clean = derived_result_snapshot(&clean_db)?;
    for path in authored_purpose_paths(incremental_db)? {
        clean.unreviewed_purposes.remove(&path);
    }
    if incremental != clean {
        return Err(io::Error::other(format!(
            "incremental results diverged from clean scan at {checkpoint}:\nincremental={incremental:#?}\nclean={clean:#?}"
        ))
        .into());
    }
    Ok(())
}

fn derived_result_snapshot(db: &Path) -> Result<DerivedResultSnapshot, Box<dyn Error>> {
    const GRAPH_ROW_LIMIT: u32 = 10_000;
    const GRAPH_OCCURRENCE_LIMIT: u32 = 1_024;
    let store = AtlasStore::open_read_only(db)?;
    let publication = store
        .index_publication()?
        .ok_or_else(|| io::Error::other("convergence publication missing"))?;
    let project = store
        .project_instance_id()?
        .ok_or_else(|| io::Error::other("convergence project identity missing"))?;
    let indexed_nodes = store.load_nodes()?;
    let file_paths = indexed_nodes
        .iter()
        .filter(|indexed| indexed.node.kind == NodeKind::File)
        .map(|indexed| indexed.node.path.clone())
        .collect::<Vec<_>>();
    let file_classifications = store
        .file_content_classifications_for_paths(&file_paths)?
        .into_iter()
        .map(|row| format!("{}:{}", row.path, row.classification.as_str()))
        .collect::<Vec<_>>();
    let mut nodes = Vec::with_capacity(indexed_nodes.len());
    let mut unreviewed_purposes = BTreeMap::new();
    let mut parsers = Vec::new();
    let mut graph_entities = BTreeSet::new();
    let mut graph_coverage = BTreeSet::new();
    let project_coverage =
        store.repository_graph_coverage(project, &CoverageScope::Project, GRAPH_ROW_LIMIT)?;
    if project_coverage.truncated {
        return Err(io::Error::other("project coverage snapshot was truncated").into());
    }
    for coverage in project_coverage.rows {
        if coverage.generation() != publication.generation {
            return Err(io::Error::other("project coverage used a mixed generation").into());
        }
        graph_coverage.insert(coverage_semantics(&coverage)?);
    }
    for indexed in &indexed_nodes {
        nodes.push(serde_json::to_string(&serde_json::json!({
            "path": indexed.node.path,
            "kind": indexed.node.kind,
            "parent_path": indexed.node.parent_path,
            "extension": indexed.node.extension,
            "language": indexed.node.language,
            "size_bytes": indexed.node.size_bytes,
            "content_hash": indexed.node.content_hash,
            "summary": indexed.summary,
        }))?);
        if matches!(
            indexed.purpose.source,
            PurposeSource::Missing | PurposeSource::Generated
        ) {
            unreviewed_purposes.insert(
                indexed.purpose.path.clone(),
                serde_json::to_string(&serde_json::json!({
                "purpose": indexed.purpose.purpose,
                "source": indexed.purpose.source,
                "status": indexed.purpose.status,
                }))?,
            );
        }
        if let Some(metadata) = store.load_source_parse_metadata(&indexed.node.path)? {
            parsers.push(serde_json::to_string(&metadata)?);
        }
        let path = RepositoryNodePath::new(Path::new(&indexed.node.path))?;
        let entities = store.repository_graph_entities_by_path(project, &path, GRAPH_ROW_LIMIT)?;
        if entities.truncated {
            return Err(io::Error::other("entity snapshot was truncated").into());
        }
        for entity in entities.rows {
            if entity.generation() != publication.generation {
                return Err(io::Error::other("entity snapshot used a mixed generation").into());
            }
            graph_entities.insert(serde_json::to_string(entity.selector())?);
        }
        let path_coverage = store.repository_graph_coverage(
            project,
            &CoverageScope::Path { path },
            GRAPH_ROW_LIMIT,
        )?;
        if path_coverage.truncated {
            return Err(io::Error::other("path coverage snapshot was truncated").into());
        }
        for coverage in path_coverage.rows {
            if coverage.generation() != publication.generation {
                return Err(io::Error::other("path coverage used a mixed generation").into());
            }
            graph_coverage.insert(coverage_semantics(&coverage)?);
        }
    }

    let mut graph_relations = BTreeSet::new();
    let mut graph_occurrences = BTreeSet::new();
    for family in GraphRelationKind::ALL {
        let relations = store.repository_graph_relation_rows(
            RepositoryGraphRelationQuery::Family { relation: family },
            GRAPH_ROW_LIMIT,
            None,
        )?;
        if relations.truncated {
            return Err(io::Error::other("relation snapshot was truncated").into());
        }
        for row in relations.rows {
            let relation = &row.relation;
            if relation.generation() != publication.generation {
                return Err(io::Error::other("relation snapshot used a mixed generation").into());
            }
            graph_entities.insert(serde_json::to_string(row.source.selector())?);
            if let Some(target) = &row.target {
                graph_entities.insert(serde_json::to_string(target.selector())?);
            }
            let semantics = relation_semantics(
                row.source.selector(),
                relation,
                row.document_unresolved_reason,
            )?;
            graph_relations.insert(semantics.clone());
            let occurrences =
                store.repository_graph_occurrences(relation, GRAPH_OCCURRENCE_LIMIT)?;
            if occurrences.truncated {
                return Err(io::Error::other("occurrence snapshot was truncated").into());
            }
            for occurrence in occurrences.rows {
                if occurrence.generation() != publication.generation {
                    return Err(
                        io::Error::other("occurrence snapshot used a mixed generation").into(),
                    );
                }
                let span = occurrence.span();
                graph_occurrences.insert(serde_json::to_string(&serde_json::json!({
                    "relation": semantics,
                    "file": occurrence.file().as_str(),
                    "start_line": span.start_line(),
                    "start_column": span.start_column(),
                    "end_line": span.end_line(),
                    "end_column": span.end_column(),
                }))?);
            }
        }
    }
    nodes.sort();
    parsers.sort();
    let graph_row_limit = usize::try_from(GRAPH_ROW_LIMIT)?;
    let symbols = store.load_symbols(None, None, graph_row_limit)?;
    if symbols.len() == graph_row_limit {
        return Err(io::Error::other("symbol snapshot reached its row ceiling").into());
    }
    let symbol_relations = store.load_symbol_relations(None, None, graph_row_limit)?;
    if symbol_relations.len() == graph_row_limit {
        return Err(io::Error::other("symbol-relation snapshot reached its row ceiling").into());
    }
    let project_hex = project.as_hex();
    let internal = internal_derived_snapshot(db, &project_hex)?;
    Ok(DerivedResultSnapshot {
        nodes,
        file_classifications,
        unreviewed_purposes,
        texts: store.load_file_texts_for_search(None, true)?,
        parsers,
        symbols,
        symbol_relations,
        graph_entities,
        graph_relations,
        graph_occurrences,
        graph_coverage,
        search_symbol_summaries: internal.search_symbol_summaries,
        resolution_keys: internal.resolution_keys,
        entity_exports: internal.entity_exports,
        relation_dependencies: internal.relation_dependencies,
    })
}

fn authored_purpose_paths(db: &Path) -> Result<BTreeSet<String>, Box<dyn Error>> {
    Ok(AtlasStore::open_read_only(db)?
        .load_nodes()?
        .into_iter()
        .filter(|indexed| {
            matches!(
                indexed.purpose.source,
                PurposeSource::Imported | PurposeSource::Agent
            )
        })
        .map(|indexed| indexed.node.path)
        .collect())
}

fn internal_derived_snapshot(
    db: &Path,
    project_hex: &str,
) -> Result<InternalDerivedSnapshot, Box<dyn Error>> {
    const ROW_LIMIT: usize = 4_096;
    const NORMALIZED_PROJECT: &str = "00000000000000000000000000000000";

    let connection = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let sql_limit = i64::try_from(ROW_LIMIT + 1)?;
    let search_symbol_summaries = {
        let mut statement = connection.prepare(
            "SELECT node.path, summary.summary_level, summary.subject, summary.summary
               FROM summaries AS summary
               JOIN nodes AS node ON node.id = summary.node_id
              WHERE node.exists_now = 1
                AND summary.summary_level = 'search'
                AND summary.subject = 'symbols'
              ORDER BY node.path
              LIMIT ?1",
        )?;
        let rows = statement.query_map([sql_limit], |row| {
            Ok(serde_json::json!({
                "path": row.get::<_, String>(0)?,
                "summary_level": row.get::<_, String>(1)?,
                "subject": row.get::<_, String>(2)?,
                "summary": row.get::<_, Option<String>>(3)?,
            })
            .to_string())
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    require_snapshot_below_limit(
        &search_symbol_summaries,
        ROW_LIMIT,
        "search symbol summaries",
    )?;

    let mut resolution_keys = Vec::new();
    {
        let mut statement = connection.prepare(
            "SELECT project_instance_id, resolution_domain, key_digest, canonical_identity
               FROM graph_resolution_keys
              ORDER BY resolution_domain, canonical_identity
              LIMIT ?1",
        )?;
        let mut rows = statement.query([sql_limit])?;
        while let Some(row) = rows.next()? {
            require_selected_project(row.get::<_, Vec<u8>>(0)?, project_hex)?;
            let domain = row.get::<_, String>(1)?;
            let digest = row.get::<_, Vec<u8>>(2)?;
            let canonical = row.get::<_, String>(3)?;
            require_canonical_digest("resolution key", &digest, &canonical)?;
            let normalized =
                normalize_project_witness(&canonical, project_hex, NORMALIZED_PROJECT)?;
            resolution_keys.push(
                serde_json::json!({
                    "project": NORMALIZED_PROJECT,
                    "resolution_domain": domain,
                    "key_digest": blake3::hash(normalized.as_bytes()).to_hex().to_string(),
                    "canonical_identity": normalized,
                })
                .to_string(),
            );
        }
    }
    require_snapshot_below_limit(&resolution_keys, ROW_LIMIT, "resolution keys")?;

    let mut entity_exports = Vec::new();
    {
        let mut statement = connection.prepare(
            "SELECT export.project_instance_id, export.entity_key, export.owner_path,
                    export.resolution_domain, export.key_digest,
                    entity.canonical_identity, resolution.canonical_identity
               FROM graph_entity_exports AS export
               JOIN graph_entities AS entity
                 ON entity.project_instance_id = export.project_instance_id
                AND entity.entity_key = export.entity_key
               JOIN graph_resolution_keys AS resolution
                 ON resolution.project_instance_id = export.project_instance_id
                AND resolution.resolution_domain = export.resolution_domain
                AND resolution.key_digest = export.key_digest
              ORDER BY export.owner_path, entity.canonical_identity,
                       export.resolution_domain, resolution.canonical_identity
              LIMIT ?1",
        )?;
        let mut rows = statement.query([sql_limit])?;
        while let Some(row) = rows.next()? {
            require_selected_project(row.get::<_, Vec<u8>>(0)?, project_hex)?;
            let entity_digest = row.get::<_, Vec<u8>>(1)?;
            let owner_path = row.get::<_, String>(2)?;
            let domain = row.get::<_, String>(3)?;
            let resolution_digest = row.get::<_, Vec<u8>>(4)?;
            let entity_canonical = row.get::<_, String>(5)?;
            let resolution_canonical = row.get::<_, String>(6)?;
            require_canonical_digest("export entity", &entity_digest, &entity_canonical)?;
            require_canonical_digest(
                "export resolution key",
                &resolution_digest,
                &resolution_canonical,
            )?;
            let entity =
                normalize_project_witness(&entity_canonical, project_hex, NORMALIZED_PROJECT)?;
            let resolution =
                normalize_project_witness(&resolution_canonical, project_hex, NORMALIZED_PROJECT)?;
            entity_exports.push(
                serde_json::json!({
                    "project": NORMALIZED_PROJECT,
                    "owner_path": owner_path,
                    "entity_key": blake3::hash(entity.as_bytes()).to_hex().to_string(),
                    "entity_canonical_identity": entity,
                    "resolution_domain": domain,
                    "key_digest": blake3::hash(resolution.as_bytes()).to_hex().to_string(),
                    "resolution_canonical_identity": resolution,
                })
                .to_string(),
            );
        }
    }
    require_snapshot_below_limit(&entity_exports, ROW_LIMIT, "entity exports")?;

    let mut relation_dependencies = Vec::new();
    {
        let mut statement = connection.prepare(
            "SELECT dependency.project_instance_id, dependency.relation_key,
                    dependency.owner_path, dependency.resolution_domain,
                    dependency.key_digest, relation.canonical_identity,
                    resolution.canonical_identity
               FROM graph_relation_dependencies AS dependency
               JOIN graph_relations AS relation
                 ON relation.project_instance_id = dependency.project_instance_id
                AND relation.relation_key = dependency.relation_key
               JOIN graph_resolution_keys AS resolution
                 ON resolution.project_instance_id = dependency.project_instance_id
                AND resolution.resolution_domain = dependency.resolution_domain
                AND resolution.key_digest = dependency.key_digest
              ORDER BY dependency.owner_path, relation.canonical_identity,
                       dependency.resolution_domain, resolution.canonical_identity
              LIMIT ?1",
        )?;
        let mut rows = statement.query([sql_limit])?;
        while let Some(row) = rows.next()? {
            require_selected_project(row.get::<_, Vec<u8>>(0)?, project_hex)?;
            let relation_digest = row.get::<_, Vec<u8>>(1)?;
            let owner_path = row.get::<_, String>(2)?;
            let domain = row.get::<_, String>(3)?;
            let resolution_digest = row.get::<_, Vec<u8>>(4)?;
            let relation_canonical = row.get::<_, String>(5)?;
            let resolution_canonical = row.get::<_, String>(6)?;
            require_canonical_digest("dependency relation", &relation_digest, &relation_canonical)?;
            require_canonical_digest(
                "dependency resolution key",
                &resolution_digest,
                &resolution_canonical,
            )?;
            let relation =
                normalize_project_witness(&relation_canonical, project_hex, NORMALIZED_PROJECT)?;
            let resolution =
                normalize_project_witness(&resolution_canonical, project_hex, NORMALIZED_PROJECT)?;
            relation_dependencies.push(
                serde_json::json!({
                    "project": NORMALIZED_PROJECT,
                    "owner_path": owner_path,
                    "relation_key": blake3::hash(relation.as_bytes()).to_hex().to_string(),
                    "relation_canonical_identity": relation,
                    "resolution_domain": domain,
                    "key_digest": blake3::hash(resolution.as_bytes()).to_hex().to_string(),
                    "resolution_canonical_identity": resolution,
                })
                .to_string(),
            );
        }
    }
    require_snapshot_below_limit(&relation_dependencies, ROW_LIMIT, "relation dependencies")?;
    Ok(InternalDerivedSnapshot {
        search_symbol_summaries,
        resolution_keys,
        entity_exports,
        relation_dependencies,
    })
}

fn require_snapshot_below_limit<T>(
    rows: &[T],
    limit: usize,
    label: &str,
) -> Result<(), Box<dyn Error>> {
    if rows.len() > limit {
        return Err(io::Error::other(format!("{label} snapshot exceeded its row ceiling")).into());
    }
    Ok(())
}

fn require_selected_project(project: Vec<u8>, project_hex: &str) -> Result<(), Box<dyn Error>> {
    let mut actual = String::with_capacity(project.len() * 2);
    for byte in project {
        write!(&mut actual, "{byte:02x}")?;
    }
    if actual != project_hex {
        return Err(io::Error::other("internal graph row belongs to another project").into());
    }
    Ok(())
}

fn require_canonical_digest(
    label: &str,
    digest: &[u8],
    canonical: &str,
) -> Result<(), Box<dyn Error>> {
    if digest != blake3::hash(canonical.as_bytes()).as_bytes() {
        return Err(io::Error::other(format!("{label} digest does not match its witness")).into());
    }
    Ok(())
}

fn normalize_project_witness(
    canonical: &str,
    project_hex: &str,
    normalized_project: &str,
) -> Result<String, Box<dyn Error>> {
    if project_hex.len() != normalized_project.len() {
        return Err(io::Error::other("normalized project identity changed field length").into());
    }
    let project_field = format!("|{}:{project_hex}", project_hex.len());
    if !canonical.contains(&project_field) {
        return Err(
            io::Error::other("canonical graph witness omitted its project identity").into(),
        );
    }
    let normalized_field = format!("|{}:{normalized_project}", normalized_project.len());
    Ok(canonical.replace(&project_field, &normalized_field))
}

fn relation_semantics(
    source: &projectatlas_core::graph::EntitySelector,
    relation: &projectatlas_core::graph::LogicalRelation,
    document_unresolved_reason: Option<projectatlas_core::graph::DocumentTargetUnresolvedReason>,
) -> Result<String, Box<dyn Error>> {
    let resolution = match relation.resolution() {
        RelationResolution::Resolved { selector, .. } => {
            serde_json::json!({"status": "resolved", "selector": selector})
        }
        RelationResolution::Ambiguous {
            reference,
            candidates,
        } => serde_json::json!({
            "status": "ambiguous",
            "reference": reference.as_str(),
            "candidates": candidates.get(),
        }),
        RelationResolution::Unresolved { reference } => serde_json::json!({
            "status": "unresolved",
            "reference": reference.as_str(),
        }),
        RelationResolution::External { external, .. } => {
            serde_json::json!({"status": "external", "external": external})
        }
    };
    Ok(serde_json::to_string(&serde_json::json!({
        "source": source,
        "kind": relation.kind(),
        "resolution": resolution,
        "confidence": relation.confidence(),
        "completeness": relation.completeness(),
        "document_unresolved_reason": document_unresolved_reason,
    }))?)
}

fn coverage_semantics(
    coverage: &projectatlas_core::graph::CoverageRecord,
) -> Result<String, Box<dyn Error>> {
    Ok(serde_json::to_string(&serde_json::json!({
        "scope": coverage.scope(),
        "relation": coverage.relation(),
        "state": coverage.state(),
        "total": coverage.total(),
        "covered": coverage.covered(),
        "omitted": coverage.omitted(),
        "reason": coverage.reason().map(projectatlas_core::graph::GraphIdentityText::as_str),
        "reached_limit": coverage.reached_limit(),
    }))?)
}

fn git_success(root: &Path, arguments: &[&str]) -> Result<(), Box<dyn Error>> {
    let output = git_command_for_root(root).args(arguments).output()?;
    if output.status.success() {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "git {arguments:?} failed: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    ))
    .into())
}

#[test]
fn full_repository_intelligence_flow_indexes_database_and_commands() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    fs::create_dir(repo.join(SRC_DIR_NAME))?;
    fs::create_dir_all(repo.join("crates").join("atlas_core").join(SRC_DIR_NAME))?;
    fs::create_dir_all(repo.join("tmp"))?;
    fs::create_dir_all(repo.join("target"))?;
    fs::write(
        repo.join("Cargo.toml"),
        "[package]\nname = \"atlas-demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nserde = \"1\"\n",
    )?;
    fs::write(
        repo.join("build.rs"),
        "fn main() {\n    println!(\"cargo:rerun-if-changed=build.rs\");\n}\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("main.rs"),
        "mod service;\nconst CONTENT_ONLY_ROUTE: &str = \"contentOnlyRoute\";\nfn main() {\n    service::run();\n}\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("service.rs"),
        "pub struct Runner;\n\nimpl Runner {\n    pub fn execute(&self) {\n        helper();\n    }\n}\n\npub fn run() {\n    Runner.execute();\n}\n\nfn helper() {}\n",
    )?;
    fs::write(
        repo.join("crates")
            .join("atlas_core")
            .join(SRC_DIR_NAME)
            .join("lib.rs"),
        "pub fn library_entry() -> &'static str {\n    \"atlas\"\n}\n",
    )?;
    let db = temp.path().join("projectatlas.db");
    let executable = mcp_contract_executable();

    Command::new(&executable)
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .assert()
        .success()
        .stdout(predicate::str::contains("files:"))
        .stdout(predicate::str::contains("folders:"))
        .stdout(predicate::str::contains("symbols:"));

    if !db.exists() {
        return Err(io::Error::other("ProjectAtlas database was not created").into());
    }

    Command::new(&executable)
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["folders", "crates", "--limit", "5"])
        .assert()
        .success()
        .stdout(predicate::str::contains("crates/atlas_core"));

    Command::new(&executable)
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["files", "service", "--folder", SRC_DIR_NAME, "--limit", "5"])
        .assert()
        .success()
        .stdout(predicate::str::contains("src/service.rs"));

    Command::new(&executable)
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args([
            "files",
            "contentOnlyRoute",
            "--folder",
            SRC_DIR_NAME,
            "--file-pattern",
            "*.rs",
            "--include-content",
            "--limit",
            "5",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("src/main.rs"));

    Command::new(&executable)
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["symbols", "list", "--query", "serde", "--limit", "20"])
        .assert()
        .success()
        .stdout(predicate::str::contains("dependency"));

    Command::new(&executable)
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args([
            "symbols",
            "list",
            "--file",
            "src/service.rs",
            "--limit",
            "20",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Runner"))
        .stdout(predicate::str::contains("execute"));

    Command::new(&executable)
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args([
            "symbols",
            "relations",
            "--view",
            "legacy",
            "--query",
            "helper",
            "--limit",
            "20",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("helper"));

    Command::new(&executable)
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args([
            "search",
            "Runner",
            "--file-pattern",
            "src/*.rs",
            "--context-lines",
            "1",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("src/service.rs"));

    Command::new(&executable)
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["slice", "src/service.rs", "--symbol", "execute"])
        .assert()
        .success()
        .stdout(predicate::str::contains("helper();"));

    let raw_summary = Command::new(&executable)
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args(["summary", "src/service.rs", "--limit", "1"])
        .output()?;
    if !raw_summary.status.success() {
        return Err(io::Error::other("limited json summary command failed").into());
    }
    let summary_json: Value = serde_json::from_slice(&raw_summary.stdout)?;
    require_json_string(&summary_json, &["file_path"], "src/service.rs")?;
    require_json_usize(&summary_json, &["limit"], 1)?;
    require_json_bool(&summary_json, &["truncated"], true)?;
    require_json_usize(&summary_json, &["total_functions"], 2)?;
    require_json_usize(&summary_json, &["total_methods"], 1)?;
    require_json_usize(&summary_json, &["total_types"], 1)?;
    require_json_array_len(&summary_json, &["functions"], 1)?;
    require_json_array_len(&summary_json, &["methods"], 1)?;
    require_json_array_len(&summary_json, &["types"], 1)?;

    let cross_file_summary = Command::new(&executable)
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args(["summary", "src/service.rs", "--limit", "5"])
        .output()?;
    if !cross_file_summary.status.success() {
        return Err(io::Error::other("cross-file json summary command failed").into());
    }
    let cross_file_json: Value = serde_json::from_slice(&cross_file_summary.stdout)?;
    require_json_string(
        &cross_file_json,
        &["functions", "0", "called_by", "0"],
        "src/main.rs::main",
    )?;

    Command::new(&executable)
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .arg("health-check")
        .assert()
        .success()
        .stdout(predicate::str::contains("health_findings"));

    Command::new(&executable)
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .arg("token")
        .assert()
        .success()
        .stdout(predicate::str::contains("estimated_saved"));

    Command::new(&executable)
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["parity", "report"])
        .assert()
        .success()
        .stdout(predicate::str::contains("parity:"))
        .stdout(predicate::str::contains(
            "profile: \"repository-intelligence\"",
        ))
        .stdout(predicate::str::contains("5 suggested"));

    Command::new(&executable)
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["parity", "--profile", "repository-intelligence"])
        .assert()
        .success()
        .stdout(predicate::str::contains("parity:"))
        .stdout(predicate::str::contains("5 suggested"));

    Ok(())
}

#[test]
fn gradle_dsl_tasks_are_symbols_and_file_ranking_signals() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    fs::write(
        repo.join("build.gradle.kts"),
        r#"
import org.springframework.boot.gradle.tasks.run.BootRun

fun loadDotEnv() = emptyMap<String, String>()

tasks.register<BootRun>("bootRunE2E") {
    group = "verification"
}

val verifyAtlas by tasks.registering {
    group = "verification"
}

tasks {
    register<Copy>("copyE2EReports") {
        group = "verification"
    }
}
"#,
    )?;
    fs::write(
        repo.join("build.gradle"),
        r"
plugins { id 'java' }

tasks.register('bootRunSmoke', BootRun) {
    group = 'verification'
}

task cleanE2E(type: Delete) {}

tasks {
    create('copyGroovyReports') {
        group = 'verification'
    }
}
",
    )?;
    let db = temp.path().join("projectatlas.db");

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .assert()
        .success();

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args([
            "files",
            "bootRunE2E",
            "--file-pattern",
            "*.kts",
            "--limit",
            "5",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("build.gradle.kts"));

    let kotlin_summary = json_summary_command(&repo, &db, "build.gradle.kts")?;
    require_json_string(
        &kotlin_summary,
        &["parser_kind"],
        "tree-sitter-symbol-graph",
    )?;
    require_json_contains(&kotlin_summary, &["content_summary"], "bootRunE2E")?;
    require_json_contains(&kotlin_summary, &["content_summary"], "copyE2EReports")?;
    require_json_contains(&kotlin_summary, &["content_summary"], "verifyAtlas")?;

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args([
            "symbols",
            "list",
            "--file",
            "build.gradle.kts",
            "--query",
            "bootRunE2E",
            "--limit",
            "20",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("bootRunE2E"));

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args([
            "files",
            "bootRunSmoke",
            "--file-pattern",
            "*.gradle",
            "--limit",
            "5",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("build.gradle"));

    let groovy_summary = json_summary_command(&repo, &db, "build.gradle")?;
    require_json_string(&groovy_summary, &["parser_kind"], "fallback-symbol-graph")?;
    require_json_contains(&groovy_summary, &["content_summary"], "bootRunSmoke")?;
    require_json_contains(&groovy_summary, &["content_summary"], "copyGroovyReports")?;
    require_json_contains(&groovy_summary, &["content_summary"], "cleanE2E")?;

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args([
            "symbols",
            "list",
            "--file",
            "build.gradle",
            "--query",
            "copyGroovyReports",
            "--limit",
            "20",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("copyGroovyReports"));

    Ok(())
}

#[test]
fn parity_alias_passes_clean_repository() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    fs::create_dir(repo.join(SRC_DIR_NAME))?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("lib.rs"),
        "pub fn library_entry() -> &'static str {\n    \"atlas\"\n}\n",
    )?;
    let db = temp.path().join("projectatlas.db");

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .assert()
        .success();

    for (path, purpose) in [
        (".", "Repository root for clean parity alias tests."),
        (
            SRC_DIR_NAME,
            "Rust source folder for clean parity alias tests.",
        ),
        (
            "src/lib.rs",
            "Rust library source file for clean parity alias tests.",
        ),
    ] {
        Command::cargo_bin("projectatlas")?
            .current_dir(&repo)
            .arg("--db")
            .arg(&db)
            .args(["purpose", "set", path, purpose])
            .assert()
            .success();
    }

    for args in [
        vec!["parity", "report", "--profile", "repository-intelligence"],
        vec!["parity", "--profile", "repository-intelligence"],
    ] {
        let output = Command::cargo_bin("projectatlas")?
            .current_dir(&repo)
            .arg("--format")
            .arg("json")
            .arg("--db")
            .arg(&db)
            .args(args)
            .output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "clean parity command failed: {}",
                String::from_utf8_lossy(&output.stderr)
            ))
            .into());
        }
        let parity_json: Value = serde_json::from_slice(&output.stdout)?;
        require_json_bool(&parity_json, &["ok"], true)?;
    }

    Ok(())
}

#[test]
fn powershell_summary_preserves_hyphenated_function_names() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    fs::create_dir(repo.join("scripts"))?;
    fs::write(
        repo.join("scripts").join("install-runtime.ps1"),
        "class RuntimeConfig {\n}\n\nfunction Resolve-DefaultProjectRoot {\n}\n\nfunction Get-ReleaseRuntimeInstallPath {\n}\n\nfunction Install-ReleaseBinary {\n}\n",
    )?;
    let db = temp.path().join("projectatlas.db");

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .assert()
        .success();

    let summary = json_summary_command(&repo, &db, "scripts/install-runtime.ps1")?;
    require_json_string(&summary, &["summary_status"], "ok")?;
    require_json_usize(&summary, &["total_classes"], 1)?;
    require_json_string(&summary, &["classes", "0", "name"], "RuntimeConfig")?;
    require_json_string(&summary, &["classes", "0", "kind"], "class")?;
    let function_names = summary
        .get("functions")
        .and_then(Value::as_array)
        .ok_or_else(|| io::Error::other("PowerShell summary functions array missing"))?
        .iter()
        .filter_map(|entry| entry.get("name").and_then(Value::as_str))
        .collect::<Vec<_>>();
    for expected in [
        "Resolve-DefaultProjectRoot",
        "Get-ReleaseRuntimeInstallPath",
        "Install-ReleaseBinary",
    ] {
        if !function_names.contains(&expected) {
            return Err(io::Error::other(format!(
                "PowerShell summary missed full function name {expected}: {function_names:?}"
            ))
            .into());
        }
    }
    for truncated in ["Resolve", "Get", "Install"] {
        if function_names.contains(&truncated) {
            return Err(io::Error::other(format!(
                "PowerShell summary included truncated function name {truncated}: {function_names:?}"
            ))
            .into());
        }
    }
    Ok(())
}

#[test]
fn search_and_symbol_slice_are_bounded_and_identity_safe() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    fs::create_dir(repo.join(SRC_DIR_NAME))?;
    fs::write(repo.join(SRC_DIR_NAME).join("a.rs"), "needle one café λ\n")?;
    fs::write(repo.join(SRC_DIR_NAME).join("b.rs"), "needle two\n")?;
    fs::write(
        repo.join(CARGO_LOCK_FILE_NAME),
        "[[package]]\nname = \"windows-sys\"\nversion = \"0.59.0\"\n\n[[package]]\nname = \"windows-sys\"\nversion = \"0.60.0\"\n",
    )?;
    fs::write(
        repo.join(SRC_DIR_NAME).join("lib.rs"),
        "struct A;\nimpl A {\n    fn run(&self) {\n        a();\n    }\n}\nstruct B;\nimpl B {\n    fn run(&self) {\n        b();\n    }\n}\n",
    )?;
    let db = temp.path().join("projectatlas.db");

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .assert()
        .success();

    let raw_search = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args(["search", "needle", "--file-pattern", "*.rs", "--limit", "1"])
        .output()?;
    if !raw_search.status.success() {
        return Err(io::Error::other("bounded search command failed").into());
    }
    let search_json: Value = serde_json::from_slice(&raw_search.stdout)?;
    require_json_string(&search_json, &["retrieval_mode"], "lexical")?;
    require_json_string(
        &search_json,
        &["strategy"],
        "fts5-bm25-candidates-exact-verified",
    )?;
    require_json_usize(&search_json, &["returned"], 1)?;
    require_json_usize(&search_json, &["searched_files"], 1)?;
    require_json_usize(&search_json, &["candidate_files"], 2)?;
    require_json_bool(&search_json, &["truncated"], true)?;

    let raw_fallback = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args([
            "search",
            "needle",
            "--regex",
            "--file-pattern",
            "*.rs",
            "--limit",
            "1",
        ])
        .output()?;
    if !raw_fallback.status.success() {
        return Err(io::Error::other("regex fallback search command failed").into());
    }
    let fallback_json: Value = serde_json::from_slice(&raw_fallback.stdout)?;
    require_json_string(&fallback_json, &["retrieval_mode"], "lexical")?;
    require_json_string(&fallback_json, &["strategy"], "persisted-text-fallback")?;
    require_json_usize(&fallback_json, &["candidate_files"], 0)?;
    if search_json["results"] != fallback_json["results"] {
        return Err(io::Error::other("FTS and fallback CLI results diverged").into());
    }

    let semantic = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args(["search", "needle", "--retrieval-mode", "semantic"])
        .output()?;
    if semantic.status.success() {
        return Err(io::Error::other("unavailable semantic search unexpectedly succeeded").into());
    }
    let semantic_error: Value = serde_json::from_slice(&semantic.stderr)?;
    require_json_string(
        &semantic_error,
        &["error", "kind"],
        "search_capability_unavailable",
    )?;
    require_json_string(
        &semantic_error,
        &["error", "search_capability", "requested_mode"],
        "semantic",
    )?;
    require_json_string(
        &semantic_error,
        &["error", "search_capability", "state"],
        "not-installed",
    )?;

    let json_slice = Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args([
            "slice",
            "src/a.rs",
            "--start-line",
            "1",
            "--output-bytes",
            "1024",
        ])
        .output()?;
    if !json_slice.status.success() || json_slice.stdout.len() > 1_024 {
        return Err(io::Error::other(format!(
            "bounded JSON slice failed or exceeded its envelope: {}",
            String::from_utf8_lossy(&json_slice.stderr)
        ))
        .into());
    }
    let json_slice_payload: Value = serde_json::from_slice(&json_slice.stdout)?;
    require_json_string(&json_slice_payload, &["content"], "needle one café λ")?;
    if json_slice_payload.get("output_budget").is_some() {
        return Err(io::Error::other("slice budget changed the compatibility JSON schema").into());
    }
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args([
            "slice",
            "src/a.rs",
            "--start-line",
            "1",
            "--output-bytes",
            "64",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("slice output exceeds"));

    let executable = assert_cmd::cargo::cargo_bin("projectatlas");
    let mcp_messages = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"projectatlas-search-e2e","version":"0.1.0"}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"atlas_search","arguments":{"pattern":"needle","file_pattern":"*.rs","limit":1}}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"atlas_search","arguments":{"pattern":"needle","retrieval_mode":"semantic"}}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"atlas_search","arguments":{"pattern":"needle","retrieval_mode":"hybrid"}}}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"atlas_slice","arguments":{"file":"src/a.rs","start_line":1,"output_bytes":1024}}}"#,
        r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"atlas_slice","arguments":{"file":"src/a.rs","start_line":1,"output_bytes":64}}}"#,
        r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"atlas_slice","arguments":{"file":"src/lib.rs","symbol":"run","symbol_parent":"B","output_bytes":1024}}}"#,
    ];
    let mcp_stdout = run_mcp_stdio(
        &executable,
        &repo,
        &[
            "--db".to_string(),
            db.display().to_string(),
            "mcp".to_string(),
        ],
        &mcp_messages,
    )?;
    let lexical_mcp = mcp_tool_text(&mcp_stdout, 2)?;
    if !lexical_mcp.contains("retrieval_mode: lexical")
        || !lexical_mcp.contains("fts5-bm25-candidates-exact-verified")
        || !lexical_mcp.contains("needle")
    {
        return Err(io::Error::other(format!(
            "MCP lexical search did not use the bounded exact-verified path: {lexical_mcp}"
        ))
        .into());
    }
    for (id, mode) in [(3, "semantic"), (4, "hybrid")] {
        let unavailable = mcp_tool_text(&mcp_stdout, id)?;
        if !unavailable.contains("search_capability_unavailable")
            || !unavailable.contains("requested_mode")
            || !unavailable.contains(mode)
            || !unavailable.contains("not-installed")
            || !unavailable.contains("recovery")
        {
            return Err(io::Error::other(format!(
                "MCP {mode} search lost typed unavailable state: {unavailable}"
            ))
            .into());
        }
    }
    let line_slice = mcp_tool_text(&mcp_stdout, 5)?;
    if line_slice.len() > 1_024 || !line_slice.contains("needle one café λ") {
        return Err(io::Error::other(format!(
            "bounded MCP line slice lost UTF-8 or exceeded its envelope: {line_slice}"
        ))
        .into());
    }
    let rejected_slice = mcp_tool_text(&mcp_stdout, 6)?;
    if !rejected_slice.contains("slice output exceeds") {
        return Err(io::Error::other(format!(
            "MCP accepted an oversized slice envelope: {rejected_slice}"
        ))
        .into());
    }
    let symbol_slice = mcp_tool_text(&mcp_stdout, 7)?;
    if symbol_slice.len() > 1_024 || !symbol_slice.contains("b();") || symbol_slice.contains("a();")
    {
        return Err(io::Error::other(format!(
            "bounded MCP symbol slice lost selection or exceeded its envelope: {symbol_slice}"
        ))
        .into());
    }

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["symbols", "slice", "src/lib.rs", "run"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("ambiguous"))
        .stderr(predicate::str::contains("parent=A"))
        .stderr(predicate::str::contains("parent=B"));

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args([
            "symbols",
            "slice",
            "src/lib.rs",
            "run",
            "--symbol-parent",
            "B",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("b();"))
        .stdout(predicate::str::contains("a();").not());

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args([
            "symbols",
            "slice",
            "src/lib.rs",
            "run",
            "--symbol-parent",
            "B",
            "--output-bytes",
            "64",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("slice output exceeds"));

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args([
            "symbols",
            "slice",
            CARGO_LOCK_FILE_NAME,
            "windows-sys",
            "--symbol-kind",
            "dependency",
            "--symbol-line",
            "6",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("start_line: 6"))
        .stdout(predicate::str::contains(
            "content: \"name = \\\"windows-sys\\\"\"",
        ))
        .stdout(predicate::str::contains("start_line: 2").not());

    Ok(())
}

#[test]
fn skipped_and_failed_symbol_builds_keep_a_consistent_projection() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    fs::create_dir(repo.join(SRC_DIR_NAME))?;
    let source = repo.join(SRC_DIR_NAME).join("main.rs");
    fs::write(&source, "pub fn old_too_large_symbol() {}\n")?;
    fs::write(
        repo.join("Cargo.toml"),
        "[package]\nname = \"skip-summary\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )?;
    let db = temp.path().join("projectatlas.db");

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .assert()
        .success();

    fs::write(&source, "pub fn new_too_large_symbol() {}\n")?;
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["symbols", "build", ".", "--max-bytes", "1"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("refresh_required"));

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .assert()
        .success();

    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["symbols", "build", ".", "--max-bytes", "1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("too_large: 2"));

    let store = AtlasStore::open(&db)?;
    let skipped_symbols = store.load_symbols(Some("src/main.rs"), None, 10)?;
    if !skipped_symbols.is_empty() {
        return Err(io::Error::other(
            "oversized symbol rebuild retained a stale symbol projection",
        )
        .into());
    }

    fs::write(&source, "pub fn old_timeout_symbol() {}\n")?;
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .assert()
        .success();
    let timeout_publication = AtlasStore::open_read_only(&db)?
        .index_publication()?
        .ok_or_else(|| io::Error::other("pre-timeout publication missing"))?;

    fs::write(&source, "pub fn new_timeout_symbol() {}\n")?;
    Command::cargo_bin("projectatlas")?
        .current_dir(&repo)
        .arg("--db")
        .arg(&db)
        .args(["watch", ".", "--once", "--timeout-seconds", "0"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("index work deadline was reached"));

    let retained = AtlasStore::open_read_only(&db)?;
    let retained_publication = retained
        .index_publication()?
        .ok_or_else(|| io::Error::other("retained publication missing"))?;
    if retained_publication.generation != timeout_publication.generation {
        return Err(io::Error::other("timed-out refresh advanced the generation").into());
    }
    let retained_symbols = retained.load_symbols(Some("src/main.rs"), None, 10)?;
    if !retained_symbols
        .iter()
        .any(|symbol| symbol.name == "old_timeout_symbol")
        || retained_symbols
            .iter()
            .any(|symbol| symbol.name == "new_timeout_symbol")
    {
        return Err(io::Error::other("timed-out refresh replaced the last-valid symbols").into());
    }

    Ok(())
}

/// Expected summary behavior for one checked-in language fixture.
struct LanguageSummaryBaseline {
    /// Repository-relative fixture path.
    path: String,
    /// Expected detected language or file family.
    language: String,
    /// Expected summary parser family.
    parser_kind: String,
    /// Expected quality status for agent consumers.
    status: String,
    /// Expected deterministic content summary.
    summary: String,
    /// Minimum expected symbol count.
    minimum_symbol_count: usize,
}

/// Decode exact baseline summaries for representative supported language families.
fn language_summary_baselines() -> Result<Vec<LanguageSummaryBaseline>, Box<dyn Error>> {
    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .ok_or_else(|| io::Error::other("workspace root not found"))?;
    let baseline_text = fs::read_to_string(
        workspace_root
            .join("fixtures")
            .join("languages")
            .join("baselines.toon"),
    )?;
    let normalized_baseline_text = baseline_text.replace("\r\n", "\n").replace('\r', "\n");
    let decoded: Value = toon_format::decode_default(&normalized_baseline_text)
        .map_err(|error| io::Error::other(format!("baseline TOON decode failed: {error}")))?;
    let rows = decoded
        .get("summaries")
        .and_then(Value::as_array)
        .ok_or_else(|| io::Error::other("baseline TOON missing summaries array"))?;
    rows.iter()
        .map(|row| {
            let min_symbols = row
                .get("min_symbols")
                .and_then(Value::as_u64)
                .ok_or_else(|| io::Error::other("baseline row missing min_symbols"))?;
            Ok(LanguageSummaryBaseline {
                path: required_baseline_string(row, "path")?,
                language: required_baseline_string(row, "language")?,
                parser_kind: required_baseline_string(row, "parser_kind")?,
                status: required_baseline_string(row, "status")?,
                summary: required_baseline_string(row, "summary")?,
                minimum_symbol_count: usize::try_from(min_symbols)?,
            })
        })
        .collect()
}

/// Return a required string from a decoded baseline row.
fn required_baseline_string(row: &Value, field: &str) -> Result<String, Box<dyn Error>> {
    row.get(field)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| io::Error::other(format!("baseline row missing {field}")).into())
}

/// Return path-based language fixtures without ordinary extensions.
fn special_language_fixtures() -> &'static [(&'static str, &'static str, &'static str)] {
    &[
        (
            "special/Cargo.toml",
            "cargo-manifest",
            "[package]\nname = \"all-language-fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        (
            "special/Cargo.lock",
            "cargo-lock",
            "# This file is automatically @generated by Cargo.\nversion = 4\n\n[[package]]\nname = \"all-language-fixture\"\nversion = \"0.1.0\"\n",
        ),
        ("special/build.rs", "rust-build-script", "fn main() {}\n"),
        ("special/Dockerfile", "dockerfile", "FROM scratch\n"),
        ("special/Makefile", "makefile", "all:\n\t@echo ok\n"),
    ]
}

/// Return minimal valid fixture content for one supported extension.
fn fixture_content_for_extension(extension: &str) -> &'static str {
    let normalized = extension.to_ascii_lowercase();
    match normalized.as_str() {
        ".py" | ".pyw" => "def fixture():\n    return \"ok\"\n",
        ".js" | ".jsx" | ".mjs" | ".cjs" => "export function fixture() { return \"ok\"; }\n",
        ".ts" => "export function fixture(): string { return \"ok\"; }\n",
        ".tsx" => "export function Fixture() { return <div />; }\n",
        ".d.ts" => "export interface Fixture { value: string }\n",
        ".java" => "class Fixture { void run() {} }\n",
        ".c" => "void fixture(void) {}\n",
        ".cpp" | ".cxx" | ".cc" => "class Fixture { void run() {} };\n",
        ".h" => "void fixture_header(void);\n",
        ".hpp" | ".hxx" | ".hh" => "class FixtureHeader { void run(); };\n",
        ".cs" => "class Fixture { void Run() {} }\n",
        ".go" => "package fixture\nfunc Run() {}\n",
        ".m" | ".mm" => {
            "@interface Fixture\n- (void)run;\n@end\n@implementation Fixture\n- (void)run {}\n@end\n"
        }
        ".rb" => "def fixture\n  :ok\nend\n",
        ".php" => "<?php function fixture() { return 'ok'; }\n",
        ".swift" => "func fixture() -> String { \"ok\" }\n",
        ".kt" | ".kts" => "class Fixture { fun run() = \"ok\" }\n",
        ".rs" => "pub fn fixture() {}\n",
        ".scala" => "object Fixture { def run(): String = \"ok\" }\n",
        ".sh" | ".bash" | ".zsh" => "#!/usr/bin/env sh\necho ok\n",
        ".ps1" | ".psm1" | ".psd1" => "function Invoke-Fixture { 'ok' }\n",
        ".bat" | ".cmd" => "@echo off\necho ok\n",
        ".r" => "fixture <- function() { \"ok\" }\n",
        ".pl" | ".pm" => "sub fixture { return 'ok'; }\n",
        ".lua" => "function fixture() return 'ok' end\n",
        ".dart" => "String fixture() => 'ok';\n",
        ".hs" => "fixture = \"ok\"\n",
        ".ml" | ".mli" | ".fs" | ".fsx" => "let fixture = \"ok\"\n",
        ".clj" | ".cljs" => "(defn fixture [] \"ok\")\n",
        ".vim" => "function! Fixture()\nendfunction\n",
        ".zig" | ".zon" => "pub fn fixture() void {}\n",
        ".html" | ".htm" => "<!doctype html><title>Fixture</title><h1>Fixture</h1>\n",
        ".css" | ".scss" | ".sass" | ".less" | ".styl" | ".stylus" => ":root { --fixture: ok; }\n",
        ".md" | ".mdx" => "# Fixture\n\n## Usage\n",
        ".json" => "{\"name\":\"fixture\"}\n",
        ".jsonc" => "{// comment\n\"name\":\"fixture\"}\n",
        ".xml" => "<fixture />\n",
        ".yml" | ".yaml" => "name: fixture\n",
        ".toml" => "name = \"fixture\"\n",
        ".toon" => "fixture:\n  name: fixture\n",
        ".txt" => "fixture text\n",
        ".ini" | ".cfg" | ".conf" | ".properties" => "name=fixture\n",
        ".vue" => "<script setup>\nconst fixture = 'ok'\n</script>\n",
        ".svelte" => "<script>let fixture = 'ok';</script>\n",
        ".astro" => "---\nconst fixture = 'ok';\n---\n<div>{fixture}</div>\n",
        ".jsp" | ".jspx" | ".jspf" | ".tag" | ".tagx" => "<%@ page language=\"java\" %>\n",
        ".gsp" => "<html><body>${fixture}</body></html>\n",
        ".gradle" | ".groovy" => "def fixture = 'ok'\n",
        ".proto" => "syntax = \"proto3\";\nmessage Fixture {}\n",
        ".hbs" | ".handlebars" | ".ejs" | ".pug" | ".ftl" | ".mustache" | ".liquid" | ".erb" => {
            "fixture {{name}}\n"
        }
        ".sql" | ".ddl" | ".dml" | ".mysql" | ".mariadb" | ".postgresql" | ".psql" | ".sqlite"
        | ".mssql" | ".oracle" | ".ora" | ".db2" | ".proc" | ".procedure" | ".func"
        | ".function" | ".view" | ".trigger" | ".index" | ".migration" | ".seed" | ".fixture"
        | ".schema" | ".cql" | ".cypher" | ".sparql" | ".gql" | ".liquibase" | ".flyway" => {
            "SELECT 1;\n"
        }
        _ => "fixture\n",
    }
}

/// Return whether a summary is only the scanner byte-count fallback.
fn is_scanner_byte_summary(summary: &str) -> bool {
    let trimmed = summary.trim_end_matches('.');
    let Some((_, tail)) = trimmed.rsplit_once(", ") else {
        return false;
    };
    let Some(number) = tail.strip_suffix(" bytes") else {
        return false;
    };
    !number.is_empty() && number.chars().all(|character| character.is_ascii_digit())
}

/// Return the generated Python baseline source used only inside temporary repos.
fn python_baseline_fixture_source() -> &'static str {
    "\"\"\"Python fixture module for ProjectAtlas language coverage.\"\"\"\n\n\nclass Builder:\n    \"\"\"Builds atlas state.\"\"\"\n\n    def build(self):\n        \"\"\"Build the atlas.\"\"\"\n        return helper()\n\n\ndef helper():\n    return \"atlas\"\n"
}

/// Copy a fixture directory tree into a temporary repository.
fn copy_directory_tree(source: &Path, destination: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let target = destination.join(entry.file_name());
        if file_type.is_dir() {
            copy_directory_tree(&entry.path(), &target)?;
        } else if file_type.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Run one release-candidate CLI command and decode its typed JSON output.
fn run_mcp_contract_json(
    executable: &Path,
    cwd: &Path,
    arguments: &[String],
) -> Result<Value, Box<dyn Error>> {
    let output = StdCommand::new(executable)
        .current_dir(cwd)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .arg("--format")
        .arg("json")
        .args(arguments)
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "MCP contract CLI failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ))
        .into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// Run one normal packaged JSON command with telemetry disabled and an exact version guard.
fn run_packaged_cli_json(
    executable: &Path,
    cwd: &Path,
    database: &Path,
    arguments: &[&str],
) -> Result<Value, Box<dyn Error>> {
    let mut command = vec![
        "--require-version".to_string(),
        env!("CARGO_PKG_VERSION").to_string(),
        "--db".to_string(),
        database.display().to_string(),
    ];
    command.extend(arguments.iter().map(|argument| (*argument).to_string()));
    run_mcp_contract_json(executable, cwd, &command)
}

/// Return the exact advertised inventory from a real release-candidate stdio process.
fn run_mcp_contract_inventory(
    executable: &Path,
    cwd: &Path,
    database: &Path,
) -> Result<String, Box<dyn Error>> {
    let (mut session, initialized) = McpContractSession::spawn_initialized(
        executable,
        cwd,
        database,
        &[("PROJECTATLAS_NO_TELEMETRY", Some("1"))],
    )?;
    let operation_result = (|| -> Result<String, Box<dyn Error>> {
        let tools = session.request("tools/list", &serde_json::json!({}))?;
        Ok(format!(
            "{}\n{}\n",
            serde_json::to_string(&initialized)?,
            serde_json::to_string(&tools)?
        ))
    })();
    complete_mcp_test_after_shutdown(operation_result, || session.shutdown())
}

/// Persistent real MCP session used by E2E contract clients.
struct McpContractSession {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    responses: Receiver<io::Result<String>>,
    stdout_reader: Option<thread::JoinHandle<()>>,
    stderr_reader: Option<thread::JoinHandle<io::Result<support::McpStderrCapture>>>,
    next_request_id: u64,
}

const MCP_CONTRACT_RESPONSE_TIMEOUT: Duration = Duration::from_secs(10);

#[allow(dead_code)]
impl McpContractSession {
    /// Spawn and initialize one telemetry-disabled release-candidate MCP process.
    fn spawn(executable: &Path, repo: &Path, database: &Path) -> Result<Self, Box<dyn Error>> {
        let (session, _initialized) = Self::spawn_initialized(
            executable,
            repo,
            database,
            &[("PROJECTATLAS_NO_TELEMETRY", Some("1"))],
        )?;
        Ok(session)
    }

    /// Spawn and initialize one release-candidate MCP process.
    fn spawn_initialized(
        executable: &Path,
        repo: &Path,
        database: &Path,
        environment: &[(&str, Option<&str>)],
    ) -> Result<(Self, Value), Box<dyn Error>> {
        Self::spawn_configured(executable, repo, database, None, environment)
    }

    /// Keep the process cwd independent from an explicitly configured source root.
    fn spawn_configured(
        executable: &Path,
        directory: &Path,
        database: &Path,
        config: Option<&Path>,
        environment: &[(&str, Option<&str>)],
    ) -> Result<(Self, Value), Box<dyn Error>> {
        let mut command = StdCommand::new(executable);
        command.current_dir(directory).arg("--db").arg(database);
        if let Some(config) = config {
            command.arg("--config").arg(config);
        }
        command
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in environment {
            if let Some(value) = value {
                command.env(key, value);
            } else {
                command.env_remove(key);
            }
        }
        let mut child = command.spawn()?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("MCP contract stdin was not piped"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("MCP contract stdout was not piped"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| io::Error::other("MCP contract stderr was not piped"))?;
        let (sender, responses) = mpsc::sync_channel(64);
        let stdout_reader = thread::spawn(move || {
            let mut stdout = BufReader::new(stdout);
            loop {
                let mut line = String::new();
                let response = match stdout.read_line(&mut line) {
                    Ok(0) => Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "MCP contract stdout closed",
                    )),
                    Ok(_) => Ok(line),
                    Err(error) => Err(error),
                };
                let terminal = response.is_err();
                if sender.send(response).is_err() || terminal {
                    break;
                }
            }
        });
        let stderr_reader = thread::spawn(move || support::McpStderrCapture::read(stderr));
        let mut session = Self {
            child: Some(child),
            stdin: Some(stdin),
            responses,
            stdout_reader: Some(stdout_reader),
            stderr_reader: Some(stderr_reader),
            next_request_id: 1,
        };
        let operation_result = (|| -> Result<Value, Box<dyn Error>> {
            let initialized = session.request(
                "initialize",
                &serde_json::json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "clientInfo": {
                        "name": "projectatlas-mcp-contract",
                        "version": "0.4.0"
                    }
                }),
            )?;
            if initialized.get("result").is_none() {
                return Err(io::Error::other("MCP contract initialize omitted result").into());
            }
            session.notify("notifications/initialized", &serde_json::json!({}))?;
            Ok(initialized)
        })();
        match operation_result {
            Ok(initialized) => Ok((session, initialized)),
            Err(error) => complete_mcp_test_after_shutdown(Err(error), || session.shutdown()),
        }
    }

    /// Call one real MCP tool and return its text payload.
    fn call_tool(&mut self, name: &str, arguments: &Value) -> Result<String, Box<dyn Error>> {
        self.call_tool_text(name, arguments, false)
    }

    /// Call one real MCP tool and require a visible tool-level error result.
    fn call_tool_error(&mut self, name: &str, arguments: &Value) -> Result<String, Box<dyn Error>> {
        self.call_tool_text(name, arguments, true)
    }

    /// Admit either successful data or the explicitly tested refresh refusal.
    fn call_tool_with_refresh_recovery(
        &mut self,
        name: &str,
        arguments: &Value,
    ) -> Result<Value, Box<dyn Error>> {
        let (is_error, text) = self.call_tool_reply(name, arguments)?;
        let value: Value = toon_format::decode_default(&text)?;
        if is_error {
            require_json_string(&value, &["error", "kind"], "refresh_required")?;
        } else if value.get("error").is_some() {
            return Err(io::Error::other(format!(
                "MCP {name} wrapped an error in a success result"
            ))
            .into());
        }
        Ok(value)
    }

    /// Call one real MCP tool and require the expected `isError` state.
    fn call_tool_text(
        &mut self,
        name: &str,
        arguments: &Value,
        expected_error: bool,
    ) -> Result<String, Box<dyn Error>> {
        let (is_error, text) = self.call_tool_reply(name, arguments)?;
        if is_error != expected_error {
            return Err(io::Error::other(format!(
                "MCP contract tool {name} returned isError={is_error}, expected {expected_error}: {text}"
            )).into());
        }
        Ok(text)
    }

    /// Retain the native MCP result flag alongside the text it describes.
    fn call_tool_reply(
        &mut self,
        name: &str,
        arguments: &Value,
    ) -> Result<(bool, String), Box<dyn Error>> {
        let response = self.request(
            "tools/call",
            &serde_json::json!({"name": name, "arguments": arguments}),
        )?;
        if response.get("error").is_some() {
            return Err(io::Error::other(format!(
                "MCP contract tool {name} returned a protocol error: {response}"
            ))
            .into());
        }
        let is_error = response
            .get("result")
            .and_then(|result| result.get("isError"))
            .and_then(Value::as_bool)
            .ok_or_else(|| {
                io::Error::other(format!(
                    "MCP contract tool {name} omitted boolean result.isError: {response}"
                ))
            })?;
        response
            .get("result")
            .and_then(|result| result.get("content"))
            .and_then(Value::as_array)
            .and_then(|content| content.first())
            .and_then(|content| content.get("text"))
            .and_then(Value::as_str)
            .map(|text| (is_error, text.to_owned()))
            .ok_or_else(|| {
                io::Error::other(format!("MCP contract tool {name} returned no text")).into()
            })
    }

    /// Send one request and wait for its matching response under a fixed deadline.
    fn request(&mut self, method: &str, params: &Value) -> Result<Value, Box<dyn Error>> {
        let request_id = self.start_request(method, params)?;
        self.wait_for_response(request_id, method)
    }

    /// Send one request and return its id before waiting for the response.
    fn start_request(&mut self, method: &str, params: &Value) -> Result<u64, Box<dyn Error>> {
        let request_id = self.next_request_id;
        self.next_request_id = self
            .next_request_id
            .checked_add(1)
            .ok_or_else(|| io::Error::other("MCP contract request id overflowed"))?;
        self.write_message(&serde_json::json!({
            "jsonrpc": "2.0",
            "id": request_id,
            "method": method,
            "params": params
        }))?;
        Ok(request_id)
    }

    /// Wait for one previously sent request under the contract deadline.
    fn wait_for_response(
        &mut self,
        request_id: u64,
        method: &str,
    ) -> Result<Value, Box<dyn Error>> {
        let deadline = Instant::now()
            .checked_add(MCP_CONTRACT_RESPONSE_TIMEOUT)
            .ok_or_else(|| io::Error::other("MCP contract response deadline overflowed"))?;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("MCP contract request {request_id} for {method} timed out"),
                )
                .into());
            }
            let line = match self.responses.recv_timeout(remaining) {
                Ok(line) => line?,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        format!(
                            "MCP contract request {request_id} for {method} timed out after {MCP_CONTRACT_RESPONSE_TIMEOUT:?}"
                        ),
                    )
                    .into());
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(io::Error::other(format!(
                        "MCP contract stdout closed while waiting for request {request_id} for {method}"
                    ))
                    .into());
                }
            };
            let response: Value = serde_json::from_str(line.trim())?;
            if response.get("id").and_then(Value::as_u64) == Some(request_id) {
                return Ok(response);
            }
        }
    }

    /// Wait for a follow-up response while rejecting a late response to a
    /// request that the MCP peer already cancelled.
    fn wait_for_response_rejecting(
        &mut self,
        request_id: u64,
        method: &str,
        rejected_id: u64,
        rejected_method: &str,
    ) -> Result<Value, Box<dyn Error>> {
        let deadline = Instant::now()
            .checked_add(Duration::from_secs(10))
            .ok_or_else(|| io::Error::other("MCP contract response deadline overflowed"))?;
        let follow_up = loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("MCP contract request {request_id} for {method} timed out"),
                )
                .into());
            }
            let line = match self.responses.recv_timeout(remaining) {
                Ok(line) => line?,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        format!("MCP contract request {request_id} for {method} timed out"),
                    )
                    .into());
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "MCP contract response stream disconnected",
                    )
                    .into());
                }
            };
            let response: Value = serde_json::from_str(line.trim())?;
            match response.get("id").and_then(Value::as_u64) {
                Some(id) if id == rejected_id => {
                    return Err(io::Error::other(format!(
                        "MCP emitted a late response for cancelled {rejected_method}: {response}"
                    ))
                    .into());
                }
                Some(id) if id == request_id => break response,
                _ => {}
            }
        };

        let grace_deadline = Instant::now()
            .checked_add(Duration::from_millis(300))
            .ok_or_else(|| io::Error::other("MCP cancellation grace deadline overflowed"))?;
        loop {
            let remaining = grace_deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(follow_up);
            }
            let line = match self.responses.recv_timeout(remaining) {
                Ok(line) => line?,
                Err(mpsc::RecvTimeoutError::Timeout) => return Ok(follow_up),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "MCP contract response stream disconnected during cancellation grace window",
                    )
                    .into());
                }
            };
            let response: Value = serde_json::from_str(line.trim())?;
            if response.get("id").and_then(Value::as_u64) == Some(rejected_id) {
                return Err(io::Error::other(format!(
                    "MCP emitted a late response for cancelled {rejected_method}: {response}"
                ))
                .into());
            }
        }
    }

    /// Send one notification without waiting for a response.
    fn notify(&mut self, method: &str, params: &Value) -> Result<(), Box<dyn Error>> {
        self.write_message(&serde_json::json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params
        }))
    }

    /// Write and flush one newline-delimited JSON-RPC message.
    fn write_message(&mut self, message: &Value) -> Result<(), Box<dyn Error>> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| io::Error::other("MCP contract stdin was closed"))?;
        serde_json::to_writer(&mut *stdin, message)?;
        stdin.write_all(b"\n")?;
        stdin.flush()?;
        Ok(())
    }

    /// Close stdin and require a clean bounded process exit.
    fn shutdown(mut self) -> Result<support::McpShutdownReport, Box<dyn Error>> {
        self.stdin.take();
        let deadline = Instant::now()
            .checked_add(Duration::from_secs(10))
            .ok_or_else(|| io::Error::other("MCP contract shutdown deadline overflowed"))?;
        let mut timed_out = false;
        let status = loop {
            let child = self
                .child
                .as_mut()
                .ok_or_else(|| io::Error::other("MCP contract child was consumed"))?;
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if Instant::now() >= deadline {
                child.kill()?;
                timed_out = true;
                break child.wait()?;
            }
            thread::sleep(Duration::from_millis(25));
        };
        self.child.take();
        support::disconnect_mcp_test_responses(&mut self.responses);
        if let Some(reader) = self.stdout_reader.take() {
            reader
                .join()
                .map_err(|_panic| io::Error::other("MCP contract stdout reader panicked"))?;
        }
        let stderr = self
            .stderr_reader
            .take()
            .ok_or_else(|| io::Error::other("MCP contract stderr reader was consumed"))?
            .join()
            .map_err(|_panic| io::Error::other("MCP contract stderr reader panicked"))??;
        if timed_out || !status.success() {
            let kind = if timed_out {
                io::ErrorKind::TimedOut
            } else {
                io::ErrorKind::Other
            };
            return Err(io::Error::new(kind, format!(
                "MCP contract server completion: shutdown_timed_out={timed_out}, child_status={status}, {stderr}"
            )).into());
        }
        Ok(support::McpShutdownReport { status, stderr })
    }
}

#[allow(dead_code)]
impl Drop for McpContractSession {
    fn drop(&mut self) {
        self.stdin.take();
        if let Some(child) = self.child.as_mut() {
            drop(child.kill());
            drop(child.wait());
        }
        self.child.take();
        support::disconnect_mcp_test_responses(&mut self.responses);
        if let Some(reader) = self.stdout_reader.take() {
            drop(reader.join());
        }
        if let Some(reader) = self.stderr_reader.take() {
            drop(reader.join());
        }
    }
}

/// Return one complete MCP response envelope by numeric request id.
fn mcp_response(stdout: &str, id: i64) -> Result<Value, Box<dyn Error>> {
    for line in stdout.lines().filter(|line| !line.trim().is_empty()) {
        let response: Value = serde_json::from_str(line)?;
        if response.get("id").and_then(Value::as_i64) == Some(id) {
            return Ok(response);
        }
    }
    Err(io::Error::other(format!("MCP response {id} is missing")).into())
}

/// Prove that every frozen v0.3.26 and v0.4.0 MCP contract remains intact.
fn assert_frozen_mcp_surfaces_compatible(stdout: &str) -> Result<(), Box<dyn Error>> {
    // 0.5.1 deliberately changes relation defaults/legacy limits. Admit only the
    // reviewed guidance replacements; retain every other frozen schema constraint.
    let relation_limit_description =
        "Row limit: detailed defaults to 10; explicit legacy/analysis to 50; legacy maximum 200.";
    let baseline: Value = serde_json::from_str(include_str!("fixtures/mcp-v0.3.26-tools.json"))?;
    let baseline_tools = baseline
        .get("tools")
        .and_then(Value::as_array)
        .ok_or_else(|| io::Error::other("frozen MCP fixture has no tools array"))?;
    let response = mcp_response(stdout, 2)?;
    let current_tools = response
        .get("result")
        .and_then(|result| result.get("tools"))
        .and_then(Value::as_array)
        .ok_or_else(|| io::Error::other("current MCP tools/list response has no tools array"))?;
    let baseline_by_name = mcp_tools_by_name(baseline_tools)?;
    let current_by_name = mcp_tools_by_name(current_tools)?;
    let missing_tools = baseline_by_name
        .keys()
        .filter(|name| !current_by_name.contains_key(**name))
        .copied()
        .collect::<Vec<_>>();
    if !missing_tools.is_empty() {
        return Err(io::Error::other(format!(
            "MCP inventory removed frozen v0.3.26 tools: missing={missing_tools:?} current={:?}",
            current_by_name.keys().collect::<Vec<_>>()
        ))
        .into());
    }
    for (name, baseline_tool) in baseline_by_name {
        let current_tool = current_by_name
            .get(name)
            .ok_or_else(|| io::Error::other(format!("current MCP tool {name} is missing")))?;
        let expected_description = if name == "atlas_map" {
            Some("Return the current ProjectAtlas map; optionally write a JSON sidecar.")
        } else if name == "atlas_symbol_relations" {
            Some(
                "Navigate anchored detailed relation pages (10 rows, 32 KiB by default); explicit legacy returns only complete small arrays, and analysis remains opt-in.",
            )
        } else {
            baseline_tool.get("description").and_then(Value::as_str)
        };
        if current_tool.get("description").and_then(Value::as_str) != expected_description {
            return Err(io::Error::other(format!(
                "MCP tool description drifted for {name}: expected={expected_description:?}, current={:?}",
                current_tool.get("description")
            ))
            .into());
        }
        let baseline_schema = baseline_tool
            .get("inputSchema")
            .ok_or_else(|| io::Error::other(format!("baseline schema missing for {name}")))?;
        let normalized_schema = if name == "atlas_symbol_relations" {
            require_json_string(
                current_tool,
                &["inputSchema", "properties", "limit", "description"],
                relation_limit_description,
            )?;
            let mut schema = baseline_schema.clone();
            *schema
                .pointer_mut("/properties/limit/description")
                .ok_or_else(|| io::Error::other("frozen relation row guidance missing"))? =
                json!(relation_limit_description);
            Some(schema)
        } else if name == "atlas_purpose_review" {
            Some(inline_legacy_purpose_review_item_schema(baseline_schema)?)
        } else if matches!(
            name,
            "atlas_scan" | "atlas_symbols_build" | "atlas_watch_once"
        ) {
            let mut schema = baseline_schema.clone();
            // Admit the corrected budget prose while retaining every frozen parameter constraint.
            let description = schema
                .pointer_mut("/properties/timeout_seconds/description")
                .ok_or_else(|| io::Error::other("frozen indexing timeout description missing"))?;
            let current_description = current_tool
                .pointer("/inputSchema/properties/timeout_seconds/description")
                .and_then(Value::as_str)
                .ok_or_else(|| io::Error::other("current indexing timeout description missing"))?;
            let normalized = current_description.to_lowercase();
            for fragment in [
                "cooperative indexing-work budget",
                "automatic work-based default",
                "30-minute ceiling",
                "unknown-work fallback",
                "explicit values take precedence",
                "zero refuses",
                "clamped",
                "fail closed",
                "setup after work-control creation",
                "traversal",
                "source hashing",
                "parsing",
                "publication checkpoints",
                "earlier startup/target selection is outside",
            ] {
                if !normalized.contains(fragment) {
                    return Err(io::Error::other(format!(
                        "indexing timeout description for {name} omitted {fragment:?}"
                    ))
                    .into());
                }
            }
            *description = json!(current_description);
            Some(schema)
        } else if name == "atlas_map" {
            let mut schema = baseline_schema.clone();
            schema["properties"]["json"]["description"] =
                json!("Return JSON map content and write the adjacent JSON sidecar when true.");
            schema["properties"]["force"]["description"] =
                json!("Write the requested JSON sidecar even in CI-like environments.");
            Some(schema)
        } else {
            None
        };
        assert_json_contract_subset(
            &format!("{name}.inputSchema"),
            normalized_schema.as_ref().unwrap_or(baseline_schema),
            current_tool
                .get("inputSchema")
                .ok_or_else(|| io::Error::other(format!("current schema missing for {name}")))?,
        )?;
    }
    let v040: Value = serde_json::from_str(include_str!("fixtures/mcp-v0.4.0-schema-delta.json"))?;
    for (field, expected) in [
        ("base", "v0.3.26"),
        ("release", "v0.4.0"),
        (
            "windows_release_sha256",
            "09423b83011ab14fc2254f7ee29edae4c1fc797df167d345aefa1ef9d8bfbcda",
        ),
    ] {
        require_json_string(&v040, &[field], expected)?;
    }
    if v040.get("normalization")
        != Some(&json!([
            "atlas_purpose_review.inputSchema.properties.items.items",
            "atlas_root_set.inputSchema.properties.transition",
            "atlas_search.inputSchema.properties.retrieval_mode"
        ]))
    {
        return Err(io::Error::other(
            "frozen v0.4.0 MCP delta does not declare its exact representation-only normalizations",
        )
        .into());
    }
    let v040_tools = v040
        .get("tools")
        .and_then(Value::as_object)
        .ok_or_else(|| io::Error::other("frozen v0.4.0 MCP delta has no tools object"))?;
    for (name, baseline_schema) in v040_tools {
        let current_schema = current_by_name
            .get(name.as_str())
            .and_then(|tool| tool.get("inputSchema"))
            .ok_or_else(|| io::Error::other(format!("current MCP tool {name} is missing")))?;
        let normalized_baseline = if name == "atlas_symbol_relations" {
            let mut schema = baseline_schema.clone();
            if let Some(description) = schema.pointer_mut("/properties/analysis_mode/description") {
                *description = json!(
                    "Closed analysis mode: `architecture`, `impact`, `trace`, or `entrypoint`."
                );
            }
            for (field, expected) in [
                (
                    "view",
                    "Anchored `detailed` by default; explicit `legacy` returns complete small arrays; `analysis` is opt-in.",
                ),
                (
                    "output_bytes",
                    "Encoded bytes: detailed/legacy default 32768; analysis default 262144; legacy maximum 262144.",
                ),
            ] {
                require_json_string(
                    current_schema,
                    &["properties", field, "description"],
                    expected,
                )?;
                *schema
                    .pointer_mut(&format!("/properties/{field}/description"))
                    .ok_or_else(|| io::Error::other("frozen relation policy guidance missing"))? =
                    json!(expected);
            }
            schema
        } else if name == "atlas_root_set" {
            let mut schema = baseline_schema.clone();
            let transitions = schema
                .pointer_mut("/properties/transition/anyOf/0/oneOf")
                .and_then(Value::as_array_mut)
                .ok_or_else(|| io::Error::other("frozen root transitions are missing"))?;
            transitions.push(json!({
                "description": "Explicitly adopt the selected native root for an intact schema-19 database.",
                "type": "string",
                "const": "adopt_legacy"
            }));
            schema
        } else {
            baseline_schema.clone()
        };
        assert_json_contract_subset(
            &format!("{name}.inputSchema"),
            &normalized_baseline,
            current_schema,
        )?;
    }
    for name in [
        "atlas_session_brief",
        "atlas_file_summary",
        "atlas_symbol_relations",
    ] {
        let properties = current_by_name[name]
            .get("inputSchema")
            .and_then(|schema| schema.get("properties"))
            .and_then(Value::as_object)
            .ok_or_else(|| io::Error::other(format!("current properties missing for {name}")))?;
        if !properties.contains_key("compact") {
            return Err(io::Error::other(format!(
                "additive compact opt-in is missing from {name}"
            ))
            .into());
        }
    }
    for name in [
        "atlas_init",
        "atlas_map",
        "atlas_root",
        "atlas_config",
        "atlas_ignore_list",
        "atlas_ignore_init_gitignore",
        "atlas_ignore_add",
        "atlas_ignore_remove",
        "atlas_scan",
        "atlas_overview",
        "atlas_folders",
        "atlas_files",
        "atlas_next",
        "atlas_outline",
        "atlas_file_summary",
        "atlas_search",
        "atlas_slice",
        "atlas_symbols_build",
        "atlas_symbols",
        "atlas_symbol_relations",
        "atlas_health",
        "atlas_health_resolve",
        "atlas_lint",
        "atlas_token_report",
        "atlas_parity_report",
        "atlas_settings",
        "atlas_watch_status",
        "atlas_watch_once",
        "atlas_strip_legacy_purpose",
        "atlas_reset_index",
        "atlas_mcp_config",
        "atlas_session_brief",
        "atlas_purpose_queue",
        "atlas_purpose_set",
        "atlas_purpose_review",
    ] {
        let schema_properties = current_by_name
            .get(name)
            .and_then(|tool| tool.get("inputSchema"))
            .and_then(|schema| schema.get("properties"))
            .and_then(Value::as_object)
            .ok_or_else(|| io::Error::other(format!("current MCP tool {name} is missing")))?;
        for property in ["project_path", "worktree"] {
            if !schema_properties.contains_key(property) {
                return Err(io::Error::other(format!(
                    "root-scoped MCP tool {name} omitted {property}"
                ))
                .into());
            }
        }
    }
    for (name, properties) in [
        ("atlas_worktree_list", &["include_retired"][..]),
        ("atlas_worktree_add", &["worktree", "alias"][..]),
        ("atlas_worktree_remove", &["worktree"][..]),
    ] {
        let schema_properties = current_by_name
            .get(name)
            .and_then(|tool| tool.get("inputSchema"))
            .and_then(|schema| schema.get("properties"))
            .and_then(Value::as_object)
            .ok_or_else(|| io::Error::other(format!("current MCP tool {name} is missing")))?;
        for property in properties {
            if !schema_properties.contains_key(*property) {
                return Err(io::Error::other(format!(
                    "current MCP tool {name} omitted {property}"
                ))
                .into());
            }
        }
    }
    Ok(())
}

/// Index MCP tool definitions by their stable public name.
fn mcp_tools_by_name(tools: &[Value]) -> Result<BTreeMap<&str, &Value>, Box<dyn Error>> {
    let mut indexed = BTreeMap::new();
    for tool in tools {
        let name = tool
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| io::Error::other("MCP tool has no name"))?;
        if indexed.insert(name, tool).is_some() {
            return Err(io::Error::other(format!("duplicate MCP tool name {name}")).into());
        }
    }
    Ok(indexed)
}

/// Require the concrete JSON Schema subset consumed by the supported Codex bridge.
fn assert_codex_bridge_compatible_input_schemas(tools: &[Value]) -> Result<(), Box<dyn Error>> {
    let tools_by_name = mcp_tools_by_name(tools)?;
    for (name, tool) in &tools_by_name {
        let schema = tool
            .get("inputSchema")
            .ok_or_else(|| io::Error::other(format!("{name} omitted inputSchema")))?;
        assert_self_contained_input_schema(&format!("{name}.inputSchema"), schema)?;
    }

    let item_schema = tools_by_name
        .get("atlas_purpose_review")
        .and_then(|tool| tool.get("inputSchema"))
        .and_then(|schema| schema.pointer("/properties/items/items"))
        .ok_or_else(|| io::Error::other("atlas_purpose_review omitted its item schema"))?;
    if item_schema.get("type").and_then(Value::as_str) != Some("object") {
        return Err(io::Error::other(format!(
            "atlas_purpose_review item schema is not a concrete object: {item_schema}"
        ))
        .into());
    }
    let required = item_schema
        .get("required")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<BTreeSet<_>>();
    if required != BTreeSet::from(["path"]) {
        return Err(io::Error::other(format!(
            "atlas_purpose_review item required fields drifted: {required:?}"
        ))
        .into());
    }
    let properties = item_schema
        .get("properties")
        .and_then(Value::as_object)
        .ok_or_else(|| io::Error::other("atlas_purpose_review item omitted properties"))?;
    for (name, expected_type) in [
        ("path", "string"),
        ("purpose", "string"),
        ("confirm_existing", "boolean"),
        ("task", "string"),
        ("work_key", "string"),
        ("state_token", "string"),
    ] {
        let property = properties.get(name).ok_or_else(|| {
            io::Error::other(format!(
                "atlas_purpose_review item omitted property {name:?}"
            ))
        })?;
        if !schema_declares_type(property, expected_type) {
            return Err(io::Error::other(format!(
                "atlas_purpose_review item property {name:?} omitted type {expected_type:?}: {property}"
            ))
            .into());
        }
    }
    if required_members_present(item_schema, &serde_json::json!({}))
        || !required_members_present(item_schema, &serde_json::json!({"path": "src/lib.rs"}))
    {
        return Err(io::Error::other(
            "atlas_purpose_review item schema does not make missing path host-rejectable",
        )
        .into());
    }
    Ok(())
}

/// Reject definitions or references anywhere in a self-contained input schema.
fn assert_self_contained_input_schema(path: &str, value: &Value) -> Result<(), Box<dyn Error>> {
    match value {
        Value::Object(object) => {
            for (key, child) in object {
                if matches!(key.as_str(), "$defs" | "definitions" | "$ref") {
                    return Err(io::Error::other(format!(
                        "Codex-facing schema retained reference member {path}.{key}"
                    ))
                    .into());
                }
                assert_self_contained_input_schema(&format!("{path}.{key}"), child)?;
            }
        }
        Value::Array(values) => {
            for (index, child) in values.iter().enumerate() {
                assert_self_contained_input_schema(&format!("{path}[{index}]"), child)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Return whether one field schema admits the expected JSON primitive type.
fn schema_declares_type(schema: &Value, expected: &str) -> bool {
    schema.get("type").is_some_and(|value| match value {
        Value::String(value) => value == expected,
        Value::Array(values) => values.iter().any(|value| value.as_str() == Some(expected)),
        _ => false,
    })
}

/// Apply the advertised required-object members to one host-side candidate.
fn required_members_present(schema: &Value, candidate: &Value) -> bool {
    let Some(candidate) = candidate.as_object() else {
        return false;
    };
    schema
        .get("required")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .all(|required| candidate.contains_key(required))
}

/// Normalize the one frozen v0.3.26 nested schema whose representation is now inline.
fn inline_legacy_purpose_review_item_schema(schema: &Value) -> Result<Value, Box<dyn Error>> {
    let mut schema = schema.clone();
    let object = schema
        .as_object_mut()
        .ok_or_else(|| io::Error::other("legacy purpose-review schema is not an object"))?;
    let definitions = object
        .remove("$defs")
        .and_then(|value| value.as_object().cloned())
        .ok_or_else(|| io::Error::other("legacy purpose-review schema omitted $defs"))?;
    let item = definitions
        .get("AtlasPurposeReviewItem")
        .cloned()
        .ok_or_else(|| io::Error::other("legacy purpose-review item definition is missing"))?;
    let item_schema = schema
        .pointer_mut("/properties/items/items")
        .ok_or_else(|| io::Error::other("legacy purpose-review item reference is missing"))?;
    *item_schema = item;
    Ok(schema)
}

/// Require every frozen JSON contract member while permitting additive object properties.
fn assert_json_contract_subset(
    path: &str,
    baseline: &Value,
    current: &Value,
) -> Result<(), Box<dyn Error>> {
    match (baseline, current) {
        (Value::Object(baseline), Value::Object(current)) => {
            for (key, baseline_value) in baseline {
                let current_value = current.get(key).ok_or_else(|| {
                    io::Error::other(format!("legacy MCP schema member {path}.{key} is missing"))
                })?;
                assert_json_contract_subset(
                    &format!("{path}.{key}"),
                    baseline_value,
                    current_value,
                )?;
            }
            Ok(())
        }
        _ if baseline == current => Ok(()),
        _ => Err(io::Error::other(format!(
            "legacy MCP schema value drifted at {path}: baseline={baseline}, current={current}"
        ))
        .into()),
    }
}

/// Require that a real CLI summary reports a caller for a named function.
fn assert_summary_called_by(
    repo: &std::path::Path,
    db: &std::path::Path,
    file_path: &str,
    function_name: &str,
    expected_caller: &str,
) -> Result<(), Box<dyn Error>> {
    let summary_json = json_summary_command(repo, db, file_path)?;
    let function = summary_json["functions"]
        .as_array()
        .and_then(|functions| {
            functions
                .iter()
                .find(|function| function["name"].as_str() == Some(function_name))
        })
        .ok_or_else(|| io::Error::other(format!("function {function_name} missing")))?;
    let called_by = function["called_by"]
        .as_array()
        .ok_or_else(|| io::Error::other(format!("called_by missing for {function_name}")))?;
    if called_by
        .iter()
        .any(|caller| caller.as_str() == Some(expected_caller))
    {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "expected {function_name} in {file_path} to be called by {expected_caller}, found {called_by:?}"
        ))
        .into())
    }
}

/// Generate one harness-specific MCP config document.
fn mcp_config_for_harness(repo: &Path, db: &Path, harness: &str) -> Result<Value, Box<dyn Error>> {
    let output = Command::cargo_bin("projectatlas")?
        .current_dir(repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(db)
        .arg("mcp-config")
        .arg("--harness")
        .arg(harness)
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "mcp-config --harness {harness} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ))
        .into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// Generate one harness-specific MCP config document with nearest-project startup routing.
fn mcp_config_for_harness_with_nearest(
    repo: &Path,
    db: &Path,
    harness: &str,
) -> Result<Value, Box<dyn Error>> {
    let output = Command::cargo_bin("projectatlas")?
        .current_dir(repo)
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(db)
        .arg("mcp-config")
        .arg("--harness")
        .arg(harness)
        .arg("--nearest-project")
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "mcp-config --harness {harness} --nearest-project failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ))
        .into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// Extract a launchable MCP command and arguments from a generated config.
fn mcp_command_and_args(
    config: &Value,
) -> Result<(std::path::PathBuf, Vec<String>), Box<dyn Error>> {
    let command = json_string_at(config, &["mcpServers", "projectatlas", "command"])?;
    let args = json_at(config, &["mcpServers", "projectatlas", "args"])?
        .as_array()
        .ok_or_else(|| io::Error::other("mcp args missing"))?
        .iter()
        .map(|value| {
            value
                .as_str()
                .map(ToString::to_string)
                .ok_or_else(|| io::Error::other("mcp arg was not a string"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((std::path::PathBuf::from(command), args))
}

/// Return a nested `JSON` string.
fn json_string_at<'a>(value: &'a Value, path: &[&str]) -> Result<&'a str, Box<dyn Error>> {
    json_at(value, path)?
        .as_str()
        .ok_or_else(|| io::Error::other(format!("expected string at {path:?}")).into())
}

/// Require a nested signed JSON integer value to be greater than a threshold.
fn require_json_i64_greater_than(
    value: &Value,
    path: &[&str],
    threshold: i64,
) -> Result<(), Box<dyn Error>> {
    let current = json_at(value, path)?;
    let actual = current
        .as_i64()
        .ok_or_else(|| io::Error::other(format!("expected signed integer at {path:?}")))?;
    if actual > threshold {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "expected {path:?} to be greater than {threshold}, found {actual}"
        ))
        .into())
    }
}

#[test]
fn composer_shaped_php_cli_mcp_and_incremental_refresh_agree() -> Result<(), Box<dyn Error>> {
    const PHP_NAMESPACE_DIR: &str = "Atlas";
    const COMPOSER_VENDOR_DIR: &str = "vendor";
    let guidance_sources = [
        (
            "src/page.php",
            "<main>static</main><?php function render(): void { helper(); } ?>",
            "render",
        ),
        (
            "src/broken.php",
            "<?php function recovered(): void {} function broken( { $unknown->();",
            "recovered",
        ),
    ];

    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&repo)?;
    fs::create_dir_all(repo.join(SRC_DIR_NAME).join(PHP_NAMESPACE_DIR))?;
    fs::create_dir_all(repo.join(COMPOSER_VENDOR_DIR))?;
    fs::create_dir(repo.join("generated"))?;
    fs::write(repo.join(".gitignore"), "/generated/\n")?;
    let generated_path = repo.join("generated/container.php");
    let generated_source = "<?php // Generated; edit the authored service definition.\nfunction generatedOnlyBinding(): void {}\n";
    fs::write(&generated_path, generated_source)?;
    for (path, source, _) in guidance_sources {
        fs::write(repo.join(path), source)?;
    }
    fs::write(
        repo.join(COMPOSER_JSON_FILE_NAME),
        r#"{
  "name": "atlas/composer-fixture",
  "autoload": {"psr-4": {"Atlas\\": "src/"}}
}
"#,
    )?;
    fs::write(
        repo.join(COMPOSER_VENDOR_DIR).join("autoload.php"),
        "<?php\n",
    )?;
    fs::write(
        repo.join(COMPOSER_VENDOR_DIR).join("bootstrap.php"),
        "<?php\n",
    )?;
    fs::write(repo.join(COMPOSER_VENDOR_DIR).join("config.php"), "<?php\n")?;
    let source = r#"<?php
namespace Atlas\Package;

use Vendor\{Boot\Kernel as RuntimeKernel, Support\Logger};
use Vendor\Contracts\Service as ServiceContract;

require ('vendor\\bootstrap.php');
include_once ("vendor/config.php");
require BOOTSTRAP;
include_once($dynamicConfig);
require "config/${name}.php";

final class Service implements ServiceContract {
    public function boot(): void {
        self::prepare();
        parent::boot();
        static::finish();
        RuntimeKernel::start();
        $object->save();
        $object?->save();
    }

    private static function prepare(): void {}
}

function helper(): void {}
function save(): void {}
"#;
    let source_path = repo
        .join(SRC_DIR_NAME)
        .join(PHP_NAMESPACE_DIR)
        .join("Service.php");
    fs::write(&source_path, source)?;
    let db = temp.path().join("composer-php.db");
    let executable = mcp_contract_executable();

    let scan = Command::new(&executable)
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args(["scan", "."])
        .output()?;
    if !scan.status.success() {
        return Err(io::Error::other(format!(
            "Composer-shaped PHP CLI scan failed: {}",
            String::from_utf8_lossy(&scan.stderr)
        ))
        .into());
    }
    let scan: Value = serde_json::from_slice(&scan.stdout)?;
    require_json_usize_at_least(&scan, &["overview", "files"], 5)?;
    require_json_usize_at_least(&scan, &["symbols", "parsed"], 1)?;

    let assert_summary = |summary: &Value| -> Result<(), Box<dyn Error>> {
        require_json_string(
            summary,
            &["file_summary", "file_path"],
            "src/Atlas/Service.php",
        )?;
        require_json_string(summary, &["file_summary", "language"], "php")?;
        require_json_string(
            summary,
            &["file_summary", "parser_kind"],
            "fallback-symbol-graph",
        )?;
        require_json_string(summary, &["file_summary", "summary_status"], "fallback")?;
        require_json_string(
            summary,
            &["file_summary", "coverage", "parser"],
            "tree-sitter",
        )?;
        require_json_usize_at_least(
            summary,
            &["file_summary", "coverage", "states", "partial"],
            1,
        )?;
        require_json_usize_at_least(summary, &["file_summary", "coverage", "omitted"], 1)?;
        let file_summary = json_at(summary, &["file_summary"])?;
        let imports = json_at(file_summary, &["imports"])?
            .as_array()
            .ok_or_else(|| io::Error::other("PHP summary imports were not an array"))?;
        for target in [
            "Vendor\\Boot\\Kernel",
            "Vendor\\Support\\Logger",
            "Vendor\\Contracts\\Service",
            "vendor\\bootstrap.php",
            "vendor/config.php",
        ] {
            if !imports.iter().any(|value| value.as_str() == Some(target)) {
                return Err(io::Error::other(format!(
                    "PHP summary omitted exact import target {target}: {imports:?}"
                ))
                .into());
            }
        }
        for rejected in ["BOOTSTRAP", "$dynamicConfig", "config/", "${name}"] {
            if imports.iter().any(|value| {
                value
                    .as_str()
                    .is_some_and(|candidate| candidate.contains(rejected))
            }) {
                return Err(io::Error::other(format!(
                    "PHP summary published rejected import target {rejected}: {imports:?}"
                ))
                .into());
            }
        }
        let classes = json_at(file_summary, &["classes"])?
            .as_array()
            .ok_or_else(|| io::Error::other("PHP summary classes were not an array"))?;
        let service = classes
            .iter()
            .find(|symbol| symbol.get("name").and_then(Value::as_str) == Some("Service"))
            .ok_or_else(|| io::Error::other("PHP summary omitted Service class"))?;
        if service.get("exported").and_then(Value::as_bool) != Some(true) {
            return Err(
                io::Error::other(format!("PHP Service class was not exported: {service}")).into(),
            );
        }
        let methods = json_at(file_summary, &["methods"])?
            .as_array()
            .ok_or_else(|| io::Error::other("PHP summary methods were not an array"))?;
        let boot = methods
            .iter()
            .find(|symbol| symbol.get("name").and_then(Value::as_str) == Some("boot"))
            .ok_or_else(|| io::Error::other("PHP summary omitted boot method"))?;
        require_json_string_from_value(boot, "parent", "Service")?;
        require_json_contains_from_value(boot, "signature", "public function boot")?;
        let calls = json_at(file_summary, &["calls"])?
            .as_array()
            .ok_or_else(|| io::Error::other("PHP summary calls were not an array"))?;
        for target in [
            "self::prepare",
            "parent::boot",
            "static::finish",
            "RuntimeKernel::start",
        ] {
            if !calls.iter().any(|call| {
                call.get("target").and_then(Value::as_str) == Some(target)
                    && call.get("source").and_then(Value::as_str) == Some("boot")
            }) {
                return Err(io::Error::other(format!(
                    "PHP summary omitted exact call {target}: {calls:?}"
                ))
                .into());
            }
        }
        if calls
            .iter()
            .any(|call| call.get("target").and_then(Value::as_str) == Some("save"))
        {
            return Err(io::Error::other(format!(
                "PHP summary published dynamic member call as save: {calls:?}"
            ))
            .into());
        }
        Ok(())
    };

    let cli_summary = json_summary_command(&repo, &db, "src/Atlas/Service.php")?;
    assert_summary(&json!({"file_summary": cli_summary}))?;

    let run_cli_relations = || -> Result<Value, Box<dyn Error>> {
        let output = Command::new(&executable)
            .current_dir(&repo)
            .env("PROJECTATLAS_NO_TELEMETRY", "1")
            .arg("--format")
            .arg("json")
            .arg("--db")
            .arg(&db)
            .args([
                "symbols",
                "relations",
                "--view",
                "legacy",
                "--file",
                "src/Atlas/Service.php",
                "--limit",
                "100",
            ])
            .output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "Composer-shaped PHP CLI relations failed: {}",
                String::from_utf8_lossy(&output.stderr)
            ))
            .into());
        }
        let rows: Value = serde_json::from_slice(&output.stdout)?;
        Ok(json!({"symbol_relations": rows}))
    };
    let assert_relations = |relations: &Value, refreshed: bool| -> Result<(), Box<dyn Error>> {
        let rows = json_at(relations, &["symbol_relations"])?
            .as_array()
            .ok_or_else(|| io::Error::other("PHP relations were not an array"))?;
        let first_call = if refreshed {
            "self::refresh"
        } else {
            "self::prepare"
        };
        for (kind, source, target) in [
            ("imports", "<module>", "Vendor\\Boot\\Kernel"),
            ("imports", "<module>", "vendor\\bootstrap.php"),
            ("calls", "boot", first_call),
            ("calls", "boot", "parent::boot"),
            ("calls", "boot", "static::finish"),
            ("calls", "boot", "RuntimeKernel::start"),
        ] {
            let row = rows.iter().find(|row| {
                row.get("kind").and_then(Value::as_str) == Some(kind)
                    && row
                        .get("source")
                        .or_else(|| row.get("source_name"))
                        .and_then(Value::as_str)
                        == Some(source)
                    && row
                        .get("target")
                        .or_else(|| row.get("target_name"))
                        .and_then(Value::as_str)
                        == Some(target)
            });
            let row = row.ok_or_else(|| {
                io::Error::other(format!(
                    "PHP relations omitted {kind} {source}->{target}: {rows:?}"
                ))
            })?;
            require_json_string_from_value(row, "path", "src/Atlas/Service.php")?;
            let expected_context = if kind == "calls" {
                format!("{target}()")
            } else if target == "vendor\\bootstrap.php" {
                r"require ('vendor\\bootstrap.php')".to_string()
            } else {
                target.to_string()
            };
            require_json_string_from_value(row, "context", &expected_context)?;
            if row.get("line").and_then(Value::as_u64).unwrap_or_default() == 0 {
                return Err(io::Error::other(format!(
                    "PHP relation {kind} {source}->{target} omitted source line: {row}"
                ))
                .into());
            }
        }
        for rejected in ["BOOTSTRAP", "$dynamicConfig", "config/", "${name}"] {
            if rows.iter().any(|row| {
                row.get("kind").and_then(Value::as_str) == Some("imports")
                    && row
                        .get("target")
                        .or_else(|| row.get("target_name"))
                        .and_then(Value::as_str)
                        .is_some_and(|target| target.contains(rejected))
            }) {
                return Err(io::Error::other(format!(
                    "PHP relations published rejected import {rejected}: {rows:?}"
                ))
                .into());
            }
        }
        if rows.iter().any(|row| {
            row.get("kind").and_then(Value::as_str) == Some("calls")
                && row
                    .get("target")
                    .or_else(|| row.get("target_name"))
                    .and_then(Value::as_str)
                    == Some("save")
        }) {
            return Err(io::Error::other(format!(
                "PHP relations published dynamic member call as save: {rows:?}"
            ))
            .into());
        }
        Ok(())
    };
    let cli_relations = run_cli_relations()?;
    assert_relations(&cli_relations, false)?;

    let cli_slice = Command::new(&executable)
        .current_dir(&repo)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .arg("--format")
        .arg("json")
        .arg("--db")
        .arg(&db)
        .args([
            "symbols",
            "slice",
            "src/Atlas/Service.php",
            "boot",
            "--symbol-parent",
            "Service",
            "--symbol-kind",
            "method",
        ])
        .output()?;
    if !cli_slice.status.success() {
        return Err(io::Error::other(format!(
            "Composer-shaped PHP CLI slice failed: {}",
            String::from_utf8_lossy(&cli_slice.stderr)
        ))
        .into());
    }
    let cli_slice: Value = serde_json::from_slice(&cli_slice.stdout)?;
    let cli_slice = json!({"slice": cli_slice});
    require_json_string(&cli_slice, &["slice", "path"], "src/Atlas/Service.php")?;
    require_json_contains(&cli_slice, &["slice", "content"], "self::prepare()")?;
    require_json_contains(&cli_slice, &["slice", "content"], "static::finish()")?;

    let mut mcp = McpContractSession::spawn(&executable, &repo, &db)?;
    let operation = (|| -> Result<(), Box<dyn Error>> {
        let generated_search = Command::new(&executable)
            .current_dir(&repo)
            .arg("--format")
            .arg("json")
            .arg("--db")
            .arg(&db)
            .args(["search", "generatedOnlyBinding", "--file-pattern", "*.php"])
            .output()?;
        if !generated_search.status.success() {
            return Err(io::Error::other(format!(
                "PHP generated-source search failed: {}",
                String::from_utf8_lossy(&generated_search.stderr)
            ))
            .into());
        }
        let cli_search: Value = serde_json::from_slice(&generated_search.stdout)?;
        let mcp_search: Value = toon_format::decode_default(&mcp.call_tool(
            "atlas_search",
            &json!({"pattern": "generatedOnlyBinding", "file_pattern": "*.php"}),
        )?)?;
        require_json_usize(&cli_search, &["total"], 0)?;
        require_json_usize(&mcp_search, &["search", "total"], 0)?;
        if fs::read_to_string(&generated_path)? != generated_source {
            return Err(io::Error::other("PHP navigation changed generated source").into());
        }
        for (path, source, declaration) in guidance_sources {
            let cli = json_summary_command(&repo, &db, path)?;
            let response: Value = toon_format::decode_default(
                &mcp.call_tool("atlas_file_summary", &json!({"file": path, "limit": 20}))?,
            )?;
            let mcp_summary = json_at(&response, &["file_summary"])?;
            for summary in [&cli, mcp_summary] {
                require_json_string_from_value(summary, "language", "php")?;
                if path == "src/broken.php" {
                    require_json_string_from_value(summary, "summary_status", "fallback")?;
                }
                let functions = json_at(summary, &["functions"])?
                    .as_array()
                    .ok_or_else(|| io::Error::other("PHP guidance functions are missing"))?;
                if !functions
                    .iter()
                    .any(|symbol| symbol.get("name").and_then(Value::as_str) == Some(declaration))
                {
                    return Err(io::Error::other(format!(
                        "PHP guidance lost the navigable declaration {path}:{declaration}"
                    ))
                    .into());
                }
            }
            let slice: Value = toon_format::decode_default(&mcp.call_tool(
                "atlas_slice",
                &json!({"file": path, "start_line": 1, "end_line": 1}),
            )?)?;
            require_json_string(&slice, &["slice", "path"], path)?;
            require_json_contains(&slice, &["slice", "content"], source)?;
        }
        let initialized_summary: Value = toon_format::decode_default(&mcp.call_tool(
            "atlas_file_summary",
            &json!({"file": "src/Atlas/Service.php", "limit": 20}),
        )?)?;
        assert_summary(&initialized_summary)?;
        let mcp_relations: Value = toon_format::decode_default(&mcp.call_tool(
            "atlas_symbol_relations",
            &json!({"file": "src/Atlas/Service.php", "view": "legacy", "limit": 100}),
        )?)?;
        assert_relations(&mcp_relations, false)?;
        let mcp_slice: Value = toon_format::decode_default(&mcp.call_tool(
            "atlas_slice",
            &json!({
                "file": "src/Atlas/Service.php",
                "symbol": "boot",
                "symbol_parent": "Service",
                "symbol_kind": "method",
                "output_bytes": 16_384
            }),
        )?)?;
        require_json_string(&mcp_slice, &["slice", "path"], "src/Atlas/Service.php")?;
        require_json_contains(&mcp_slice, &["slice", "content"], "self::prepare()")?;
        require_json_contains(&mcp_slice, &["slice", "content"], "static::finish()")?;

        let refreshed_source = source
            .replace("self::prepare()", "self::refresh()")
            .replace(
                "function helper(): void {}",
                "function refreshed(): void {}",
            );
        fs::write(&source_path, refreshed_source)?;
        let refresh_report = run_watch_once_report(&repo, &db)?;
        if !refresh_report.contains("watch:") || !refresh_report.contains("parsed:") {
            return Err(io::Error::other(format!(
                "PHP incremental refresh did not report a bounded watch pass: {refresh_report}"
            ))
            .into());
        }
        let refreshed_summary = json_summary_command(&repo, &db, "src/Atlas/Service.php")?;
        assert_summary_after_refresh(&json!({"file_summary": refreshed_summary}))?;
        let refreshed_cli_relations = run_cli_relations()?;
        assert_relations(&refreshed_cli_relations, true)?;
        let refreshed_mcp_summary: Value = toon_format::decode_default(&mcp.call_tool(
            "atlas_file_summary",
            &json!({"file": "src/Atlas/Service.php", "limit": 20}),
        )?)?;
        assert_summary_after_refresh(&refreshed_mcp_summary)?;
        let refreshed_mcp_relations: Value = toon_format::decode_default(&mcp.call_tool(
            "atlas_symbol_relations",
            &json!({"file": "src/Atlas/Service.php", "view": "legacy", "limit": 100}),
        )?)?;
        assert_relations(&refreshed_mcp_relations, true)?;
        Ok(())
    })();
    complete_mcp_test_after_shutdown(operation, || mcp.shutdown())?;
    Ok(())
}

/// Require one exact nested string from an already selected JSON object.
fn require_json_string_from_value(
    value: &Value,
    key: &str,
    expected: &str,
) -> Result<(), Box<dyn Error>> {
    if value.get(key).and_then(Value::as_str) == Some(expected) {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "expected {key:?} to equal {expected:?}, found {value}"
        ))
        .into())
    }
}

/// Require one summary to contain only the newly refreshed function fact.
fn assert_summary_after_refresh(summary: &Value) -> Result<(), Box<dyn Error>> {
    let file_summary = json_at(summary, &["file_summary"])?;
    let functions = json_at(file_summary, &["functions"])?
        .as_array()
        .ok_or_else(|| io::Error::other("refreshed PHP functions were not an array"))?;
    if functions
        .iter()
        .any(|symbol| symbol.get("name").and_then(Value::as_str) == Some("helper"))
        || !functions
            .iter()
            .any(|symbol| symbol.get("name").and_then(Value::as_str) == Some("refreshed"))
    {
        return Err(io::Error::other(format!(
            "PHP incremental refresh retained stale or omitted new function: {functions:?}"
        ))
        .into());
    }
    let calls = json_at(file_summary, &["calls"])?
        .as_array()
        .ok_or_else(|| io::Error::other("refreshed PHP calls were not an array"))?;
    if calls
        .iter()
        .any(|call| call.get("target").and_then(Value::as_str) == Some("self::prepare"))
        || !calls.iter().any(|call| {
            call.get("target").and_then(Value::as_str) == Some("self::refresh")
                && call.get("source").and_then(Value::as_str) == Some("boot")
        })
    {
        return Err(io::Error::other(format!(
            "PHP incremental refresh retained stale or omitted new call: {calls:?}"
        ))
        .into());
    }
    Ok(())
}

/// Require one exact summary string to contain a substring.
fn require_json_contains_from_value(
    value: &Value,
    key: &str,
    expected: &str,
) -> Result<(), Box<dyn Error>> {
    let actual = value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| io::Error::other(format!("missing string field {key:?} in {value}")))?;
    if actual.contains(expected) {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "expected {key:?} to contain {expected:?}, found {actual:?}"
        ))
        .into())
    }
}

fn docx_wps_text_box(content: &str) -> String {
    format!(
        concat!(
            "<w:drawing><wp:inline xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\">",
            "<wp:extent cx=\"914400\" cy=\"914400\"/><wp:docPr id=\"1\" name=\"Text box\"/>",
            "<a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">",
            "<a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\">",
            "<wps:wsp xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\">",
            "<wps:cNvSpPr txBox=\"1\"/><wps:spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></wps:spPr><wps:txbx><w:txbxContent>{}</w:txbxContent></wps:txbx>",
            "<wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing>"
        ),
        content
    )
}

#[test]
fn docx_symbols_and_partial_coverage_survive_scan_reopen_and_watch() -> Result<(), Box<dyn Error>> {
    const SOURCE_DIR: &str = "src";
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join("docx-symbol-publication");
    fs::create_dir_all(repo.join("docs"))?;
    fs::create_dir_all(repo.join(SOURCE_DIR))?;
    fs::create_dir_all(repo.join(ATLAS_DIR_NAME))?;
    fs::write(
        repo.join(SOURCE_DIR).join("lib.rs"),
        "pub fn still_indexed() {}\n",
    )?;
    fs::write(
        repo.join(ATLAS_DIR_NAME).join("config.toml"),
        "[project]\nroot = \".\"\n",
    )?;
    let document = repo.join("docs/symbols.docx");
    let write_docx = |repeated: bool,
                      live_field: bool,
                      header_relationship: Option<&str>|
     -> Result<(), Box<dyn Error>> {
        let mut archive = ZipWriter::new(fs::File::create(&document)?);
        let field = if live_field { "<w:pgNum/>" } else { "" };
        let header_relationship = header_relationship.unwrap_or(
            r#"<Relationship Id="h" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>"#,
        );
        let document_relationships = format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{header_relationship}<Relationship Id="f" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/><Relationship Id="n" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/><Relationship Id="e" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/endnotes" Target="endnotes.xml"/><Relationship Id="c" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/><Relationship Id="s" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/></Relationships>"#
        );
        let main = format!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body><w:p><w:r><w:t>Before</w:t><w:sym w:font="Wingdings" w:char="F03A"/>{field}<w:t>After</w:t>{}</w:r></w:p><w:p><w:pPr><w:framePr/></w:pPr><w:r><w:sym w:font="Wingdings" w:char="F03A"/></w:r></w:p><w:p><w:r><w:footnoteReference w:id="2"/><w:endnoteReference w:id="3"/><w:commentReference w:id="4"/></w:r></w:p><w:sectPr><w:headerReference r:id="h"/><w:footerReference r:id="f"/></w:sectPr></w:body></w:document>"#,
            docx_wps_text_box("<w:p><w:r><w:sym w:font=\"Symbol\" w:char=\"F061\"/></w:r></w:p>")
        );
        let parts = [
            (
                "[Content_Types].xml",
                r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/><Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/><Override PartName="/word/footnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml"/><Override PartName="/word/endnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.endnotes+xml"/><Override PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/></Types>"#,
            ),
            (
                "_rels/.rels",
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="main" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
            ),
            ("word/document.xml", main.as_str()),
            (
                "word/_rels/document.xml.rels",
                document_relationships.as_str(),
            ),
            (
                "word/footer1.xml",
                r#"<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:t>Footer</w:t><w:sym w:font="Wingdings" w:char="F03A"/></w:r></w:p></w:ftr>"#,
            ),
            (
                "word/footnotes.xml",
                r#"<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:footnote w:id="0" w:type="separator"><w:p><w:r><w:sym w:font="Symbol" w:char="F061"/></w:r></w:p></w:footnote><w:footnote w:id="2"><w:p><w:r><w:t>Footnote</w:t><w:sym w:font="Wingdings" w:char="F03A"/></w:r></w:p></w:footnote></w:footnotes>"#,
            ),
            (
                "word/endnotes.xml",
                r#"<w:endnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:endnote w:id="0" w:type="separator"><w:p><w:r><w:sym w:font="Symbol" w:char="F061"/></w:r></w:p></w:endnote><w:endnote w:id="3"><w:p><w:r><w:t>Endnote</w:t><w:sym w:font="Wingdings" w:char="F03A"/></w:r></w:p></w:endnote></w:endnotes>"#,
            ),
            (
                "word/comments.xml",
                r#"<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:comment w:id="4"><w:p><w:r><w:t>Comment</w:t><w:sym w:font="Wingdings" w:char="F03A"/></w:r></w:p></w:comment></w:comments>"#,
            ),
            (
                "word/settings.xml",
                r#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:footnotePr><w:footnote w:id="0"/></w:footnotePr><w:endnotePr><w:endnote w:id="0"/></w:endnotePr></w:settings>"#,
            ),
        ];
        for (name, xml) in parts {
            archive.start_file(name, FileOptions::default())?;
            archive.write_all(xml.as_bytes())?;
        }
        archive.start_file("word/header1.xml", FileOptions::default())?;
        let extra = if repeated {
            r#"<w:sym w:font="Wingdings" w:char="F03A"/>"#
        } else {
            ""
        };
        write!(
            archive,
            "<w:hdr xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:p><w:r><w:t>Header</w:t><w:sym w:font=\"Wingdings\" w:char=\"F03A\"/>{extra}</w:r></w:p></w:hdr>"
        )?;
        archive.finish()?;
        Ok(())
    };
    write_docx(false, false, None)?;
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    run_scan(&repo, &database)?;
    let verify = |expected: usize| -> Result<(), Box<dyn Error>> {
        let store = Connection::open(&database)?;
        let signatures = store.prepare("SELECT signature FROM symbols WHERE path = 'docs/symbols.docx' AND name LIKE 'document-symbol-%' ORDER BY name")?
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        if signatures.len() != expected
            || signatures.iter().collect::<BTreeSet<_>>().len() != expected
            || !signatures.iter().all(|signature| {
                signature.contains("font=Some(\"Wingdings\");code=F03A")
                    || signature.contains("font=Some(\"Symbol\");code=F061")
            })
            || [
                ("word/document.xml", 3),
                ("word/header1.xml", expected - 9),
                ("word/footer1.xml", 1),
                ("word/footnotes.xml", 2),
                ("word/endnotes.xml", 2),
                ("word/comments.xml", 1),
            ]
            .iter()
            .any(|(part, count)| {
                signatures
                    .iter()
                    .filter(|signature| signature.contains(&format!("part={part};")))
                    .count()
                    != *count
            })
        {
            return Err(io::Error::other(format!(
                "persisted DOCX symbols lost part or occurrence: {signatures:?}"
            ))
            .into());
        }
        let visible_count =
            AtlasStore::open(&database)?.symbol_count_for_path("docs/symbols.docx")?;
        let raw_count: i64 = store.query_row(
            "SELECT COUNT(*) FROM symbols WHERE path = 'docs/symbols.docx'",
            [],
            |row| row.get(0),
        )?;
        if raw_count != i64::try_from(visible_count)? + 1 {
            return Err(io::Error::other(format!(
                "DOCX visible symbol count {visible_count} did not exclude one internal marker from {raw_count} stored rows"
            )).into());
        }
        if AtlasStore::open(&database)?
            .load_symbols(Some("docs/symbols.docx"), None, 20)?
            .iter()
            .any(|symbol| symbol.name == "document-text-coverage")
        {
            return Err(
                io::Error::other("raw symbol navigation exposed the DOCX coverage marker").into(),
            );
        }
        let (state, reason): (String, String) = store.query_row(
            "SELECT state, reason FROM graph_coverage WHERE scope_path = 'docs/symbols.docx' AND relation_scope IS NULL",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if state != "partial"
            || !reason.contains("unknown_symbol_mapping")
            || !reason.contains("unevaluated_field")
        {
            return Err(io::Error::other(format!(
                "DOCX coverage lost symbol or reference-marker uncertainty: {state} {reason}"
            ))
            .into());
        }
        let visible_marker_entities: i64 = store.query_row(
            "SELECT COUNT(*) FROM graph_entities WHERE repository_path = 'docs/symbols.docx' AND symbol_name = 'document-text-coverage'",
            [],
            |row| row.get(0),
        )?;
        if visible_marker_entities != 0 {
            return Err(io::Error::other("DOCX coverage marker leaked into graph entities").into());
        }
        let graph_symbols: i64 = store.query_row(
            "SELECT COUNT(*) FROM graph_entities WHERE repository_path = 'docs/symbols.docx' AND symbol_name LIKE 'document-symbol-%'",
            [],
            |row| row.get(0),
        )?;
        if graph_symbols != i64::try_from(expected)? {
            return Err(io::Error::other(format!(
                "DOCX graph published {graph_symbols} of {expected} rendered symbols"
            ))
            .into());
        }
        let source: String = store.query_row(
            "SELECT content FROM file_texts WHERE path = 'src/lib.rs'",
            [],
            |row| row.get(0),
        )?;
        if !source.contains("still_indexed") {
            return Err(
                io::Error::other("ordinary source was not indexed beside partial DOCX").into(),
            );
        }
        let document_text: String = store.query_row(
            "SELECT content FROM file_texts WHERE path = 'docs/symbols.docx'",
            [],
            |row| row.get(0),
        )?;
        if [
            "Before", "After", "Header", "Footer", "Footnote", "Endnote", "Comment", "α",
        ]
        .iter()
        .any(|text| !document_text.contains(text))
        {
            return Err(io::Error::other(format!(
                "rendered DOCX stories or verified Symbol mapping were lost: {document_text:?}"
            ))
            .into());
        }
        Ok(())
    };
    verify(10)?;
    let executable = mcp_contract_executable();
    let overview = run_mcp_contract_json(
        &executable,
        &repo,
        &[
            "--db".to_owned(),
            database.display().to_string(),
            "overview".to_owned(),
        ],
    )?;
    require_json_usize_at_least(&overview, &["files"], 2)?;
    let symbols = run_mcp_contract_json(
        &executable,
        &repo,
        &[
            "--db".to_owned(),
            database.display().to_string(),
            "symbols".to_owned(),
            "list".to_owned(),
            "--file".to_owned(),
            "docs/symbols.docx".to_owned(),
        ],
    )?;
    let symbols_text = serde_json::to_string(&symbols)?;
    if symbols_text.contains("document-text-coverage")
        || !symbols_text.contains("document-symbol-2")
        || [
            "word/document.xml",
            "word/header1.xml",
            "word/footer1.xml",
            "word/footnotes.xml",
            "word/endnotes.xml",
            "word/comments.xml",
        ]
        .iter()
        .any(|part| !symbols_text.contains(part))
    {
        return Err(
            io::Error::other(format!("CLI omitted DOCX story evidence: {symbols_text}")).into(),
        );
    }
    let search = run_mcp_contract_json(
        &executable,
        &repo,
        &[
            "--db".to_owned(),
            database.display().to_string(),
            "search".to_owned(),
            "Before".to_owned(),
            "--file-pattern".to_owned(),
            "docs/symbols.docx".to_owned(),
        ],
    )?;
    if !serde_json::to_string(&search)?.contains("Before") {
        return Err(io::Error::other("CLI search lost surrounding DOCX text").into());
    }
    let coverage = run_mcp_contract_json(
        &executable,
        &repo,
        &[
            "--db".to_owned(),
            database.display().to_string(),
            "health-check".to_owned(),
            "--coverage".to_owned(),
            "--path-prefix".to_owned(),
            "docs/symbols.docx".to_owned(),
        ],
    )?;
    if !serde_json::to_string(&coverage)?
        .contains("document_text_incomplete:unknown_symbol_mapping")
    {
        return Err(io::Error::other("CLI coverage omitted DOCX mapping gap").into());
    }
    let mut session = McpContractSession::spawn(&executable, &repo, &database)?;
    let mcp_result = (|| -> Result<(), Box<dyn Error>> {
        let overview =
            session.call_tool("atlas_overview", &json!({"project_path": repo.as_path()}))?;
        if !overview.contains("overview:") {
            return Err(io::Error::other("MCP overview rejected partial DOCX publication").into());
        }
        let symbols = session.call_tool(
            "atlas_symbols",
            &json!({
                "project_path": repo.as_path(), "file": "docs/symbols.docx", "limit": 50,
            }),
        )?;
        if symbols.contains("document-text-coverage")
            || !symbols.contains("code=F03A")
            || [
                "word/document.xml",
                "word/header1.xml",
                "word/footer1.xml",
                "word/footnotes.xml",
                "word/endnotes.xml",
                "word/comments.xml",
            ]
            .iter()
            .any(|part| !symbols.contains(part))
        {
            return Err(
                io::Error::other(format!("MCP omitted DOCX story evidence: {symbols}")).into(),
            );
        }
        let search = session.call_tool("atlas_search", &json!({
            "project_path": repo.as_path(), "pattern": "Before", "file_pattern": "docs/symbols.docx", "limit": 10,
        }))?;
        if !search.contains("Before") {
            return Err(io::Error::other("MCP search lost surrounding DOCX text").into());
        }
        let summary = session.call_tool(
            "atlas_file_summary",
            &json!({
                "project_path": repo.as_path(), "file": "docs/symbols.docx", "compact": true,
            }),
        )?;
        if !summary.contains("incomplete coverage") {
            return Err(io::Error::other("MCP summary hid partial DOCX text").into());
        }
        let coverage = session.call_tool("atlas_health", &json!({
            "project_path": repo.as_path(), "coverage": true, "path_prefix": "docs/symbols.docx", "limit": 10,
        }))?;
        if !coverage.contains("document_text_incomplete:unknown_symbol_mapping") {
            return Err(io::Error::other("MCP coverage omitted DOCX mapping gap").into());
        }
        let scan = session.call_tool(
            "atlas_scan",
            &json!({"project_path": repo.as_path(), "path": repo.as_path()}),
        )?;
        if !scan.contains("scan:") {
            return Err(io::Error::other(format!("MCP full scan failed: {scan}")).into());
        }
        verify(10)?;
        write_docx(true, false, None)?;
        let watch = session.call_tool(
            "atlas_watch_once",
            &json!({"project_path": repo.as_path(), "path": repo.as_path()}),
        )?;
        if !watch.contains("watch:") || !watch.contains("single-refresh") {
            return Err(io::Error::other(format!("MCP DOCX refresh failed: {watch}")).into());
        }
        verify(11)?;
        Ok(())
    })();
    complete_mcp_test_after_shutdown(mcp_result, || session.shutdown())?;
    write_docx(true, true, None)?;
    run_watch_once(&repo, &database)?;
    verify(11)?;
    let (text, reason): (String, String) = Connection::open(&database)?.query_row(
        "SELECT f.content, g.reason FROM file_texts f JOIN graph_coverage g ON g.scope_path = f.path WHERE f.path = 'docs/symbols.docx' AND g.relation_scope IS NULL",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if !text.contains("Before") || !text.contains("After") || !reason.contains("unevaluated_field")
    {
        return Err(
            io::Error::other("live DOCX field lost surrounding text or typed coverage").into(),
        );
    }
    for relationship in [
        r#"<Relationship Id="h" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="https://example.invalid/header.xml" TargetMode="External"/>"#,
        r#"<Relationship Id="h" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="../../outside.xml"/>"#,
        r#"<Relationship Id="h" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="missing.xml"/>"#,
        r#"<Relationship Id="h" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="header1.xml"/>"#,
    ] {
        write_docx(true, true, Some(relationship))?;
        let refusal = run_watch_once(&repo, &database).err().ok_or_else(|| {
            io::Error::other(format!(
                "unsafe or wrong-type DOCX relationship replaced the last generation: {relationship}"
            ))
        })?;
        if !refusal.to_string().contains("invalid DOCX package") {
            return Err(io::Error::other(format!(
                "DOCX relationship did not fail as an unsafe package: {relationship}: {refusal}"
            ))
            .into());
        }
        verify(11)?;
    }
    write_docx(true, true, None)?;
    run_watch_once(&repo, &database)?;
    verify(11)?;

    let probe = repo.join("docs/probe.docx");
    let write_probe = |body: &str| -> Result<(), Box<dyn Error>> {
        let mut archive = ZipWriter::new(fs::File::create(&probe)?);
        for (name, xml) in [
            (
                "[Content_Types].xml",
                r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#,
            ),
            (
                "_rels/.rels",
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="main" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
            ),
        ] {
            archive.start_file(name, FileOptions::default())?;
            archive.write_all(xml.as_bytes())?;
        }
        archive.start_file("word/document.xml", FileOptions::default())?;
        write!(
            archive,
            "<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body><w:p><w:r>{body}</w:r></w:p></w:body></w:document>"
        )?;
        archive.finish()?;
        Ok(())
    };
    let probe_coverage = || -> Result<Option<String>, Box<dyn Error>> {
        Ok(Connection::open(&database)?
            .query_row(
                "SELECT reason FROM graph_coverage WHERE scope_path = 'docs/probe.docx' AND relation_scope IS NULL",
                [],
                |row| row.get(0),
            )
            .optional()?)
    };
    write_probe("<w:t>Live field</w:t><w:pgNum/>")?;
    run_watch_once(&repo, &database)?;
    if !probe_coverage()?.is_some_and(|reason| reason.contains("unevaluated_field")) {
        return Err(io::Error::other("live DOCX field lacked file-local coverage").into());
    }
    let repeated_symbol = r#"<w:sym w:font="Wingdings" w:char="F03A"/>"#
        .repeat(projectatlas_symbols::MAX_DOCUMENT_FACTS);
    write_probe(&repeated_symbol)?;
    run_watch_once(&repo, &database)?;
    if !probe_coverage()?.is_some_and(|reason| reason.contains("resource_limit:fact_count")) {
        return Err(io::Error::other("safe DOCX fact ceiling was not file-local").into());
    }
    let limited_cli = run_mcp_contract_json(
        &executable,
        &repo,
        &[
            "--db".to_owned(),
            database.display().to_string(),
            "health-check".to_owned(),
            "--coverage".to_owned(),
            "--path-prefix".to_owned(),
            "docs/probe.docx".to_owned(),
        ],
    )?;
    if !serde_json::to_string(&limited_cli)?
        .contains("document_text_incomplete:resource_limit:fact_count")
    {
        return Err(io::Error::other("CLI hid the DOCX fact ceiling").into());
    }
    let mut session = McpContractSession::spawn(&executable, &repo, &database)?;
    let limited_mcp = (|| -> Result<(), Box<dyn Error>> {
        let coverage = session.call_tool(
            "atlas_health",
            &json!({"project_path": repo.as_path(), "coverage": true, "path_prefix": "docs/probe.docx", "limit": 10}),
        )?;
        if !coverage.contains("document_text_incomplete:resource_limit:fact_count") {
            return Err(io::Error::other("MCP hid the DOCX fact ceiling").into());
        }
        let source = session.call_tool(
            "atlas_search",
            &json!({"project_path": repo.as_path(), "pattern": "still_indexed", "file_pattern": "src/lib.rs", "limit": 10}),
        )?;
        if !source.contains("still_indexed") {
            return Err(io::Error::other("MCP lost ordinary source beside limited DOCX").into());
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(limited_mcp, || session.shutdown())?;
    verify(11)?;
    let before_deadline = AtlasStore::open_read_only(&database)?
        .index_publication()?
        .ok_or_else(|| io::Error::other("DOCX publication missing before deadline"))?;
    let before_deadline_coverage = probe_coverage()?;
    write_probe(r#"<w:sym w:font="Symbol" w:char="F061"/>"#)?;
    Command::new(&executable)
        .current_dir(&repo)
        .arg("--db")
        .arg(&database)
        .args(["watch", ".", "--once", "--timeout-seconds", "0"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("index work deadline was reached"));
    if AtlasStore::open_read_only(&database)?.index_publication()? != Some(before_deadline)
        || probe_coverage()? != before_deadline_coverage
    {
        return Err(io::Error::other("DOCX deadline changed the last partial generation").into());
    }
    verify(11)?;
    fs::write(&probe, b"PK\x03\x04truncated-document")?;
    if run_watch_once(&repo, &database).is_ok()
        || !probe_coverage()?.is_some_and(|reason| reason.contains("resource_limit:fact_count"))
    {
        return Err(io::Error::other("malformed DOCX replaced the last partial generation").into());
    }
    write_probe(r#"<w:sym w:font="Symbol" w:char="F061"/>"#)?;
    run_watch_once(&repo, &database)?;
    let repaired_coverage = probe_coverage()?;
    if repaired_coverage.as_deref() != Some("parser does not prove complete relationship coverage")
    {
        return Err(io::Error::other(format!(
            "DOCX repair retained text-incomplete or unexpected coverage: {repaired_coverage:?}"
        ))
        .into());
    }
    let text_markers: i64 = Connection::open(&database)?.query_row(
        "SELECT COUNT(*) FROM symbols WHERE path = 'docs/probe.docx' AND name = 'document-text-coverage'",
        [],
        |row| row.get(0),
    )?;
    if text_markers != 0 {
        return Err(io::Error::other("DOCX repair retained a text-coverage marker").into());
    }
    let repaired_symbols = AtlasStore::open(&database)?
        .load_symbols(Some("docs/probe.docx"), None, 10)?
        .into_iter()
        .filter(|symbol| symbol.name.starts_with("document-symbol-"))
        .collect::<Vec<_>>();
    if repaired_symbols.len() != 1
        || !repaired_symbols[0]
            .signature
            .contains("font=Some(\"Symbol\");code=F061")
    {
        return Err(io::Error::other(format!(
            "DOCX repair did not publish the exact recovered symbol: {repaired_symbols:?}"
        ))
        .into());
    }
    let repaired_text: String = Connection::open(&database)?.query_row(
        "SELECT content FROM file_texts WHERE path = 'docs/probe.docx'",
        [],
        |row| row.get(0),
    )?;
    if !repaired_text.contains('α') {
        return Err(io::Error::other("DOCX repair lost verified symbol text").into());
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum PdfLatePage {
    None,
    MalformedContent,
    WrongParent,
}

fn pdf_with_closed_path_curves(repetitions: usize, late_page: PdfLatePage) -> Vec<u8> {
    let mut content = String::from("10 20 m ");
    for _ in 0..repetitions {
        content.push_str("h 50 60 70 80 v ");
    }
    content.push_str("n\nBT /F1 12 Tf 72 720 Td (Fuel PDF) Tj ET\n");
    let stream = format!(
        "4 0 obj\n<< /Length {} >>\nstream\n{content}endstream\nendobj\n",
        content.len()
    );
    let pages = if matches!(late_page, PdfLatePage::None) {
        b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".as_slice()
    } else {
        b"2 0 obj\n<< /Type /Pages /Kids [3 0 R 6 0 R] /Count 2 >>\nendobj\n".as_slice()
    };
    let mut objects = vec![
        b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_vec(),
        pages.to_vec(),
        b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n".to_vec(),
        stream.into_bytes(),
        b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".to_vec(),
    ];
    if !matches!(late_page, PdfLatePage::None) {
        let parent = if matches!(late_page, PdfLatePage::WrongParent) {
            3
        } else {
            2
        };
        let late_content = if matches!(late_page, PdfLatePage::MalformedContent) {
            "("
        } else {
            " "
        };
        objects.extend([
            format!("6 0 obj\n<< /Type /Page /Parent {parent} 0 R /MediaBox [0 0 612 792] /Contents 7 0 R >>\nendobj\n").into_bytes(),
            format!("7 0 obj\n<< /Length 1 >>\nstream\n{late_content}\nendstream\nendobj\n").into_bytes(),
        ]);
    }
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for object in &objects {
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

#[cfg(not(debug_assertions))]
fn pdf_exceeding_expanded_stream_limit(renderer_resource: bool) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut document =
        lopdf::Document::load_mem(&pdf_with_closed_path_curves(0, PdfLatePage::None))?;
    let expanded = projectatlas_symbols::MAX_DOCUMENT_EXPANDED_BYTES;
    if renderer_resource {
        let mut color_spaces = lopdf::Dictionary::new();
        let mut content = String::new();
        for index in 0..16 {
            let mut profile =
                lopdf::Stream::new(lopdf::dictionary! { "N" => 3 }, vec![b' '; expanded / 16]);
            profile.compress()?;
            let profile = document.add_object(profile);
            color_spaces.set(
                format!("CS{index}"),
                vec![
                    lopdf::Object::Name(b"ICCBased".to_vec()),
                    lopdf::Object::Reference(profile),
                ],
            );
            content.push_str("/CS");
            content.push_str(&index.to_string());
            content.push_str(" cs\n");
        }
        content.push_str("BT /F1 12 Tf 72 720 Td (Fuel PDF) Tj ET\n");
        document
            .get_object_mut((4, 0))?
            .as_stream_mut()?
            .set_content(content.into_bytes());
        document
            .get_dictionary_mut((3, 0))?
            .get_mut(b"Resources")?
            .as_dict_mut()?
            .set("ColorSpace", color_spaces);
    } else {
        let stream = document.get_object_mut((4, 0))?.as_stream_mut()?;
        stream.set_content(vec![b' '; expanded + 1]);
        stream.compress()?;
    }
    let mut bytes = Vec::new();
    document.save_to(&mut bytes)?;
    Ok(bytes)
}

#[cfg(not(debug_assertions))]
#[test]
fn pdf_rendering_resource_stop_preserves_source_and_repairs() -> Result<(), Box<dyn Error>> {
    const SOURCE_PATH: &str = "src/lib.rs";
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join("pdf-expanded-stream-coverage");
    fs::create_dir_all(repo.join(SRC_DIR_NAME))?;
    fs::create_dir_all(repo.join("docs"))?;
    fs::create_dir_all(repo.join(ATLAS_DIR_NAME))?;
    fs::write(repo.join(SOURCE_PATH), "pub fn still_indexed() {}\n")?;
    fs::write(
        repo.join(ATLAS_DIR_NAME).join("config.toml"),
        "[project]\nroot = \".\"\n",
    )?;
    let pdf_path = repo.join("docs/expanded.pdf");
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    fs::write(&pdf_path, pdf_exceeding_expanded_stream_limit(true)?)?;
    run_scan(&repo, &database)?;

    let store = Connection::open(&database)?;
    let (state, reason): (String, String) = store.query_row(
        "SELECT state, reason FROM graph_coverage WHERE scope_path = 'docs/expanded.pdf' AND relation_scope IS NULL",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let pdf_text: String = store.query_row(
        "SELECT content FROM file_texts WHERE path = 'docs/expanded.pdf'",
        [],
        |row| row.get(0),
    )?;
    let source_text: String = store.query_row(
        "SELECT content FROM file_texts WHERE path = 'src/lib.rs'",
        [],
        |row| row.get(0),
    )?;
    if state != "failed"
        || !["expanded_bytes", "execution_fuel", "memory_bytes"]
            .iter()
            .any(|limit| reason.contains(&format!("resource_limit:{limit}")))
        || !pdf_text.is_empty()
        || !source_text.contains("still_indexed")
    {
        return Err(io::Error::other(format!(
            "post-admission rendering limit lost file-local coverage: {state} {reason} {pdf_text:?}"
        ))
        .into());
    }
    drop(store);

    let executable = mcp_contract_executable();
    let mut session = McpContractSession::spawn(&executable, &repo, &database)?;
    let mcp_result = (|| -> Result<(), Box<dyn Error>> {
        let health = session.call_tool(
            "atlas_health",
            &json!({"project_path": repo.as_path(), "coverage": true, "path_prefix": "docs/expanded.pdf", "limit": 10}),
        )?;
        if !health.contains(&reason) {
            return Err(io::Error::other("MCP hid PDF rendering-resource coverage").into());
        }
        let source = session.call_tool(
            "atlas_search",
            &json!({"project_path": repo.as_path(), "pattern": "still_indexed", "file_pattern": SOURCE_PATH, "limit": 10}),
        )?;
        if !source.contains("still_indexed") {
            return Err(io::Error::other("MCP lost source beside expansion-limited PDF").into());
        }
        fs::write(&pdf_path, pdf_with_closed_path_curves(0, PdfLatePage::None))?;
        let watch = session.call_tool(
            "atlas_watch_once",
            &json!({"project_path": repo.as_path(), "path": repo.as_path()}),
        )?;
        if !watch.contains("watch:") {
            return Err(
                io::Error::other(format!("MCP PDF expansion repair failed: {watch}")).into(),
            );
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(mcp_result, || session.shutdown())?;

    let repaired = Connection::open(&database)?;
    let repaired_text: String = repaired.query_row(
        "SELECT content FROM file_texts WHERE path = 'docs/expanded.pdf'",
        [],
        |row| row.get(0),
    )?;
    let repaired_reason: String = repaired.query_row(
        "SELECT reason FROM graph_coverage WHERE scope_path = 'docs/expanded.pdf' AND relation_scope IS NULL",
        [],
        |row| row.get(0),
    )?;
    if repaired_text != "Fuel PDF"
        || ["expanded_bytes", "execution_fuel", "memory_bytes"]
            .iter()
            .any(|limit| repaired_reason.contains(limit))
    {
        return Err(io::Error::other(format!(
            "PDF expansion repair left stale resource coverage: text={repaired_text:?}, reason={repaired_reason:?}"
        )).into());
    }
    drop(repaired);
    let before_failure = AtlasStore::open_read_only(&database)?
        .index_publication()?
        .ok_or_else(|| io::Error::other("PDF repair publication missing"))?;
    fs::write(&pdf_path, pdf_exceeding_expanded_stream_limit(false)?)?;
    if run_watch_once(&repo, &database).is_ok()
        || AtlasStore::open_read_only(&database)?.index_publication()? != Some(before_failure)
    {
        return Err(io::Error::other("pre-admission expansion replaced valid publication").into());
    }
    Ok(())
}

#[test]
fn pdf_parser_limits_preserve_cli_and_mcp_publication() -> Result<(), Box<dyn Error>> {
    const SOURCE_DIR: &str = "src";
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join("pdf-fuel-continuity");
    fs::create_dir_all(repo.join(SOURCE_DIR))?;
    fs::create_dir_all(repo.join("docs"))?;
    fs::create_dir_all(repo.join(ATLAS_DIR_NAME))?;
    fs::write(repo.join(RUST_LIBRARY_PATH), "pub fn still_indexed() {}\n")?;
    fs::write(
        repo.join(ATLAS_DIR_NAME).join("config.toml"),
        "[project]\nroot = \".\"\n",
    )?;
    let pdf_path = repo.join("docs/fuel.pdf");
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    // Keep the debug fixture small under parallel E2E load; release exercises the old 500M-fuel regression.
    let valid_repetitions = if cfg!(debug_assertions) { 100 } else { 4_000 };
    fs::write(
        &pdf_path,
        pdf_with_closed_path_curves(valid_repetitions, PdfLatePage::None),
    )?;
    run_scan(&repo, &database)?;
    let indexed_pdf: String = Connection::open(&database)?.query_row(
        "SELECT content FROM file_texts WHERE path = 'docs/fuel.pdf'",
        [],
        |row| row.get(0),
    )?;
    if indexed_pdf != "Fuel PDF" {
        return Err(io::Error::other(format!(
            "valid path-heavy PDF lost exact text: {indexed_pdf:?}"
        ))
        .into());
    }
    let executable = mcp_contract_executable();
    let search = run_mcp_contract_json(
        &executable,
        &repo,
        &[
            "--db".to_owned(),
            database.display().to_string(),
            "search".to_owned(),
            "Fuel PDF".to_owned(),
            "--file-pattern".to_owned(),
            "docs/fuel.pdf".to_owned(),
        ],
    )?;
    if !serde_json::to_string(&search)?.contains("Fuel PDF") {
        return Err(io::Error::other("CLI search lost valid path-heavy PDF text").into());
    }

    let mut session = McpContractSession::spawn(&executable, &repo, &database)?;
    let mcp_result = (|| -> Result<(), Box<dyn Error>> {
        let scan = session.call_tool(
            "atlas_scan",
            &json!({"project_path": repo.as_path(), "path": repo.as_path()}),
        )?;
        if !scan.contains("scan:") {
            return Err(io::Error::other(format!("MCP PDF full scan failed: {scan}")).into());
        }
        let pdf = session.call_tool(
            "atlas_search",
            &json!({"project_path": repo.as_path(), "pattern": "Fuel PDF", "file_pattern": "docs/fuel.pdf", "limit": 10}),
        )?;
        if !pdf.contains("Fuel PDF") {
            return Err(io::Error::other("MCP lost valid path-heavy PDF text").into());
        }
        let source = session.call_tool(
            "atlas_search",
            &json!({"project_path": repo.as_path(), "pattern": "still_indexed", "file_pattern": "src/lib.rs", "limit": 10}),
        )?;
        if !source.contains("still_indexed") {
            return Err(io::Error::other("MCP lost source beside valid PDF").into());
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(mcp_result, || session.shutdown())?;

    let before_heavy = AtlasStore::open_read_only(&database)?
        .index_publication()?
        .ok_or_else(|| io::Error::other("PDF publication missing before failed input"))?;
    fs::write(&pdf_path, include_bytes!("fixtures/inventory-600.pdf"))?;
    match run_watch_once(&repo, &database) {
        Ok(()) => {
            let store = Connection::open(&database)?;
            let (state, reason): (String, String) = store.query_row(
                "SELECT state, reason FROM graph_coverage WHERE scope_path = 'docs/fuel.pdf' AND relation_scope IS NULL",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            let pdf_text: String = store.query_row(
                "SELECT content FROM file_texts WHERE path = 'docs/fuel.pdf'",
                [],
                |row| row.get(0),
            )?;
            let source_text: String = store.query_row(
                "SELECT content FROM file_texts WHERE path = 'src/lib.rs'",
                [],
                |row| row.get(0),
            )?;
            if state != "failed"
                || !reason.contains("resource_limit:execution_fuel")
                || !pdf_text.is_empty()
                || !source_text.contains("still_indexed")
            {
                return Err(io::Error::other(format!(
                    "PDF limit published without exact fuel coverage: {state} {reason} {pdf_text:?}"
                ))
                .into());
            }
            let health = run_mcp_contract_json(
                &executable,
                &repo,
                &[
                    "--db".to_owned(),
                    database.display().to_string(),
                    "health-check".to_owned(),
                    "--coverage".to_owned(),
                    "--path-prefix".to_owned(),
                    "docs/fuel.pdf".to_owned(),
                ],
            )?;
            if !serde_json::to_string(&health)?.contains("resource_limit:execution_fuel") {
                return Err(io::Error::other("CLI hid file-local PDF fuel coverage").into());
            }
            let search_queries = [
                ("Storage", "fts5-bm25-candidates-exact-verified"),
                ("Sample item 600", "persisted-text-fallback"),
            ];
            let assert_gap = |report: &Value, strategy: &str| -> Result<(), Box<dyn Error>> {
                require_json_string(report, &["strategy"], strategy)?;
                require_json_usize(report, &["total"], 0)?;
                require_json_bool(report, &["total_is_complete"], true)?;
                require_json_string(report, &["document_coverage", "state"], "checked")?;
                require_json_array_len(report, &["document_coverage", "gaps"], 1)?;
                require_json_string(
                    report,
                    &["document_coverage", "gaps", "0", "path"],
                    "docs/fuel.pdf",
                )?;
                require_json_string(
                    report,
                    &["document_coverage", "gaps", "0", "reason"],
                    "document_text_incomplete:resource_limit:execution_fuel",
                )
            };
            for (pattern, strategy) in search_queries {
                let report = run_packaged_cli_json(
                    &executable,
                    &repo,
                    &database,
                    &["search", pattern, "--file-pattern", "fuel.pdf"],
                )?;
                assert_gap(&report, strategy)?;
            }
            let mut session = McpContractSession::spawn(&executable, &repo, &database)?;
            let result = (|| -> Result<(), Box<dyn Error>> {
                let health = session.call_tool(
                    "atlas_health",
                    &json!({"project_path": repo.as_path(), "coverage": true, "path_prefix": "docs/fuel.pdf", "limit": 10}),
                )?;
                if !health.contains("resource_limit:execution_fuel") {
                    return Err(io::Error::other("MCP hid file-local PDF fuel coverage").into());
                }
                for (pattern, strategy) in search_queries {
                    let search = session.call_tool(
                        "atlas_search",
                        &json!({"project_path": repo.as_path(), "pattern": pattern, "file_pattern": "fuel.pdf"}),
                    )?;
                    let reply: Value = toon_format::decode_default(&search)?;
                    assert_gap(&reply["search"], strategy)?;
                }
                let source = session.call_tool(
                    "atlas_search",
                    &json!({"project_path": repo.as_path(), "pattern": "still_indexed", "file_pattern": "src/lib.rs", "limit": 10}),
                )?;
                if !source.contains("still_indexed") {
                    return Err(io::Error::other("MCP lost source beside fuel-limited PDF").into());
                }
                Ok(())
            })();
            complete_mcp_test_after_shutdown(result, || session.shutdown())?;
        }
        Err(error) => {
            if !cfg!(debug_assertions)
                || !error.to_string().contains("deadline")
                || AtlasStore::open_read_only(&database)?.index_publication()? != Some(before_heavy)
            {
                return Err(io::Error::other(format!(
                    "PDF parser failure was neither bounded fuel coverage nor an atomic deadline: {error}"
                ))
                .into());
            }
        }
    }
    let before_failure = AtlasStore::open_read_only(&database)?
        .index_publication()?
        .ok_or_else(|| io::Error::other("PDF publication missing before unsafe input"))?;
    let late_repetitions = if cfg!(debug_assertions) { 100 } else { 8_000 };
    let input_maximum = projectatlas_symbols::MAX_DOCUMENT_COMPRESSED_BYTES;
    let mut oversized = vec![b' '; input_maximum + 1];
    oversized[..5].copy_from_slice(b"%PDF-");
    for (input, reason) in [
        (b"%PDF-1.4\ntruncated".to_vec(), Some("malformed")),
        (
            pdf_with_closed_path_curves(late_repetitions, PdfLatePage::MalformedContent),
            None,
        ),
        (
            pdf_with_closed_path_curves(late_repetitions, PdfLatePage::WrongParent),
            None,
        ),
        (oversized, Some("resource_limit")),
    ] {
        fs::write(&pdf_path, input)?;
        let output = StdCommand::new(&executable)
            .current_dir(&repo)
            .env("PROJECTATLAS_NO_TELEMETRY", "1")
            .arg("--db")
            .arg(&database)
            .args(["--format", "json", "watch", ".", "--once"])
            .output()?;
        if output.status.success()
            || AtlasStore::open_read_only(&database)?.index_publication()?
                != Some(before_failure.clone())
        {
            return Err(io::Error::other("invalid PDF replaced the last publication").into());
        }
        if let Some(reason) = reason {
            let report: Value = serde_json::from_slice(&output.stderr)?;
            require_json_string(&report, &["error", "kind"], "error")?;
            let failure = &report["error"]["document_failure"];
            require_json_string(failure, &["path"], "docs/fuel.pdf")?;
            require_json_string(failure, &["reason"], reason)?;
            if reason == "resource_limit" {
                require_json_string(failure, &["document_limit"], "input_bytes")?;
                require_json_usize(failure, &["maximum"], input_maximum)?;
                require_json_usize(failure, &["observed"], input_maximum + 1)?;
            }
        }
    }
    fs::write(
        &pdf_path,
        pdf_with_closed_path_curves(valid_repetitions + 1, PdfLatePage::None),
    )?;
    let mut session = McpContractSession::spawn(&executable, &repo, &database)?;
    let mcp_result = (|| -> Result<(), Box<dyn Error>> {
        let watch = session.call_tool(
            "atlas_watch_once",
            &json!({"project_path": repo.as_path(), "path": repo.as_path()}),
        )?;
        if !watch.contains("watch:") || !watch.contains("single-refresh") {
            return Err(io::Error::other(format!("MCP PDF repair failed: {watch}")).into());
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(mcp_result, || session.shutdown())?;
    let repaired = Connection::open(&database)?;
    let repaired_text: String = repaired.query_row(
        "SELECT content FROM file_texts WHERE path = 'docs/fuel.pdf'",
        [],
        |row| row.get(0),
    )?;
    let repaired_reason: String = repaired.query_row(
        "SELECT reason FROM graph_coverage WHERE scope_path = 'docs/fuel.pdf' AND relation_scope IS NULL",
        [],
        |row| row.get(0),
    )?;
    if repaired_text != "Fuel PDF" || repaired_reason.contains("execution_fuel") {
        return Err(
            io::Error::other("PDF repair retained stale fuel coverage or lost text").into(),
        );
    }
    #[cfg(not(debug_assertions))]
    verify_ordinary_tagged_pdf_navigation(&executable)?;
    Ok(())
}

#[cfg(not(debug_assertions))]
fn verify_ordinary_tagged_pdf_navigation(executable: &Path) -> Result<(), Box<dyn Error>> {
    const TAGGED: &str = "docs/tagged.pdf";
    const UNTAGGED: &str = "docs/untagged.pdf";
    const WRITER: &str = "docs/writer.pdf";

    let temp = tempfile::tempdir()?;
    let repo = temp.path();
    let database = repo.join(PROJECT_DATABASE_PATH);
    fs::create_dir_all(repo.join("docs"))?;
    fs::create_dir_all(repo.join(ATLAS_DIR_NAME))?;
    fs::write(
        repo.join(ATLAS_DIR_NAME).join("config.toml"),
        "[project]\nroot = \".\"\n",
    )?;
    fs::write(
        repo.join(TAGGED),
        include_bytes!("fixtures/tagged-table.pdf"),
    )?;
    fs::write(
        repo.join(UNTAGGED),
        include_bytes!("fixtures/untagged-table.pdf"),
    )?;
    run_scan(repo, &database)?;

    let read = |file: &str| -> Result<String, Box<dyn Error>> {
        Ok(Connection::open(&database)?.query_row(
            "SELECT content FROM file_texts WHERE path = ?1",
            [file],
            |row| row.get(0),
        )?)
    };
    let tagged = read(TAGGED)?;
    if tagged != read(UNTAGGED)?
        || tagged.lines().count() != 150
        || tagged.lines().last() != Some("Row 150 Value 150.00 EUR")
    {
        return Err(io::Error::other("tagged Chromium table lost exact parsed lines").into());
    }

    let check_pages = |file, count, last_locator| -> Result<(), Box<dyn Error>> {
        let report = run_packaged_cli_json(
            executable,
            repo,
            &database,
            &["symbols", "list", "--file", file, "--limit", "256"],
        )?;
        require_json_array_len(&report, &[], count)?;
        require_json_string(&report[count - 1], &["signature"], last_locator)
    };
    check_pages(TAGGED, 150, "pdf:page=4;text-span=150..174")?;
    check_pages(UNTAGGED, 150, "pdf:page=4;text-span=150..174")?;
    fs::write(
        repo.join(WRITER),
        include_bytes!("fixtures/tagged-writer-inventory.pdf"),
    )?;
    let mut session = McpContractSession::spawn(executable, repo, &database)?;
    let result = (|| -> Result<(), Box<dyn Error>> {
        session.call_tool("atlas_watch_once", &json!({"project_path": repo}))?;
        let search = session.call_tool(
            "atlas_search",
            &json!({"project_path": repo, "pattern": "Sample item 200 Storage room 1 76", "file_pattern": WRITER}),
        )?;
        let reply: Value = toon_format::decode_default(&search)?;
        let report = &reply["search"];
        require_json_usize(report, &["total"], 1)?;
        require_json_string(report, &["results", "0", "path"], WRITER)?;
        require_json_string(report, &["document_coverage", "state"], "checked")?;
        require_json_array_len(report, &["document_coverage", "gaps"], 0)
    })();
    complete_mcp_test_after_shutdown(result, || session.shutdown())?;
    check_pages(WRITER, 205, "pdf:page=4;text-span=1682..1715")
}

#[test]
fn bounded_pdf_and_docx_reach_cli_and_mcp_navigation() -> Result<(), Box<dyn Error>> {
    const PDF_FILE: &str = "guide.pdf";
    const DOCX_FILE: &str = "guide.docx";
    let scan_number = std::cell::Cell::new(0);
    let run_scan = |repo: &Path, database: &Path| -> Result<(), Box<dyn Error>> {
        let number = scan_number.get() + 1;
        scan_number.set(number);
        let started = std::time::Instant::now();
        let result = run_scan(repo, database);
        writeln!(
            io::stderr(),
            "bounded document navigation scan {number}: {:?}",
            started.elapsed()
        )?;
        result.map_err(|error| {
            io::Error::other(format!(
                "bounded document navigation scan {number}: {error}"
            ))
            .into()
        })
    };
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join("bounded-document-navigation");
    let docs = repo.join("docs");
    fs::create_dir_all(&docs)?;

    let make_pdf_with_replacement = |page_content: &str, structure_replacement: bool| {
        let page_content = format!(
            "10 20 30 40 re s 10 20 30 40 re f* 10 20 30 40 re B 10 20 30 40 re B* 10 20 30 40 re b 10 20 30 40 re b* 10 20 m 30 40 l h 50 60 70 80 v S 10 20 30 40 re 50 60 70 80 v S /Image Do /Ps Do /LegacyPs Do /CalGray cs /CalGray CS /CalRGB cs /CalRGB CS /Lab cs /Lab CS\n{page_content}"
        );
        let page_object = format!(
            "4 0 obj\n<< /Length {} >>\nstream\n{page_content}\nendstream\nendobj\n",
            page_content.len()
        );
        let pdf_objects = [
            if structure_replacement {
                b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R /StructTreeRoot 36 0 R >>\nendobj\n"
                    .as_slice()
            } else {
                b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".as_slice()
            },
            b"2 0 obj\n<< /Type 29 0 R /Kids 25 0 R /Count 26 0 R /Rotate 90 >>\nendobj\n"
                .as_slice(),
            if structure_replacement {
                b"3 0 obj\n<< /Type 30 0 R /StructParents 0 /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 8 0 R /F3 13 0 R /F4 15 0 R /F5 17 0 R /F6 18 0 R /F7 19 0 R /F8 21 0 R /F9 22 0 R >> /ColorSpace << /CS1 /DeviceCMYK /IndexedAlias [/Indexed /DeviceRGB 1 <000000ffffff>] /CalGray [/CalGray 27 0 R] /CalRGB [/CalRGB 27 0 R] /Lab [/Lab 27 0 R] /MissingColor [/CalRGB 999 0 R] /WrongColor [/CalRGB 26 0 R] >> /ExtGState << /GS << /Type 28 0 R /Font [5 0 R 12] >> /MissingState << /Type 999 0 R >> /WrongState << /Type 26 0 R >> >> /XObject << /Image 6 0 R /MissingSubtype 34 0 R /WrongSubtype 35 0 R /Fm 7 0 R /Ps 23 0 R /LegacyPs 24 0 R >> >> >>\nendobj\n".as_slice()
            } else {
                b"3 0 obj\n<< /Type 30 0 R /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 8 0 R /F3 13 0 R /F4 15 0 R /F5 17 0 R /F6 18 0 R /F7 19 0 R /F8 21 0 R /F9 22 0 R >> /ColorSpace << /CS1 /DeviceCMYK /IndexedAlias [/Indexed /DeviceRGB 1 <000000ffffff>] /CalGray [/CalGray 27 0 R] /CalRGB [/CalRGB 27 0 R] /Lab [/Lab 27 0 R] /MissingColor [/CalRGB 999 0 R] /WrongColor [/CalRGB 26 0 R] >> /ExtGState << /GS << /Type 28 0 R /Font [5 0 R 12] >> /MissingState << /Type 999 0 R >> /WrongState << /Type 26 0 R >> >> /XObject << /Image 6 0 R /MissingSubtype 34 0 R /WrongSubtype 35 0 R /Fm 7 0 R /Ps 23 0 R /LegacyPs 24 0 R >> >> >>\nendobj\n".as_slice()
            },
            page_object.as_bytes(),
            b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".as_slice(),
        ];
        let mut pdf = b"%PDF-2.0\n".to_vec();
        let mut offsets = Vec::new();
        for object in pdf_objects {
            offsets.push(pdf.len());
            pdf.extend_from_slice(object);
        }
        offsets.push(pdf.len());
        pdf.extend_from_slice(
            b"6 0 obj\n<< /Length 2000001 /Subtype 32 0 R /Filter /DCTDecode >>\nstream\n",
        );
        pdf.extend(std::iter::repeat_n(b' ', 2_000_001));
        pdf.extend_from_slice(b"\nendstream\nendobj\n");
        offsets.push(pdf.len());
        pdf.extend_from_slice(b"7 0 obj\n<< /Type /XObject /Subtype 31 0 R /BBox [0 0 612 792] /Matrix [1 0 0 1 0 600] /Length 41 >>\nstream\nBT /F1 12 Tf 72 0 Td (Runtime Form) ' ET\nendstream\nendobj\n");
        let custom_encoding = "/CIDInit /ProcSet findresource begin
12 dict begin begincmap
/CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> def
/CMapName /FixtureEncoding def /CMapType 1 def /WMode 0 def
1 begincodespacerange <0000> <FFFF> endcodespacerange
1 begincidrange <0000> <FFFF> 0 endcidrange
endcmap CMapName currentdict /CMap defineresource pop end end";
        let encoding_object = format!(
            "9 0 obj\n<< /Length {} >>\nstream\n{custom_encoding}\nendstream\nendobj\n",
            custom_encoding.len()
        );
        let unicode = "/CIDInit /ProcSet findresource begin
12 dict begin begincmap
/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def
/CMapName /FixtureUnicode def /CMapType 2 def
1 begincodespacerange <0000> <FFFF> endcodespacerange
1 beginbfchar <0001> <005A> endbfchar
endcmap CMapName currentdict /CMap defineresource pop end end";
        let unicode_object = format!(
            "11 0 obj\n<< /Length {} >>\nstream\n{unicode}\nendstream\nendobj\n",
            unicode.len()
        );

        let partial_unicode = unicode
            .replace("<0000> <FFFF>", "<00> <FF>")
            .replace("<0001> <005A>", "<41> <005A>");
        let partial_unicode_object = format!(
            "16 0 obj\n<< /Length {} >>\nstream\n{partial_unicode}\nendstream\nendobj\n",
            partial_unicode.len()
        );
        for object in [
            "8 0 obj\n<< /Type /Font /Subtype /Type0 /BaseFont /Fixture /Encoding 9 0 R /DescendantFonts [10 0 R] /ToUnicode 11 0 R >>\nendobj\n",
            encoding_object.as_str(),
            "10 0 obj\n<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Fixture /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor 12 0 R /CIDToGIDMap /Identity /DW 1500.5 >>\nendobj\n",
            unicode_object.as_str(),
            "12 0 obj\n<< /Type /FontDescriptor /FontName /Fixture /Flags 4 /FontBBox [0 -200 1000 1000] /ItalicAngle 0 /Ascent 800 /Descent -200 /CapHeight 700 /StemV 80 >>\nendobj\n",
            "13 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Fixture /Encoding /WinAnsiEncoding /FontDescriptor 14 0 R /FirstChar 65 /LastChar 65 /Widths [600] >>\nendobj\n",
            "14 0 obj\n<< /Type /FontDescriptor /FontName /Fixture /Flags 32 /FontBBox [0 -200 1000 1000] /ItalicAngle 0 /Ascent 800 /Descent -200 /CapHeight 700 /StemV 80 /MissingWidth 600 >>\nendobj\n",
            "15 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Symbol /FirstChar 65 /LastChar 66 /Widths [600 600] /ToUnicode 16 0 R >>\nendobj\n",
            partial_unicode_object.as_str(),
            "17 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Fixture /Encoding << >> /FirstChar 65 /LastChar 66 /Widths [600 600] /ToUnicode 16 0 R >>\nendobj\n",
            "18 0 obj\n<< /Type /Font /Subtype /Type0 /BaseFont /Fixture /Encoding /Identity-H /DescendantFonts [10 0 R] /ToUnicode 11 0 R >>\nendobj\n",
            "19 0 obj\n<< /Type /Font /Subtype /Type3 /FontBBox [0 0 600 600] /FontMatrix [.002 0 0 .002 0 0] /CharProcs << /A 20 0 R /B 20 0 R >> /Encoding << /Differences [65 /A /B] >> /FirstChar 65 /LastChar 66 /Widths [600 600] >>\nendobj\n",
            "20 0 obj\n<< /Length 8 >>\nstream\n600 0 d0\nendstream\nendobj\n",
            "21 0 obj\n<< /Type /Font /Subtype /Type3 /FontBBox [0 0 600 600] /FontMatrix [.002] /CharProcs << /A 20 0 R /B 20 0 R >> /Encoding << /Differences [65 /A /B] >> /FirstChar 65 /LastChar 66 /Widths [600 600] >>\nendobj\n",
            "22 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding << >> >>\nendobj\n",
            "23 0 obj\n<< /Type /XObject /Subtype 33 0 R /Length 58 >>\nstream\n/Helvetica findfont 12 scalefont setfont (Print only) show\nendstream\nendobj\n",
            "24 0 obj\n<< /Type /XObject /Subtype 31 0 R /Subtype2 33 0 R /Length 58 >>\nstream\n/Helvetica findfont 12 scalefont setfont (Print only) show\nendstream\nendobj\n",
            "25 0 obj\n[3 0 R]\nendobj\n",
            "26 0 obj\n1\nendobj\n",
            "27 0 obj\n<< /WhitePoint [1 1 1] >>\nendobj\n",
            "28 0 obj\n/ExtGState\nendobj\n",
            "29 0 obj\n/Pages\nendobj\n",
            "30 0 obj\n/Page\nendobj\n",
            "31 0 obj\n/Form\nendobj\n",
            "32 0 obj\n/Image\nendobj\n",
            "33 0 obj\n/PS\nendobj\n",
            "34 0 obj\n<< /Type /XObject /Subtype 999 0 R /Length 0 >>\nstream\n\nendstream\nendobj\n",
            "35 0 obj\n<< /Type /XObject /Subtype 26 0 R /Length 0 >>\nstream\n\nendstream\nendobj\n",
        ] {
            offsets.push(pdf.len());
            pdf.extend_from_slice(object.as_bytes());
        }
        if structure_replacement {
            for object in [
                "36 0 obj\n<< /Type /StructTreeRoot /K 37 0 R /ParentTree 38 0 R >>\nendobj\n",
                "37 0 obj\n<< /Type /StructElem /S /Span /P 36 0 R /Pg 3 0 R /K 0 /ActualText (replacement) >>\nendobj\n",
                "38 0 obj\n<< /Nums [0 [37 0 R]] >>\nendobj\n",
            ] {
                offsets.push(pdf.len());
                pdf.extend_from_slice(object.as_bytes());
            }
        }
        let object_count = offsets.len() + 1;
        let xref = pdf.len();
        pdf.extend_from_slice(format!("xref\n0 {object_count}\n").as_bytes());
        pdf.extend_from_slice(b"0000000000 65535 f \n");
        for offset in offsets {
            pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!("trailer\n<< /Size {object_count} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n")
                .as_bytes(),
        );
        pdf
    };
    let make_pdf = |page_content: &str| make_pdf_with_replacement(page_content, false);
    let pdf_path = docs.join(PDF_FILE);
    let original_page_content = "0 1 -1 0 612 0 cm\n/GS gs BT 400 Tz 72 720 Td 3 2 (Runtime P) \" (DF) Tj ET\nq 1 0 0 1 0 100 cm /Fm Do Q\nq 1 0 0 1 0 -100 cm /Fm Do Q";
    fs::write(&pdf_path, make_pdf(original_page_content))?;

    let write_docx = |path: &Path, text: &str| -> Result<(), Box<dyn Error>> {
        let docx_file = fs::File::create(path)?;
        let mut docx = ZipWriter::new(docx_file);
        docx.start_file("[Content_Types].xml", FileOptions::default())?;
        docx.write_all(br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#)?;
        docx.start_file("_rels/.rels", FileOptions::default())?;
        docx.write_all(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="main" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#)?;
        docx.start_file("word/document.xml", FileOptions::default())?;
        write!(docx, "<!--{}-->", " ".repeat(2_000_001))?;
        write!(
            docx,
            "<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" xmlns:future=\"urn:future\" mc:Ignorable=\"future\"><w:body><future:wrapper><w:p><w:r><w:t>Ignored extension text</w:t></w:r></w:p></future:wrapper><w:p/><w:p><w:r><w:fldChar w:fldCharType=\"begin\"/><w:instrText>PAGE</w:instrText><w:fldChar w:fldCharType=\"separate\"/><w:t> {text} </w:t><w:fldChar w:fldCharType=\"end\"/><w:delText>Deleted content</w:delText></w:r><w:del><w:r><w:delText>Removed</w:delText><w:noBreakHyphen/><w:br/></w:r></w:del><w:moveFrom><w:r><w:t>Moved source</w:t><w:tab/><w:softHyphen/></w:r></w:moveFrom><w:r xml:space=\"preserve\"><w:t> joined run</w:t></w:r></w:p><w:p/><w:p><w:r><w:t>After empty</w:t><w:br/><w:t>continued</w:t><w:br/>{}<w:t>After</w:t><w:noBreakHyphen/><w:t>box</w:t><w:softHyphen/><w:t>end</w:t><w:ptab w:alignment=\"left\" w:relativeTo=\"margin\" w:leader=\"none\"/><w:t>tabbed</w:t><w:lastRenderedPageBreak/><w:t>next page</w:t></w:r></w:p></w:body></w:document>",
            docx_wps_text_box(
                "<w:p><w:r><mc:AlternateContent><mc:Choice Requires=\"w\"><w:instrText>Inside box</w:instrText></mc:Choice><mc:Fallback><w:t>Wrong alternative</w:t></mc:Fallback></mc:AlternateContent></w:r></w:p>"
            )
        )?;
        docx.finish()?;
        Ok(())
    };
    let docx_path = docs.join(DOCX_FILE);
    write_docx(&docx_path, "DOCX evidence marker")?;

    fs::create_dir_all(repo.join(SRC_DIR_NAME))?;
    fs::write(
        repo.join(SRC_DIR_NAME).join(LIB_RS_FILE_NAME),
        "// Runtime PDF and DOCX evidence marker are shared words, not links.\npub fn unrelated() {}\n",
    )?;

    fs::write(
        repo.join("src/oversized.rs"),
        " ".repeat(2_000_001) + "pub fn oversized_source() {}",
    )?;
    let atlas = repo.join(ATLAS_DIR_NAME);
    fs::create_dir_all(&atlas)?;
    let config_path = atlas.join("config.toml");
    let legacy_config = format!(
        "[project]\nroot = \".\"\n[scan]\nsource_extensions = {}\n",
        serde_json::to_string(BROAD_SOURCE_EXTENSIONS)?,
    );
    fs::write(&config_path, &legacy_config)?;
    let database = atlas.join("projectatlas.db");
    run_scan(&repo, &database)?;
    let map_output = Command::new(mcp_contract_executable())
        .current_dir(&repo)
        .args(["map", "--force"])
        .output()?;
    if !map_output.status.success() {
        return Err(
            io::Error::other(String::from_utf8_lossy(&map_output.stderr).to_string()).into(),
        );
    }
    let map = String::from_utf8(map_output.stdout)?;
    for document in ["docs/guide.pdf", "docs/guide.docx"] {
        if !map.contains(document) {
            return Err(io::Error::other(format!("map omitted document {document}")).into());
        }
    }
    if fs::read_to_string(&config_path)? != legacy_config {
        return Err(io::Error::other("document upgrade rewrote the existing configuration").into());
    }
    let persisted = Connection::open(&database)?;
    let oversized_symbols: i64 = persisted.query_row(
        "SELECT COUNT(*) FROM symbols WHERE path = 'src/oversized.rs'",
        [],
        |row| row.get(0),
    )?;
    if oversized_symbols != 0 {
        return Err(
            io::Error::other("document admission raised the ordinary source ceiling").into(),
        );
    }
    drop(persisted);
    let executable = mcp_contract_executable();

    let files = run_mcp_contract_json(
        &executable,
        &repo,
        &[
            "--db".to_owned(),
            database.display().to_string(),
            "files".to_owned(),
            "--file-pattern".to_owned(),
            "docs/*".to_owned(),
            "--content-selection".to_owned(),
            "documentation".to_owned(),
        ],
    )?;
    let files_text = serde_json::to_string(&files)?;
    for expected_path in ["docs/guide.pdf", "docs/guide.docx"] {
        if !files_text.contains(expected_path) {
            return Err(io::Error::other(format!(
                "CLI files navigation omitted {expected_path}: {files_text}"
            ))
            .into());
        }
    }

    let cases = [
        (
            "docs/guide.pdf",
            "Runtime PDF",
            "pdf document",
            "pdf:page=1;text-span=0..11",
        ),
        (
            "docs/guide.docx",
            "DOCX evidence marker",
            "docx document",
            "docx:part=word/document.xml;paragraph=2;run=1;text-span=0..20",
        ),
    ];
    for (path, marker, description, locator) in cases {
        let search = run_mcp_contract_json(
            &executable,
            &repo,
            &[
                "--db".to_owned(),
                database.display().to_string(),
                "search".to_owned(),
                marker.to_owned(),
                "--file-pattern".to_owned(),
                path.to_owned(),
                "--content-selection".to_owned(),
                "documentation".to_owned(),
            ],
        )?;
        let search_text = serde_json::to_string(&search)?;
        if !search_text.contains(path) || !search_text.contains(marker) {
            return Err(io::Error::other(format!(
                "CLI document search omitted {path}: {search_text}"
            ))
            .into());
        }
        let summary = json_summary_command(&repo, &database, path)?;
        require_json_string(&summary, &["parser_kind"], "structural-symbol-graph")?;
        require_json_contains(&summary, &["content_summary"], description)?;
        require_json_contains(&summary, &["content_summary"], marker)?;
        if json_at(&summary, &["content_summary"])?
            .as_str()
            .unwrap_or_default()
            .contains("document-block-")
        {
            return Err(io::Error::other("document summary exposed graph identities").into());
        }
        let persisted = Connection::open(&database)?;
        let purpose: String = persisted.query_row(
            "SELECT p.purpose FROM purposes p JOIN nodes n ON n.id = p.node_id WHERE n.path = ?1",
            [path],
            |row| row.get(0),
        )?;
        if !purpose.contains(marker) || purpose.contains("document-block-") {
            return Err(
                io::Error::other(format!("document purpose lost literal text: {purpose}")).into(),
            );
        }
        drop(persisted);
        require_json_usize(
            &summary,
            &["symbol_count"],
            if path == "docs/guide.docx" { 5 } else { 3 },
        )?;
        let symbols = run_mcp_contract_json(
            &executable,
            &repo,
            &[
                "--db".to_owned(),
                database.display().to_string(),
                "symbols".to_owned(),
                "list".to_owned(),
                "--file".to_owned(),
                path.to_owned(),
                "--content-selection".to_owned(),
                "documentation".to_owned(),
                "--limit".to_owned(),
                "10".to_owned(),
            ],
        )?;
        let symbols_text = serde_json::to_string(&symbols)?;
        if !symbols_text.contains("document-block-1") || !symbols_text.contains(locator) {
            return Err(io::Error::other(format!(
                "CLI symbols omitted exact {path} evidence: {symbols_text}"
            ))
            .into());
        }
        let relations = run_mcp_contract_json(
            &executable,
            &repo,
            &[
                "--db".to_owned(),
                database.display().to_string(),
                "symbols".to_owned(),
                "relations".to_owned(),
                "--view".to_owned(),
                "detailed".to_owned(),
                "--file".to_owned(),
                path.to_owned(),
                "--relation".to_owned(),
                "documents".to_owned(),
                "--direction".to_owned(),
                "outbound".to_owned(),
            ],
        )?;
        require_json_usize(&relations, &["symbol_relations", "returned"], 0)?;
        require_json_usize(&relations, &["symbol_relations", "total", "value"], 0)?;
    }

    let slice_cases = [
        ("docs/guide.pdf", "document-block-1", 1, 1, "Runtime PDF"),
        ("docs/guide.pdf", "document-block-2", 2, 2, "Runtime Form"),
        ("docs/guide.pdf", "document-block-3", 3, 3, "Runtime Form"),
        (
            "docs/guide.docx",
            "document-block-2",
            1,
            1,
            "DOCX evidence marker joined run",
        ),
        (
            "docs/guide.docx",
            "document-block-3",
            3,
            4,
            "After empty\ncontinued",
        ),
        ("docs/guide.docx", "document-block-4", 6, 6, "Inside box"),
        (
            "docs/guide.docx",
            "document-block-5",
            7,
            8,
            "After\u{2011}box\u{00ad}end\ttabbed\nnext page",
        ),
    ];
    for (path, symbol, start, end, content) in slice_cases {
        let slice = run_mcp_contract_json(
            &executable,
            &repo,
            &[
                "--db".to_owned(),
                database.display().to_string(),
                "symbols".to_owned(),
                "slice".to_owned(),
                path.to_owned(),
                symbol.to_owned(),
                "--content-selection".to_owned(),
                "documentation".to_owned(),
            ],
        )?;
        require_json_usize(&slice, &["start_line"], start)?;
        require_json_usize(&slice, &["end_line"], end)?;
        require_json_string(&slice, &["content"], content)?;
    }

    Connection::open(&database)?.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
    let wrong_root = temp.path().join("wrong-document-root");
    let wrong_atlas = wrong_root.join(ATLAS_DIR_NAME);
    fs::create_dir_all(&wrong_atlas)?;
    fs::write(wrong_atlas.join("config.toml"), "[project]\nroot = \".\"\n")?;
    let wrong_database = wrong_atlas.join("projectatlas.db");
    fs::copy(&database, &wrong_database)?;
    let wrong_before = mcp_database_snapshot(&wrong_database)?;
    let wrong_cli = StdCommand::new(&executable)
        .current_dir(&wrong_root)
        .arg("--config")
        .arg(wrong_atlas.join("config.toml"))
        .arg("--db")
        .arg(&wrong_database)
        .args([
            "search",
            "DOCX evidence marker",
            "--file-pattern",
            "docs/guide.docx",
        ])
        .output()?;
    if wrong_cli.status.success()
        || !String::from_utf8_lossy(&wrong_cli.stderr).contains("project_mismatch")
    {
        return Err(
            io::Error::other(format!("wrong-root document CLI search lost typed identity refusal: status={} stdout={} stderr={}", wrong_cli.status, String::from_utf8_lossy(&wrong_cli.stdout), String::from_utf8_lossy(&wrong_cli.stderr))).into(),
        );
    }

    let mut session = McpContractSession::spawn(&executable, &repo, &database)?;
    let operation_result = (|| -> Result<(), Box<dyn Error>> {
        let files = session.call_tool(
            "atlas_files",
            &json!({
                "project_path": repo.as_path(),
                "file_pattern": "docs/*",
                "content_selection": "documentation",
                "limit": 10
            }),
        )?;
        if !files.contains("docs/guide.pdf") || !files.contains("docs/guide.docx") {
            return Err(io::Error::other(format!(
                "MCP files navigation omitted bounded documents: {files}"
            ))
            .into());
        }
        let wrong_mcp = session.call_tool_error("atlas_search", &json!({
            "project_path": wrong_root, "pattern": "DOCX evidence marker", "file_pattern": "docs/guide.docx"
        }))?;
        if !wrong_mcp.contains("project_mismatch")
            || mcp_database_snapshot(&wrong_database)?.authoritative != wrong_before.authoritative
        {
            return Err(io::Error::other(
                "wrong-root MCP document search lost identity or no-mutation behavior",
            )
            .into());
        }
        for (path, marker, description, locator) in cases {
            let summary = session.call_tool(
                "atlas_file_summary",
                &json!({
                    "project_path": repo.as_path(), "file": path,
                    "content_selection": "documentation", "limit": 10
                }),
            )?;
            if !summary.contains(description) {
                return Err(
                    io::Error::other(format!("MCP summary omitted {path}: {summary}")).into(),
                );
            }
            let payload: Value = toon_format::decode_default(&summary)?;
            require_json_contains(&payload, &["file_summary", "content_summary"], marker)?;
            if json_at(&payload, &["file_summary", "content_summary"])?
                .as_str()
                .unwrap_or_default()
                .contains("document-block-")
            {
                return Err(
                    io::Error::other("MCP document summary exposed graph identities").into(),
                );
            }
            let symbols = session.call_tool(
                "atlas_symbols",
                &json!({
                    "project_path": repo.as_path(), "file": path,
                    "content_selection": "documentation", "limit": 10
                }),
            )?;
            if !symbols.contains("document-block-1") || !symbols.contains(locator) {
                return Err(io::Error::other(format!(
                    "MCP symbols omitted exact {path} evidence: {symbols}"
                ))
                .into());
            }
            let search = session.call_tool(
                "atlas_search",
                &json!({
                    "project_path": repo.as_path(), "pattern": marker, "file_pattern": path,
                    "content_selection": "documentation", "limit": 10
                }),
            )?;
            if !search.contains(path) || !search.contains(marker) {
                return Err(
                    io::Error::other(format!("MCP search omitted {path}: {search}")).into(),
                );
            }
            let relations: Value = toon_format::decode_default(&session.call_tool(
                "atlas_symbol_relations",
                &json!({
                    "project_path": repo.as_path(), "view": "detailed", "file": path,
                    "relation": "documents", "direction": "outbound", "limit": 10
                }),
            )?)?;
            require_json_usize(&relations, &["symbol_relations", "returned"], 0)?;
            require_json_usize(&relations, &["symbol_relations", "total", "value"], 0)?;
        }
        for (path, symbol, start, end, content) in slice_cases {
            let slice: Value = toon_format::decode_default(&session.call_tool(
                "atlas_slice",
                &json!({"project_path": repo.as_path(), "file": path, "symbol": symbol,
                        "content_selection": "documentation"}),
            )?)?;
            require_json_usize(&slice, &["slice", "start_line"], start)?;
            require_json_usize(&slice, &["slice", "end_line"], end)?;
            require_json_string(&slice, &["slice", "content"], content)?;
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(operation_result, || session.shutdown())?;

    fs::write(
        &pdf_path,
        make_pdf(
            "BT /F1 12 Tf 72 500 Td (First) Tj 108 0 Td (Second) Tj -108 -100 Td (Next) Tj ET",
        ),
    )?;
    run_scan(&repo, &database)?;
    let rotated_slice = run_mcp_contract_json(
        &executable,
        &repo,
        &[
            "--db".to_owned(),
            database.display().to_string(),
            "symbols".to_owned(),
            "slice".to_owned(),
            "docs/guide.pdf".to_owned(),
            "document-block-1".to_owned(),
            "--content-selection".to_owned(),
            "documentation".to_owned(),
        ],
    )?;
    require_json_string(&rotated_slice, &["content"], "First Second")?;
    let mcp_pdf_slice = |expected_error| -> Result<Value, Box<dyn Error>> {
        let mut session = McpContractSession::spawn(&executable, &repo, &database)?;
        let result = session.call_tool_text(
            "atlas_slice",
            &json!({
                "project_path": repo.as_path(), "file": "docs/guide.pdf",
                "symbol": "document-block-2", "content_selection": "documentation"
            }),
            expected_error,
        );
        let shutdown = session.shutdown();
        let text = result?;
        shutdown?;
        Ok(toon_format::decode_default(&text)?)
    };
    require_json_string(&mcp_pdf_slice(false)?, &["slice", "content"], "Next")?;
    for (content, expected) in [
        (
            "0 1 -1 0 612 0 cm\nBT /F1 12 Tf 72 600 Td (Prefix) Tj ET BT /F6 12 Tf 72 500 Td <0001> Tj 18.006 0 Td <0001> Tj ET",
            "ZZ",
        ),
        (
            "0 1 -1 0 612 0 cm\nBT /F3 12 Tf 20 TL 72 500 Td q 100 -100 Td (A) Tj Q T* (StateB) Tj 1 0 0 1 115.2 480 Tm (C) Tj ET",
            "StateBC",
        ),
        (
            "0 1 -1 0 612 0 cm\nBT /F1 12 Tf 72 600 Td (Prefix) Tj ET BT /F4 12 Tf 72 500 Td (AB) Tj ET",
            "Z\u{0392}",
        ),
        (
            "0 1 -1 0 612 0 cm\n/CS1 cs 0 0 0 1 sc /CS1 CS 0 0 0 1 SC BT /F1 12 Tf 72 600 Td (Prefix) Tj ET BT /F7 12 Tf 72 500 Td (A) Tj 14.4 0 Td (B) Tj ET",
            "AB",
        ),
        (
            "0 1 -1 0 612 0 cm\nBT /F1 12 Tf 72 600 Td (Prefix) Tj ET BT /F3 12 Tf 72 500 Td <4181> Tj ET",
            "A\u{2022}",
        ),
        (
            "0 1 -1 0 612 0 cm\n/IndexedAlias cs 1 sc /IndexedAlias CS 1 SC BT /F1 12 Tf 72 600 Td (Prefix) Tj ET BT /F9 12 Tf 72 500 Td <27> Tj ET",
            "\u{2019}",
        ),
    ] {
        fs::write(&pdf_path, make_pdf(content))?;
        run_scan(&repo, &database)?;
        let slice = run_mcp_contract_json(
            &executable,
            &repo,
            &[
                "--db".to_owned(),
                database.display().to_string(),
                "symbols".to_owned(),
                "slice".to_owned(),
                "docs/guide.pdf".to_owned(),
                "document-block-2".to_owned(),
                "--content-selection".to_owned(),
                "documentation".to_owned(),
            ],
        )?;
        require_json_string(&slice, &["content"], expected)?;
        require_json_string(&mcp_pdf_slice(false)?, &["slice", "content"], expected)?;
    }
    let before_unsupported_pdf = mcp_database_snapshot(&database)?;
    for (unsupported_content, diagnostic, structure_replacement) in [
        (
            "BT /F1 12 Tf 72 500 Td (Prefix) Tj ET /MissingSubtype Do",
            "malformed pdf",
        ),
        (
            "BT /F1 12 Tf 72 500 Td (Prefix) Tj ET /WrongSubtype Do",
            "malformed pdf",
        ),
        (
            "BT /F1 12 Tf 72 500 Td (Prefix) Tj ET /MissingState gs",
            "malformed pdf",
        ),
        (
            "BT /F1 12 Tf 72 500 Td (Prefix) Tj ET /WrongState gs",
            "malformed pdf",
        ),
        (
            "BT /F1 12 Tf 72 500 Td (Prefix) Tj ET /MissingColor cs",
            "malformed pdf",
        ),
        (
            "BT /F1 12 Tf 72 500 Td (Prefix) Tj ET /WrongColor CS",
            "malformed pdf",
        ),
        (
            "BT /F1 12 Tf 72 500 Td (Prefix) Tj /ReversedChars BMC (desrever) Tj EMC ET",
            "unsupported PDF text semantics",
        ),
        (
            "BT /F1 12 Tf 72 500 Td (Prefix) Tj /ReversedChars << /MCID 0 >> BDC (desrever) Tj EMC ET",
            "unsupported PDF text semantics",
        ),
        (
            "BT /F1 12 Tf 72 500 Td (Prefix) Tj /Span << /ActualText (replacement) >> BDC (glyph) Tj EMC ET",
            "unsupported PDF text semantics",
        ),
        (
            "BT /F1 12 Tf 72 500 Td (Prefix) Tj /F2 12 Tf <0001> Tj ET",
            "unsupported PDF text semantics",
        ),
        (
            "BT /F1 12 Tf 72 500 Td (Prefix) Tj /F5 12 Tf (AB) Tj ET",
            "unsupported PDF text semantics",
        ),
        (
            "BT /F1 12 Tf 72 500 Td (Prefix) Tj /F6 12 Tf <00010002> Tj ET",
            "unsupported PDF text semantics",
        ),
        (
            "BT /F1 12 Tf 72 500 Td (Prefix) Tj /F3 12 Tf <4101> Tj ET",
            "unsupported PDF text semantics",
        ),
        (
            "BT /F1 12 Tf 72 500 Td (Prefix) Tj /F8 12 Tf (AB) Tj ET",
            "malformed pdf",
        ),
    ].into_iter().map(|(content, diagnostic)| (content, diagnostic, false)).chain([
        (
            "BT /F1 12 Tf 72 500 Td (Prefix) Tj /Span << /MCID 0 >> BDC (glyph) Tj EMC ET",
            "unsupported PDF text semantics",
            true,
        ),
    ]) {
        fs::write(&pdf_path, make_pdf_with_replacement(unsupported_content, structure_replacement))?;
        let unsupported_pdf = StdCommand::new(&executable)
            .current_dir(&repo)
            .arg("--db")
            .arg(&database)
            .args(["scan", "."])
            .output()?;
        if unsupported_pdf.status.success()
            || !String::from_utf8_lossy(&unsupported_pdf.stderr).contains(diagnostic)
            || before_unsupported_pdf.authoritative
                != mcp_database_snapshot(&database)?.authoritative
        {
            return Err(
                io::Error::other("unsupported PDF replaced the complete publication").into(),
            );
        }
        require_json_contains(&mcp_pdf_slice(true)?, &["error", "message"], diagnostic)?;
        if before_unsupported_pdf.authoritative != mcp_database_snapshot(&database)?.authoritative {
            return Err(
                io::Error::other("unsupported PDF navigation changed authoritative state").into(),
            );
        }
    }
    fs::write(&pdf_path, make_pdf(original_page_content))?;
    run_scan(&repo, &database)?;

    write_docx(&docx_path, "DOCX replacement marker")?;
    run_scan(&repo, &database)?;
    let replacement_search = run_mcp_contract_json(
        &executable,
        &repo,
        &[
            "--db".to_owned(),
            database.display().to_string(),
            "search".to_owned(),
            "DOCX replacement marker".to_owned(),
            "--file-pattern".to_owned(),
            "docs/*.docx".to_owned(),
            "--content-selection".to_owned(),
            "documentation".to_owned(),
        ],
    )?;
    let replacement_text = serde_json::to_string(&replacement_search)?;
    if !replacement_text.contains("docs/guide.docx")
        || !replacement_text.contains("DOCX replacement marker")
        || replacement_text.contains("DOCX evidence marker")
    {
        return Err(io::Error::other(format!(
            "incremental DOCX replacement did not replace indexed text: {replacement_text}"
        ))
        .into());
    }

    let authored_purpose = "Authored document responsibility survives empty replacement.";
    for path in ["docs/guide.pdf", "docs/guide.docx"] {
        Command::new(mcp_contract_executable())
            .current_dir(&repo)
            .arg("--db")
            .arg(&database)
            .args(["purpose", "set", path, authored_purpose])
            .assert()
            .success();
    }
    // Equal-length page-tree replacement preserves the fixture's xref offsets.
    let empty_pdf = String::from_utf8(make_pdf(""))?
        .replace("25 0 obj\n[3 0 R]\nendobj\n", "25 0 obj\n[     ]\nendobj\n")
        .replace("26 0 obj\n1\nendobj\n", "26 0 obj\n0\nendobj\n");
    fs::write(&pdf_path, &empty_pdf)?;
    let mut empty_docx = ZipWriter::new(fs::File::create(&docx_path)?);
    empty_docx.start_file("[Content_Types].xml", FileOptions::default())?;
    empty_docx.write_all(br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#)?;
    empty_docx.start_file("_rels/.rels", FileOptions::default())?;
    empty_docx.write_all(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="main" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#)?;
    empty_docx.start_file("word/document.xml", FileOptions::default())?;
    empty_docx.write_all(br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p/></w:body></w:document>"#)?;
    empty_docx.finish()?;
    run_scan(&repo, &database)?;
    for path in ["docs/guide.pdf", "docs/guide.docx"] {
        let summary = json_summary_command(&repo, &database, path)?;
        require_json_usize(&summary, &["symbol_count"], 0)?;
        let current_summary = json_at(&summary, &["content_summary"])?;
        if current_summary
            .as_str()
            .is_none_or(|summary| summary.trim().is_empty() || summary.contains("document-block-"))
        {
            return Err(io::Error::other("empty document summary was not regenerated").into());
        }
        let persisted = Connection::open(&database)?;
        let text: String = persisted.query_row(
            "SELECT content FROM file_texts WHERE path = ?1",
            [path],
            |row| row.get(0),
        )?;
        let purpose: (String, String, String) = persisted.query_row(
            "SELECT p.purpose, p.status, p.source FROM purposes p JOIN nodes n ON n.id = p.node_id WHERE n.path = ?1",
            [path], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        if !text.is_empty()
            || purpose
                != (
                    authored_purpose.to_owned(),
                    "approved".to_owned(),
                    "agent".to_owned(),
                )
        {
            return Err(io::Error::other(format!(
                "empty {path} retained text or changed authored purpose: {purpose:?}"
            ))
            .into());
        }
        drop(persisted);
        let mut session = McpContractSession::spawn(&executable, &repo, &database)?;
        let result = session.call_tool(
            "atlas_file_summary",
            &json!({
                "project_path": repo.as_path(), "file": path,
                "content_selection": "documentation", "limit": 10
            }),
        );
        let shutdown = session.shutdown();
        let payload: Value = toon_format::decode_default(&result?)?;
        shutdown?;
        require_json_usize(&payload, &["file_summary", "symbol_count"], 0)?;
        if json_at(&payload, &["file_summary", "content_summary"])?
            .as_str()
            .is_none_or(|summary| summary.trim().is_empty() || summary.contains("document-block-"))
        {
            return Err(io::Error::other("MCP empty document summary was not regenerated").into());
        }
    }
    let before_bad_count = mcp_database_snapshot(&database)?;
    fs::write(
        &pdf_path,
        empty_pdf.replace("26 0 obj\n0\nendobj\n", "26 0 obj\n1\nendobj\n"),
    )?;
    let bad_count = StdCommand::new(&executable)
        .current_dir(&repo)
        .arg("--db")
        .arg(&database)
        .args(["scan", "."])
        .output()?;
    if bad_count.status.success()
        || !String::from_utf8_lossy(&bad_count.stderr).contains("malformed pdf document")
        || before_bad_count.authoritative != mcp_database_snapshot(&database)?.authoritative
    {
        return Err(io::Error::other(
            "malformed empty page tree replaced the complete publication",
        )
        .into());
    }
    fs::write(&pdf_path, &empty_pdf)?;
    write_docx(&docx_path, "DOCX replacement marker")?;
    run_scan(&repo, &database)?;

    fs::remove_file(&pdf_path)?;
    run_scan(&repo, &database)?;
    let files_after_delete = run_mcp_contract_json(
        &executable,
        &repo,
        &[
            "--db".to_owned(),
            database.display().to_string(),
            "files".to_owned(),
            "--file-pattern".to_owned(),
            "docs/*".to_owned(),
            "--content-selection".to_owned(),
            "documentation".to_owned(),
        ],
    )?;
    let files_after_delete_text = serde_json::to_string(&files_after_delete)?;
    if files_after_delete_text.contains("docs/guide.pdf")
        || !files_after_delete_text.contains("docs/guide.docx")
    {
        return Err(io::Error::other(format!(
            "incremental document delete left stale navigation rows: {files_after_delete_text}"
        ))
        .into());
    }

    let mcp_docx_search = |marker: &str, expected_error| -> Result<String, Box<dyn Error>> {
        let mut session = McpContractSession::spawn(&executable, &repo, &database)?;
        let result = session.call_tool_text(
            "atlas_search",
            &json!({
                "project_path": repo.as_path(), "pattern": marker,
                "file_pattern": "docs/guide.docx", "content_selection": "documentation", "limit": 10
            }),
            expected_error,
        );
        let shutdown = session.shutdown();
        let text = result?;
        shutdown?;
        Ok(text)
    };

    let before_failed_refresh = mcp_database_snapshot(&database)?;
    for (xml, message) in [
        (
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Partial prefix</w:t><w:t xml:space="invalid">bad</w:t></w:r></w:p></w:body></w:document>"#.as_bytes().to_vec(),
            "xml:space must be default or preserve",
        ),
        (
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Partial prefix</w:t><w:footnoteReference w:id="1"/></w:r></w:p></w:body></w:document>"#.as_bytes().to_vec(),
            "word/_rels/document.xml.rels is missing",
        ),
        (
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Partial prefix</w:t><w:endnoteReference w:id="1"/></w:r></w:p></w:body></w:document>"#.as_bytes().to_vec(),
            "word/_rels/document.xml.rels is missing",
        ),
        (
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><w:body><w:p><w:r><w:t>Partial prefix</w:t></w:r><m:oMath><m:r><m:t>x</m:t></m:r></m:oMath></w:p></w:body></w:document>"#.as_bytes().to_vec(),
            "foreign-namespace text",
        ),
        (
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body><w:p><w:r><w:t>Partial prefix</w:t></w:r><w:subDoc r:id="child"/></w:p></w:body></w:document>"#.as_bytes().to_vec(),
            "word/_rels/document.xml.rels is missing",
        ),
        (
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:future="urn:future"><w:body><w:p><w:r><w:t>Partial prefix</w:t></w:r></w:p><future:wrapper mc:ProcessContent="future:wrapper"><w:p><w:r><w:t>Unsupported policy</w:t></w:r></w:p></future:wrapper></w:body></w:document>"#.as_bytes().to_vec(),
            "DOCX compatibility policy",
        ),
        (
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Partial prefix</w:t><w:ruby><w:rt><w:r><w:t>Reading</w:t></w:r></w:rt><w:rubyBase><w:r><w:t>Base</w:t></w:r></w:rubyBase></w:ruby></w:r></w:p></w:body></w:document>"#.as_bytes().to_vec(),
            "ruby annotations",
        ),
    ] {
        {
            let mut archive = ZipWriter::new(fs::File::create(&docx_path)?);
            archive.start_file("[Content_Types].xml", FileOptions::default())?;
            archive.write_all(br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#)?;
            archive.start_file("_rels/.rels", FileOptions::default())?;
            archive.write_all(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="main" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#)?;
            archive.start_file("word/document.xml", FileOptions::default())?;
            archive.write_all(&xml)?;
            archive.finish()?;
        }
        let unsupported_refresh = StdCommand::new(&executable)
            .current_dir(&repo)
            .arg("--db")
            .arg(&database)
            .args(["scan", "."])
            .output()?;
        if unsupported_refresh.status.success()
            || !String::from_utf8_lossy(&unsupported_refresh.stderr).contains(message)
            || before_failed_refresh.authoritative
                != mcp_database_snapshot(&database)?.authoritative
        {
            return Err(io::Error::other(
                "unsupported DOCX content changed the complete publication",
            )
            .into());
        }
        let unsupported: Value =
            toon_format::decode_default(&mcp_docx_search("DOCX replacement marker", true)?)?;
        require_json_contains(&unsupported, &["error", "message"], message)?;
        if before_failed_refresh.authoritative != mcp_database_snapshot(&database)?.authoritative {
            return Err(io::Error::other(
                "unsupported DOCX navigation changed authoritative state",
            )
            .into());
        }
    }

    {
        let mut archive = ZipWriter::new(fs::File::create(&docx_path)?);
        archive.start_file("[Content_Types].xml", FileOptions::default())?;
        archive.write_all(br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#)?;
        archive.start_file("_rels/.rels", FileOptions::default())?;
        archive.write_all(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="main" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#)?;
        archive.start_file("word/document.xml", FileOptions::default())?;
        let xml = r#"<?xml version="1.0" encoding="UTF-16"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>UTF16 text</w:t><w:sym w:font="Symbol" w:char="F061"/></w:r></w:p></w:body></w:document>"#;
        let xml = std::iter::once(0xfeff)
            .chain(xml.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        archive.write_all(&xml)?;
        archive.finish()?;
    }
    run_scan(&repo, &database)?;
    let utf16_text: String = Connection::open(&database)?.query_row(
        "SELECT content FROM file_texts WHERE path = 'docs/guide.docx'",
        [],
        |row| row.get(0),
    )?;
    if !utf16_text.contains("UTF16 text") || !utf16_text.contains('α') {
        return Err(io::Error::other("valid UTF-16 DOCX lost text or mapped symbol").into());
    }

    {
        let mut archive = ZipWriter::new(fs::File::create(&docx_path)?);
        archive.start_file("[Content_Types].xml", FileOptions::default())?;
        archive.write_all(br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Default Extension="html" ContentType="text/html"/></Types>"#)?;
        archive.start_file("_rels/.rels", FileOptions::default())?;
        archive.write_all(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="main" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#)?;
        archive.start_file("word/document.xml", FileOptions::default())?;
        archive.write_all(br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body><w:p><w:r><w:t>Partial prefix</w:t></w:r></w:p><w:altChunk r:id="html"/></w:body></w:document>"#)?;
        archive.start_file("word/_rels/document.xml.rels", FileOptions::default())?;
        archive.write_all(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="html" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/aFChunk" Target="import.html"/></Relationships>"#)?;
        archive.start_file("word/import.html", FileOptions::default())?;
        archive.write_all(b"<p>Imported</p>")?;
        archive.finish()?;
    }
    run_scan(&repo, &database)?;
    let partial: String = Connection::open(&database)?.query_row(
        "SELECT reason FROM graph_coverage WHERE scope_path = 'docs/guide.docx' AND relation_scope IS NULL",
        [],
        |row| row.get(0),
    )?;
    if !partial.contains("unexamined_story") {
        return Err(io::Error::other(
            "valid alternate-format import lacked local partial coverage",
        )
        .into());
    }
    write_docx(&docx_path, "DOCX replacement marker")?;
    run_scan(&repo, &database)?;
    let repaired_text: String = Connection::open(&database)?.query_row(
        "SELECT content FROM file_texts WHERE path = 'docs/guide.docx'",
        [],
        |row| row.get(0),
    )?;
    if !repaired_text.contains("DOCX replacement marker") {
        return Err(io::Error::other("DOCX repair lost the restored text").into());
    }
    let before_failed_refresh = mcp_database_snapshot(&database)?;

    fs::write(
        &docx_path,
        vec![b' '; projectatlas_symbols::MAX_DOCUMENT_COMPRESSED_BYTES + 1],
    )?;
    let oversized_refresh = StdCommand::new(&executable)
        .current_dir(&repo)
        .arg("--db")
        .arg(&database)
        .args(["scan", "."])
        .output()?;
    if oversized_refresh.status.success()
        || before_failed_refresh.authoritative != mcp_database_snapshot(&database)?.authoritative
    {
        return Err(
            io::Error::other("oversized DOCX replaced the last complete publication").into(),
        );
    }
    fs::write(&docx_path, b"PK\x03\x04truncated-document")?;
    let failed_refresh = StdCommand::new(&executable)
        .current_dir(&repo)
        .arg("--db")
        .arg(&database)
        .args(["scan", "."])
        .output()?;
    if failed_refresh.status.success() {
        return Err(io::Error::other("malformed DOCX refresh was published").into());
    }
    let after_failed_refresh = mcp_database_snapshot(&database)?;
    if before_failed_refresh.authoritative != after_failed_refresh.authoritative {
        return Err(io::Error::other(
            "malformed DOCX refresh changed the last complete SQLite publication",
        )
        .into());
    }
    // MCP refreshes stale input before navigation; the malformed replacement must
    // fail without advertising stale evidence or replacing the stored generation.
    let retained: Value =
        toon_format::decode_default(&mcp_docx_search("DOCX replacement marker", true)?)?;
    require_json_string(&retained, &["error", "kind"], "error")?;
    require_json_contains(
        &retained,
        &["error", "message"],
        "document extraction failed for docs/guide.docx",
    )?;
    if before_failed_refresh.authoritative != mcp_database_snapshot(&database)?.authoritative {
        return Err(io::Error::other(
            "post-failure navigation changed authoritative document state",
        )
        .into());
    }
    write_docx(&docx_path, "DOCX repaired marker")?;
    run_scan(&repo, &database)?;
    let repaired_search = run_mcp_contract_json(
        &executable,
        &repo,
        &[
            "--db".to_owned(),
            database.display().to_string(),
            "search".to_owned(),
            "DOCX repaired marker".to_owned(),
            "--file-pattern".to_owned(),
            "docs/*.docx".to_owned(),
            "--content-selection".to_owned(),
            "documentation".to_owned(),
        ],
    )?;
    let repaired_text = serde_json::to_string(&repaired_search)?;
    if !repaired_text.contains("docs/guide.docx")
        || !repaired_text.contains("DOCX repaired marker")
        || repaired_text.contains("DOCX replacement marker")
    {
        return Err(io::Error::other(format!(
            "DOCX repair/retry did not publish the repaired text: {repaired_text}"
        ))
        .into());
    }
    let repaired_mcp = mcp_docx_search("DOCX repaired marker", false)?;
    if !repaired_mcp.contains("docs/guide.docx")
        || !repaired_mcp.contains("DOCX repaired marker")
        || repaired_mcp.contains("DOCX replacement marker")
    {
        return Err(io::Error::other(format!(
            "MCP repair/retry lost repaired document evidence: {repaired_mcp}"
        ))
        .into());
    }
    let override_repo = temp.path().join("document-language-overrides");
    fs::create_dir_all(&override_repo)?;
    fs::write(override_repo.join(PDF_FILE), "pub fn overridden_pdf() {}\n")?;
    fs::write(override_repo.join(DOCX_FILE), "# Overridden document\n")?;
    fs::write(
        override_repo.join("projectatlas.toml"),
        "[project]\nroot = \".\"\n[scan.language_overrides]\n\".pdf\" = \"rust\"\n\".docx\" = \"markdown\"\n",
    )?;
    let override_db = override_repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    run_scan(&override_repo, &override_db)?;
    for (path, name) in [
        (PDF_FILE, "overridden_pdf"),
        (DOCX_FILE, "Overridden document"),
    ] {
        let symbols = run_mcp_contract_json(
            &executable,
            &override_repo,
            &[
                "--db".to_owned(),
                override_db.display().to_string(),
                "symbols".to_owned(),
                "list".to_owned(),
                "--file".to_owned(),
                path.to_owned(),
            ],
        )?;
        if !serde_json::to_string(&symbols)?.contains(name) {
            return Err(
                io::Error::other("explicit document language override lost its symbols").into(),
            );
        }
        let mut session = McpContractSession::spawn(&executable, &override_repo, &override_db)?;
        let result = session.call_tool(
            "atlas_search",
            &json!({
                "project_path": override_repo.as_path(), "pattern": name, "file_pattern": path,
            }),
        );
        let shutdown = session.shutdown();
        let result = result?;
        shutdown?;
        if !result.contains(name) || !result.contains(path) {
            return Err(
                io::Error::other("explicit document language override lost indexed text").into(),
            );
        }
    }
    Ok(())
}

#[test]
fn relation_defaults_and_legacy_limits_hold_at_real_adapter_boundaries()
-> Result<(), Box<dyn Error>> {
    const RELATION_FIXTURE_FILE: &str = "lib.py";
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join("bounded-relation-clients");
    fs::create_dir_all(&repo)?;
    let mut source = String::new();
    for index in 0..30 {
        writeln!(source, "import module_{index}")?;
    }
    fs::write(repo.join(RELATION_FIXTURE_FILE), &source)?;
    let database = repo.join(ATLAS_DIR_NAME).join("projectatlas.db");
    run_scan(&repo, &database)?;
    let stored = AtlasStore::open_read_only(&database)?;
    let legacy_rows = stored.symbol_relation_count()?;
    let publication = stored.index_publication()?;
    if !(11..=50).contains(&legacy_rows) {
        return Err(
            io::Error::other("compatibility fixture must exercise omitted 50-row limit").into(),
        );
    }
    drop(stored);
    let executable = mcp_contract_executable();
    let cli = |format: &str, arguments: &[&str]| {
        StdCommand::new(&executable)
            .current_dir(&repo)
            .env("PROJECTATLAS_NO_TELEMETRY", "1")
            .arg("--db")
            .arg(&database)
            .args(["--format", format, "symbols", "relations"])
            .args(arguments)
            .output()
    };
    for format in ["json", "toon"] {
        let output = cli(format, &["--file", RELATION_FIXTURE_FILE])?;
        if !output.status.success() || output.stdout.len() > 32 * 1_024 {
            return Err(io::Error::other(format!(
                "default {format} relation bound failed: {}",
                String::from_utf8_lossy(&output.stderr)
            ))
            .into());
        }
        let page: Value = if format == "json" {
            serde_json::from_slice(&output.stdout)?
        } else {
            toon_format::decode_default(&String::from_utf8(output.stdout)?)?
        };
        if !page
            .pointer("/symbol_relations/returned")
            .and_then(Value::as_u64)
            .is_some_and(|rows| (1..=10).contains(&rows))
        {
            return Err(io::Error::other("default page did not return bounded useful rows").into());
        }
        if page.pointer("/symbol_relations/anchor").is_none() {
            return Err(
                io::Error::other("ordinary relation call did not use detailed navigation").into(),
            );
        }
        let complete = cli(
            format,
            &["--view", "legacy", "--file", RELATION_FIXTURE_FILE],
        )?;
        if !complete.status.success() {
            return Err(io::Error::other(format!(
                "complete legacy {format} failed: {}",
                String::from_utf8_lossy(&complete.stderr)
            ))
            .into());
        }
        let size = complete.stdout.len();
        let rows: Value = if format == "json" {
            serde_json::from_slice(&complete.stdout)?
        } else {
            toon_format::decode_default(&String::from_utf8(complete.stdout)?)?
        };
        let array = if format == "json" {
            rows.as_array()
        } else {
            rows.get("symbol_relations").and_then(Value::as_array)
        }
        .ok_or_else(|| io::Error::other("explicit legacy array shape changed"))?;
        if array.len() != legacy_rows {
            return Err(
                io::Error::other("omitted legacy limit silently lost eligible rows").into(),
            );
        }
        for (bound, succeeds) in [(size, true), (size - 1, false)] {
            let bound = bound.to_string();
            let result = cli(
                format,
                &[
                    "--view",
                    "legacy",
                    "--file",
                    RELATION_FIXTURE_FILE,
                    "--output-bytes",
                    &bound,
                ],
            )?;
            if result.status.success() != succeeds {
                return Err(io::Error::other(format!(
                    "{format} legacy byte admission ignored actual encoded bytes"
                ))
                .into());
            }
            if !succeeds {
                let error: Value = if format == "json" {
                    serde_json::from_slice(&result.stderr)?
                } else {
                    toon_format::decode_default(&String::from_utf8(result.stderr)?)?
                };
                require_json_string(&error, &["error", "kind"], "legacy_relation_limit")?;
                require_json_string(
                    &error,
                    &["error", "legacy_relation_limit", "scope"],
                    "output",
                )?;
                require_json_usize(
                    &error,
                    &["error", "legacy_relation_limit", "encoded_bytes"],
                    size,
                )?;
            }
        }
    }
    for arguments in [
        vec![],
        vec![
            "--view",
            "legacy",
            "--file",
            RELATION_FIXTURE_FILE,
            "--limit",
            "0",
        ],
        vec![
            "--view",
            "legacy",
            "--file",
            RELATION_FIXTURE_FILE,
            "--limit",
            "10",
        ],
        vec![
            "--view",
            "legacy",
            "--file",
            RELATION_FIXTURE_FILE,
            "--limit",
            "10001",
            "--output-bytes",
            "4096",
        ],
        vec![
            "--view",
            "legacy",
            "--file",
            RELATION_FIXTURE_FILE,
            "--output-bytes",
            "262145",
        ],
        vec![
            "--view",
            "legacy",
            "--file",
            RELATION_FIXTURE_FILE,
            "--depth",
            "1",
        ],
    ] {
        let output = cli("json", &arguments)?;
        if output.status.success() || output.stderr.is_empty() {
            return Err(io::Error::other(format!(
                "invalid/incomplete CLI relation request succeeded: {arguments:?}"
            ))
            .into());
        }
    }
    let initial = cli("json", &["--file", RELATION_FIXTURE_FILE])?;
    let mut page: Value = serde_json::from_slice(&initial.stdout)?;
    let mut seen = BTreeSet::new();
    let mut pages = 0;
    loop {
        pages += 1;
        for row in page
            .pointer("/symbol_relations/rows")
            .and_then(Value::as_array)
            .ok_or_else(|| io::Error::other("detailed page has no rows"))?
        {
            if !seen.insert(serde_json::to_string(&row["relation"])?) {
                return Err(
                    io::Error::other("default continuation repeated a logical relation").into(),
                );
            }
        }
        let Some(cursor) = page
            .pointer("/symbol_relations/continuation")
            .and_then(Value::as_str)
        else {
            break;
        };
        if pages >= 10 {
            return Err(io::Error::other("default continuation did not terminate").into());
        }
        let output = cli(
            "json",
            &["--file", RELATION_FIXTURE_FILE, "--cursor", cursor],
        )?;
        if !output.status.success() || output.stdout.len() > 32 * 1_024 {
            return Err(io::Error::other("default continuation lost its bounded response").into());
        }
        page = serde_json::from_slice(&output.stdout)?;
    }
    if pages < 2 || seen.len() != legacy_rows {
        return Err(io::Error::other("default edge budget prevented continuation progress").into());
    }

    let mut session = McpContractSession::spawn(&executable, &repo, &database)?;
    let operation = (|| -> Result<(), Box<dyn Error>> {
        let default_text = session.call_tool(
            "atlas_symbol_relations",
            &json!({"file": RELATION_FIXTURE_FILE}),
        )?;
        if default_text.len() > 32 * 1_024 {
            return Err(io::Error::other("MCP detailed default exceeded bytes").into());
        }
        let default: Value = toon_format::decode_default(&default_text)?;
        if !default
            .pointer("/symbol_relations/returned")
            .and_then(Value::as_u64)
            .is_some_and(|rows| (1..=10).contains(&rows))
        {
            return Err(
                io::Error::other("MCP default page did not return bounded useful rows").into(),
            );
        }
        let first_cursor = default
            .pointer("/symbol_relations/continuation")
            .and_then(Value::as_str)
            .ok_or_else(|| io::Error::other("MCP default page has no continuation"))?
            .to_string();
        let mut mcp_page = default;
        let mut mcp_seen = BTreeSet::new();
        let mut mcp_pages = 0;
        loop {
            mcp_pages += 1;
            for row in mcp_page
                .pointer("/symbol_relations/rows")
                .and_then(Value::as_array)
                .ok_or_else(|| io::Error::other("MCP detailed page has no rows"))?
            {
                if !mcp_seen.insert(serde_json::to_string(&row["relation"])?) {
                    return Err(io::Error::other("MCP continuation repeated a relation").into());
                }
            }
            let Some(cursor) = mcp_page
                .pointer("/symbol_relations/continuation")
                .and_then(Value::as_str)
            else {
                break;
            };
            if mcp_pages >= 10 {
                return Err(io::Error::other("MCP continuation did not terminate").into());
            }
            let next = session.call_tool(
                "atlas_symbol_relations",
                &json!({"file": RELATION_FIXTURE_FILE, "cursor": cursor}),
            )?;
            if next.len() > 32 * 1_024 {
                return Err(io::Error::other("MCP continuation exceeded bytes").into());
            }
            mcp_page = toon_format::decode_default(&next)?;
        }
        if mcp_pages < 2 || mcp_seen != seen {
            return Err(
                io::Error::other("MCP continuation lost complete CLI relation coverage").into(),
            );
        }
        let mut wrong_root_cursor: Value = serde_json::from_str(&first_cursor)?;
        let root_digest = wrong_root_cursor
            .pointer_mut("/binding/root_digest/0")
            .ok_or_else(|| io::Error::other("cursor omitted selected-root binding"))?;
        *root_digest = json!(root_digest.as_u64().unwrap_or_default() ^ 1);
        let wrong_root = session.call_tool_error(
            "atlas_symbol_relations",
            &json!({"file": RELATION_FIXTURE_FILE, "cursor": serde_json::to_string(&wrong_root_cursor)?}),
        )?;
        if !wrong_root.contains("cursor is stale for project root") {
            return Err(io::Error::other("MCP accepted a different root digest").into());
        }
        let complete = session.call_tool(
            "atlas_symbol_relations",
            &json!({"view": "legacy", "file": RELATION_FIXTURE_FILE}),
        )?;
        let decoded: Value = toon_format::decode_default(&complete)?;
        if decoded
            .get("symbol_relations")
            .and_then(Value::as_array)
            .map(Vec::len)
            != Some(legacy_rows)
        {
            return Err(io::Error::other("MCP explicit legacy omitted complete rows").into());
        }
        for (arguments, resource_error) in [
            (json!({}), false),
            (
                json!({"view": "legacy", "file": RELATION_FIXTURE_FILE, "limit": 10}),
                true,
            ),
            (
                json!({"view": "legacy", "file": RELATION_FIXTURE_FILE, "limit": 0}),
                false,
            ),
            (
                json!({"view": "legacy", "file": RELATION_FIXTURE_FILE, "limit": 10001, "output_bytes": 4096}),
                false,
            ),
            (
                json!({"view": "legacy", "file": RELATION_FIXTURE_FILE, "output_bytes": complete.len() - 1}),
                true,
            ),
            (
                json!({"view": "legacy", "file": RELATION_FIXTURE_FILE, "direction": "outbound"}),
                false,
            ),
        ] {
            let error = session.call_tool_error("atlas_symbol_relations", &arguments)?;
            let decoded: Value = toon_format::decode_default(&error)?;
            if resource_error {
                require_json_string(&decoded, &["error", "kind"], "legacy_relation_limit")?;
            }
            if arguments.get("limit").and_then(Value::as_u64) == Some(10) {
                require_json_string(
                    &decoded,
                    &["error", "legacy_relation_limit", "limit"],
                    "rows",
                )?;
                require_json_usize(
                    &decoded,
                    &["error", "legacy_relation_limit", "work", "candidate_rows"],
                    11,
                )?;
            }
            if decoded.get("error").is_none() {
                return Err(io::Error::other(
                    "MCP invalid legacy request returned successful data",
                )
                .into());
            }
            if error.len() > 8 * 1_024 {
                return Err(io::Error::other("relation refusal diagnostic is unbounded").into());
            }
        }
        // Force a selected-project wrapper, then test its complete encoded byte boundary.
        let other = temp.path().join("routed-relations");
        fs::create_dir_all(&other)?;
        fs::write(
            other.join("lib.rs"),
            "pub fn target() {}\npub fn caller() { target(); }\n",
        )?;
        fs::write(other.join(RELATION_FIXTURE_FILE), &source)?;
        run_scan(&other, &other.join(ATLAS_DIR_NAME).join("projectatlas.db"))?;
        let replay = session.call_tool_error(
            "atlas_symbol_relations",
            &json!({"project_path": other, "file": RELATION_FIXTURE_FILE, "cursor": first_cursor}),
        )?;
        if !replay.contains("cursor is stale for project identity") {
            return Err(io::Error::other("MCP accepted another selected project's cursor").into());
        }

        let mut routed =
            json!({"view": "legacy", "file": other.join("lib.rs"), "nearest_project": true});
        let wrapped = session.call_tool("atlas_symbol_relations", &routed)?;
        if !wrapped.contains("selected_project") {
            return Err(io::Error::other("routed legacy fixture omitted project audit").into());
        }
        routed["output_bytes"] = json!(wrapped.len() - 1);
        let refusal: Value = toon_format::decode_default(
            &session.call_tool_error("atlas_symbol_relations", &routed)?,
        )?;
        require_json_string(&refusal, &["error", "kind"], "legacy_relation_limit")?;
        require_json_string(
            &refusal,
            &["error", "legacy_relation_limit", "scope"],
            "output",
        )?;
        Ok(())
    })();
    complete_mcp_test_after_shutdown(operation, || session.shutdown())?;
    if AtlasStore::open_read_only(&database)?.index_publication()? != publication {
        return Err(io::Error::other("relation reads mutated publication").into());
    }
    Ok(())
}

#[test]
fn external_git_exclusions_agree_across_cli_mcp_and_refresh() -> Result<(), Box<dyn Error>> {
    const POLICY_HOME_DIRECTORY: &str = "isolated-home";
    const POLICY_DATABASE_PATH: &str = ".projectatlas/projectatlas.db";
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join(TEST_REPO_DIR);
    let home = temp.path().join(POLICY_HOME_DIRECTORY);
    fs::create_dir(&repo)?;
    fs::create_dir(&home)?;
    git_success(&repo, &["init", "--quiet"])?;
    let configuration = temp.path().join(EXTERNAL_GIT_CONFIGURATION_FILE);
    let rules = temp.path().join("global rules.ignore");
    let configuration_text = configuration
        .to_str()
        .ok_or_else(|| io::Error::other("fixture configuration is not UTF-8"))?;
    let rules_text = rules
        .to_str()
        .ok_or_else(|| io::Error::other("fixture exclusions are not UTF-8"))?;
    git_success(
        &repo,
        &[
            "config",
            "--file",
            configuration_text,
            "core.excludesFile",
            rules_text,
        ],
    )?;
    fs::write(&rules, "global.rs\nmissing-policy.rs\n")?;
    fs::write(repo.join(".git/info/exclude"), "shared.rs\n")?;
    fs::write(
        repo.join("README.md"),
        "# Policy\n\n[global](global.rs)\n[shared](shared.rs)\n[missing](missing-policy.rs)\n[kept](kept.rs)\n",
    )?;
    for name in ["global.rs", "shared.rs", "kept.rs"] {
        fs::write(repo.join(name), "pub fn selected() {}\n")?;
    }
    let home_text = home
        .to_str()
        .ok_or_else(|| io::Error::other("fixture home is not UTF-8"))?;
    let xdg = home.join(XDG_CONFIGURATION_DIRECTORY);
    let xdg_text = xdg
        .to_str()
        .ok_or_else(|| io::Error::other("fixture XDG path is not UTF-8"))?;
    let environment = [
        ("HOME", Some(home_text)),
        ("XDG_CONFIG_HOME", Some(xdg_text)),
        ("GIT_CONFIG_GLOBAL", Some(configuration_text)),
        ("GIT_CONFIG_SYSTEM", Some("/dev/null")),
        ("GIT_CONFIG_NOSYSTEM", Some("false")),
        ("PROJECTATLAS_NO_TELEMETRY", Some("1")),
    ];
    for level in ["--global", "--system"] {
        let output = git_command_for_root(&repo)
            .args(["config", level, "--list"])
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "false")
            .output()?;
        if !output.status.success() || !output.stdout.is_empty() {
            return Err(io::Error::other(format!(
                "native Git did not disable {level} configuration: {}",
                String::from_utf8_lossy(&output.stderr)
            ))
            .into());
        }
    }
    let executable = mcp_contract_executable();
    let database = repo.join(POLICY_DATABASE_PATH);
    let cli = |root: &Path, db: &Path, arguments: &[&str]| -> Result<Value, Box<dyn Error>> {
        let mut command = StdCommand::new(&executable);
        command
            .current_dir(root)
            .args(["--format", "json", "--db"])
            .arg(db)
            .args(arguments);
        for (key, value) in environment {
            if let Some(value) = value {
                command.env(key, value);
            }
        }
        let output = command.output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "policy CLI {arguments:?} failed: {}",
                String::from_utf8_lossy(&output.stderr)
            ))
            .into());
        }
        Ok(serde_json::from_slice(&output.stdout)?)
    };
    let relations = [
        "symbols",
        "relations",
        "--view",
        "detailed",
        "--file",
        "README.md",
        "--direction",
        "outbound",
        "--relation",
        "documents",
        "--content-selection",
        "documentation",
        "--limit",
        "10",
    ];
    let verify = |value: &Value, ignored: usize, missing: usize| -> Result<(), Box<dyn Error>> {
        let rows = value
            .pointer("/symbol_relations/rows")
            .and_then(Value::as_array)
            .ok_or_else(|| io::Error::other("policy relation rows are absent"))?;
        if rows.len() != 4
            || rows
                .iter()
                .filter(|row| {
                    row.get("document_unresolved_reason")
                        .and_then(Value::as_str)
                        == Some("ignored")
                })
                .count()
                != ignored
            || rows
                .iter()
                .filter(|row| {
                    row.get("document_unresolved_reason")
                        .and_then(Value::as_str)
                        == Some("missing")
                })
                .count()
                != missing
        {
            return Err(
                io::Error::other(format!("policy document outcomes differ: {value}")).into(),
            );
        }
        Ok(())
    };
    cli(&repo, &database, &["scan", "."])?;
    verify(&cli(&repo, &database, &relations)?, 3, 0)?;
    let (identity, reviewed, initial) = {
        let store = AtlasStore::open_for_project(&database, &repo)?;
        store.set_purpose(
            "kept.rs",
            "Expose the retained public policy fixture",
            PurposeSource::Agent,
        )?;
        (
            store.project_instance_id()?,
            store.load_node_by_path("kept.rs")?.map(|row| row.purpose),
            store.index_publication()?,
        )
    };
    let (mut session, _) =
        McpContractSession::spawn_initialized(&executable, &repo, &database, &environment)?;
    let operation = (|| -> Result<(), Box<dyn Error>> {
        let arguments = json!({"project_path": repo, "file": "README.md", "view": "detailed", "direction": "outbound", "relation": "documents", "content_selection": "documentation", "limit": 10});
        let value: Value =
            toon_format::decode_default(&session.call_tool("atlas_symbol_relations", &arguments)?)?;
        verify(&value, 3, 0)?;
        fs::write(&rules, "global.rs\n")?;
        let refusal: Value = toon_format::decode_default(
            &session.call_tool_error("atlas_symbol_relations", &arguments)?,
        )?;
        require_json_string(&refusal, &["error", "kind"], "refresh_required")?;
        if AtlasStore::open_read_only(&database)?.index_publication()? != initial {
            return Err(io::Error::other("stale document read mutated publication").into());
        }
        let refreshed: Value = toon_format::decode_default(&session.call_tool(
            "atlas_watch_once",
            &json!({"project_path": repo, "path": repo}),
        )?)?;
        if refreshed
            .pointer("/watch/last_symbols/parsed")
            .and_then(Value::as_u64)
            != Some(0)
        {
            return Err(io::Error::other(format!(
                "policy-only MCP refresh reparsed unchanged source: {refreshed}"
            ))
            .into());
        }
        let value: Value =
            toon_format::decode_default(&session.call_tool("atlas_symbol_relations", &arguments)?)?;
        verify(&value, 2, 1)?;
        verify(&cli(&repo, &database, &relations)?, 2, 1)?;
        let after = AtlasStore::open_read_only(&database)?.index_publication()?;
        cli(&repo, &database, &["watch", "--once"])?;
        let store = AtlasStore::open_read_only(&database)?;
        if store.index_publication()? != after
            || store.project_instance_id()? != identity
            || store.load_node_by_path("kept.rs")?.map(|row| row.purpose) != reviewed
        {
            return Err(io::Error::other(
                "policy repair lost identity, approved purpose or no-op stability",
            )
            .into());
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(operation, || session.shutdown())?;

    git_success(&repo, &["add", "README.md", "kept.rs"])?;
    git_success(
        &repo,
        &[
            "-c",
            "user.name=Policy Fixture",
            "-c",
            "user.email=policy@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "Seed policy fixture",
        ],
    )?;
    let linked = temp.path().join("linked");
    let linked_text = linked
        .to_str()
        .ok_or_else(|| io::Error::other("fixture linked root is not UTF-8"))?;
    git_success(
        &repo,
        &[
            "worktree",
            "add",
            "--quiet",
            "--detach",
            linked_text,
            "HEAD",
        ],
    )?;
    for name in ["global.rs", "shared.rs"] {
        fs::write(linked.join(name), "pub fn excluded() {}\n")?;
    }
    let mut oracle = git_command_for_root(&linked);
    oracle.args(["check-ignore", "--no-index", "global.rs", "shared.rs"]);
    for (key, value) in environment {
        if let Some(value) = value {
            oracle.env(key, value);
        }
    }
    let oracle = oracle.output()?;
    if !oracle.status.success()
        || !String::from_utf8(oracle.stdout)?
            .lines()
            .eq(["global.rs", "shared.rs"])
    {
        return Err(
            io::Error::other("native Git exclusion oracle disagrees with linked fixture").into(),
        );
    }
    let linked_database = linked.join(POLICY_DATABASE_PATH);
    cli(&linked, &linked_database, &["scan", "."])?;
    verify(&cli(&linked, &linked_database, &relations)?, 2, 1)?;
    fs::write(linked.join(".gitignore"), "!global.rs\n!shared.rs\n")?;
    cli(&linked, &linked_database, &["watch", "--once"])?;
    verify(&cli(&linked, &linked_database, &relations)?, 0, 1)?;
    #[cfg(unix)]
    {
        const NESTED_POLICY_DIRECTORY: &str = "nested-inputs";
        for (nested, name) in [
            (false, ".ignore"),
            (false, ".gitignore"),
            (false, ".git/info/exclude"),
            (true, ".ignore"),
            (true, ".gitignore"),
            (true, ".git/info/exclude"),
        ] {
            let directory = if nested {
                repo.join(NESTED_POLICY_DIRECTORY)
            } else {
                repo.clone()
            };
            let input = directory.join(name);
            if let Some(parent) = input.parent() {
                fs::create_dir_all(parent)?;
            }
            let previous = if input.is_file() {
                Some(fs::read(&input)?)
            } else {
                None
            };
            if input.exists() {
                fs::remove_file(&input)?;
            }
            let made = StdCommand::new("mkfifo").arg(&input).output()?;
            if !made.status.success() {
                return Err(io::Error::other("could not create policy FIFO fixture").into());
            }
            let before = AtlasStore::open_read_only(&database)?.index_publication()?;
            let mut command = Command::new(&executable);
            command
                .current_dir(&repo)
                .timeout(Duration::from_secs(5))
                .args(["--format", "json", "--db"])
                .arg(&database)
                .args(["scan", "."]);
            for (key, value) in environment {
                if let Some(value) = value {
                    command.env(key, value);
                }
            }
            let rejected = command.output()?;
            if rejected.status.success()
                || !String::from_utf8_lossy(&rejected.stderr).contains("not a regular file")
            {
                return Err(io::Error::other(format!(
                    "nonregular policy was not refused promptly: {input:?}: {rejected:?}"
                ))
                .into());
            }
            if AtlasStore::open_read_only(&database)?.index_publication()? != before {
                return Err(io::Error::other(
                    "nonregular policy failure changed the last valid publication",
                )
                .into());
            }
            fs::remove_file(&input)?;
            if let Some(previous) = previous {
                fs::write(&input, previous)?;
            }
        }
    }
    Ok(())
}

/// Capture active approved purposes, including their source and review status.
fn approved_purposes(
    store: &AtlasStore,
) -> Result<Vec<projectatlas_core::Purpose>, Box<dyn Error>> {
    Ok(store
        .load_nodes()?
        .into_iter()
        .filter(|row| row.purpose.status == projectatlas_core::PurposeStatus::Approved)
        .map(|row| row.purpose)
        .collect())
}

/// Observe document relations and admit the typed refusal while refresh is pending.
fn observed_document_relations(session: &mut McpContractSession) -> Result<Value, Box<dyn Error>> {
    session.call_tool_with_refresh_recovery(
        "atlas_symbol_relations",
        &json!({"view":"detailed", "file":"README.md", "direction":"outbound", "relation":"documents", "content_selection":"documentation", "limit":10}),
    )
}

/// Keep a distinct source name observable even when its target is the selected database.
fn check_database_object_document_alias(executable: &Path) -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join(TEST_REPO_DIR);
    fs::create_dir(&root)?;
    fs::write(root.join(OBSERVED_SOURCE_PATH), "pub fn retained() {}\n")?;
    fs::write(root.join("README.md"), "# Links\n[target](target.rs)\n")?;
    fs::write(root.join(".gitignore"), ".projectatlas/\n")?;
    let database = temp.path().join(EXTERNAL_DATABASE_FILE_NAME);
    let environment = [
        ("GIT_CONFIG_GLOBAL", Some("")),
        ("GIT_CONFIG_SYSTEM", Some("")),
        ("GIT_CONFIG_NOSYSTEM", Some("1")),
        ("PROJECTATLAS_NO_TELEMETRY", Some("1")),
    ];
    let mut init = StdCommand::new(executable);
    init.current_dir(&root)
        .arg("--db")
        .arg(&database)
        .arg("init");
    for (key, value) in environment {
        if let Some(value) = value {
            init.env(key, value);
        }
    }
    let output = init.output()?;
    rust_binding_require(
        output.status.success(),
        "external database fixture init failed",
    )?;
    let (identity, purposes, revision, publication) = {
        let store = AtlasStore::open_for_project(&database, &root)?;
        store.set_purpose(
            "README.md",
            "Document database aliases",
            PurposeSource::Agent,
        )?;
        (
            store.project_instance_id()?,
            approved_purposes(&store)?,
            store.authored_purpose_revision()?,
            store.index_publication()?,
        )
    };
    let (mut session, _) =
        McpContractSession::spawn_configured(executable, &root, &database, None, &environment)?;
    let operation = (|| -> Result<(), Box<dyn Error>> {
        for _ in 0..2 {
            let value = observed_document_relations(&mut session)?;
            rust_binding_equal(
                &value
                    .pointer("/symbol_relations/rows/0/document_unresolved_reason")
                    .and_then(Value::as_str),
                &Some("missing"),
            )?;
        }
        let target = root.join(OBSERVED_DOCUMENT_TARGET_PATH);
        #[cfg(unix)]
        std::os::unix::fs::symlink(&database, &target)?;
        #[cfg(windows)]
        std::os::windows::fs::symlink_file(&database, &target)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let value = observed_document_relations(&mut session)?;
            if value.pointer("/error/kind").and_then(Value::as_str) == Some("refresh_required") {
                break;
            }
            rust_binding_require(
                Instant::now() < deadline,
                "database-object source alias was swallowed as runtime state",
            )?;
            thread::sleep(Duration::from_millis(10));
        }
        rust_binding_equal(
            &AtlasStore::open_read_only(&database)?.index_publication()?,
            &publication,
        )?;
        let refresh: Value = toon_format::decode_default(
            &session.call_tool("atlas_watch_once", &json!({"path":root}))?,
        )?;
        rust_binding_equal(
            &refresh
                .pointer("/watch/last_symbols/parsed")
                .and_then(Value::as_u64),
            &Some(0),
        )?;
        for _ in 0..2 {
            let value = observed_document_relations(&mut session)?;
            rust_binding_equal(
                &value
                    .pointer("/symbol_relations/rows/0/document_unresolved_reason")
                    .and_then(Value::as_str),
                &Some("outside_root"),
            )?;
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(operation, || session.shutdown())?;
    let store = AtlasStore::open_read_only(&database)?;
    rust_binding_equal(&store.project_instance_id()?, &identity)?;
    rust_binding_equal(&approved_purposes(&store)?, &purposes)?;
    rust_binding_equal(&store.authored_purpose_revision()?, &revision)?;
    rust_binding_require(
        !root.join(PROJECT_DATABASE_PATH).exists(),
        "external binding created an implicit database",
    )
}

#[cfg_attr(windows, ignore = "requires Windows symlink creation")]
#[test]
fn observed_mcp_reconciles_document_only_target_changes() -> Result<(), Box<dyn Error>> {
    for policy in [".ignore", ".gitignore", "global"] {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join(TEST_REPO_DIR);
        fs::create_dir(&root)?;
        let target = root.join(OBSERVED_DOCUMENT_TARGET_PATH);
        fs::write(&target, "pub fn ignored() {}\n")?;
        fs::write(root.join(OBSERVED_SOURCE_PATH), "pub fn retained() {}\n")?;
        fs::write(root.join("README.md"), "# Links\n[target](target.rs)\n")?;
        let rules = if policy == "global" {
            temp.path().join("external.ignore")
        } else {
            root.join(policy)
        };
        fs::write(&rules, "target.rs\n")?;
        let git_config = temp.path().join("global.gitconfig");
        let rules_text = rules
            .to_str()
            .ok_or_else(|| io::Error::other("fixture rules path is not UTF-8"))?;
        fs::write(
            &git_config,
            if policy == "global" {
                format!("[core]\nexcludesFile = {rules_text:?}\n")
            } else {
                "[core]\nexcludesFile = \"\"\n".to_owned()
            },
        )?;
        let git_config_text = git_config
            .to_str()
            .ok_or_else(|| io::Error::other("fixture config path is not UTF-8"))?;
        let environment = [
            ("GIT_CONFIG_GLOBAL", Some(git_config_text)),
            ("GIT_CONFIG_SYSTEM", Some("")),
            ("GIT_CONFIG_NOSYSTEM", Some("1")),
            ("PROJECTATLAS_NO_TELEMETRY", Some("1")),
        ];
        let executable = mcp_contract_executable();
        let mut init = StdCommand::new(&executable);
        init.current_dir(&root).arg("init");
        for (key, value) in environment {
            if let Some(value) = value {
                init.env(key, value);
            }
        }
        let output = init.output()?;
        rust_binding_require(output.status.success(), "document fixture init failed")?;
        let database = root.join(PROJECT_DATABASE_PATH);
        let (identity, purposes, revision) = {
            let store = AtlasStore::open_for_project(&database, &root)?;
            store.set_purpose(
                "README.md",
                "Document target transitions",
                PurposeSource::Agent,
            )?;
            (
                store.project_instance_id()?,
                approved_purposes(&store)?,
                store.authored_purpose_revision()?,
            )
        };
        let (mut session, _) = McpContractSession::spawn_configured(
            &executable,
            &root,
            &database,
            None,
            &environment,
        )?;
        let operation = (|| -> Result<(), Box<dyn Error>> {
            let query = observed_document_relations;
            let reason = |value: &Value| {
                value
                    .pointer("/symbol_relations/rows/0/document_unresolved_reason")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            };
            for _ in 0..2 {
                rust_binding_equal(&reason(&query(&mut session)?), &Some("ignored".to_owned()))?;
            }
            let outside = temp.path().join("outside.rs");
            fs::write(&outside, "pub fn outside() {}\n")?;
            for expected in ["outside_root", "ignored"] {
                let publication = AtlasStore::open_read_only(&database)?.index_publication()?;
                fs::remove_file(&target)?;
                if expected == "outside_root" {
                    #[cfg(unix)]
                    std::os::unix::fs::symlink(&outside, &target)?;
                    #[cfg(windows)]
                    std::os::windows::fs::symlink_file(&outside, &target)?;
                } else {
                    fs::write(&target, "pub fn ignored_again() {}\n")?;
                }
                let deadline = Instant::now() + Duration::from_secs(5);
                loop {
                    let value = query(&mut session)?;
                    if value.pointer("/error/kind").and_then(Value::as_str)
                        == Some("refresh_required")
                    {
                        rust_binding_equal(
                            &value
                                .pointer("/error/refresh_required/reason")
                                .and_then(Value::as_str),
                            &Some("policy_drift"),
                        )?;
                        break;
                    }
                    if Instant::now() >= deadline {
                        return Err(io::Error::other(format!(
                            "observed MCP retained a stale document-only target reason: policy={policy}, expected={expected}, actual={:?}",
                            reason(&value),
                        )).into());
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                // A read refuses stale evidence without mutating the last valid
                // publication; only the explicit refresh owns reconciliation.
                rust_binding_equal(
                    &AtlasStore::open_read_only(&database)?.index_publication()?,
                    &publication,
                )?;
                let refreshed: Value = toon_format::decode_default(
                    &session.call_tool("atlas_watch_once", &json!({"path": root}))?,
                )?;
                rust_binding_equal(
                    &refreshed
                        .pointer("/watch/last_symbols/parsed")
                        .and_then(Value::as_u64),
                    &Some(0),
                )?;
                for _ in 0..2 {
                    rust_binding_equal(&reason(&query(&mut session)?), &Some(expected.to_owned()))?;
                }
            }
            Ok(())
        })();
        complete_mcp_test_after_shutdown(operation, || session.shutdown())?;
        let store = AtlasStore::open_for_project(&database, &root)?;
        rust_binding_equal(&store.project_instance_id()?, &identity)?;
        rust_binding_equal(&approved_purposes(&store)?, &purposes)?;
        rust_binding_equal(&store.authored_purpose_revision()?, &revision)?;
        rust_binding_require(
            store.load_node_by_path("target.rs")?.is_none(),
            "ignored or outside target became indexed source",
        )?;
    }
    check_database_object_document_alias(&mcp_contract_executable())
}

// Inotify delivers the high-frequency individual callbacks used by this native
// flood reproduction. Shared fence/control units run on every native platform.
#[cfg(target_os = "linux")]
#[test]
fn continuous_cli_policy_flood_preserves_refresh_and_later_edits() -> Result<(), Box<dyn Error>> {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    /// Signal only through the owned child boundary; tests can use a harmless witness.
    fn signal(child: &mut Child, signal: &str, executable: &Path) -> Result<(), Box<dyn Error>> {
        // A cached exit must not release a PID and then signal a possible
        // successor. None keeps this child unreaped during the synchronous command.
        if child.try_wait()?.is_some() {
            return Err(io::Error::other("owned watch exited before signal").into());
        }
        let status = StdCommand::new(executable)
            .args([signal, "--"])
            .arg(child.id().to_string())
            .status()?;
        rust_binding_require(status.success(), "owned watch signal failed")
    }

    /// Pause only this owned child at a verified native receive or polling sleep.
    /// Comparing the stopped syscall closes the observation-to-stop race: an
    /// intervening capture must finish before an edit can be admitted here.
    fn during_watch_wait(
        child: &mut Child,
        required_polling: Option<bool>,
        edit: impl FnOnce() -> Result<(), Box<dyn Error>>,
    ) -> Result<bool, Box<dyn Error>> {
        fn has_inotify(descriptors: &Path) -> io::Result<bool> {
            for entry in fs::read_dir(descriptors)? {
                match fs::read_link(entry?.path()) {
                    Ok(target) if target == Path::new("anon_inode:inotify") => return Ok(true),
                    Ok(_) => {}
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
            }
            Ok(false)
        }

        let signal_program = Path::new("kill");
        let process = Path::new("/proc").join(child.id().to_string());
        let descriptors = process.join("fd");
        let wait_channel = process.join("wchan");
        let syscall = process.join("syscall");
        let status = process.join("status");
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut observed_wait = None;
        // Kernel wait-channel symbols can be unavailable or change spelling.
        // Match the actual target ABI call; keep wchan only as diagnostics.
        let is_wait = |snapshot: &str, polling: bool| {
            let mut arguments = snapshot.split_whitespace();
            let Some(number) = arguments
                .next()
                .and_then(|number| number.parse::<nix::libc::c_long>().ok())
            else {
                return false;
            };
            if polling {
                let sleeping = number == nix::libc::SYS_clock_nanosleep;
                // The x86 ABIs also expose nanosleep directly;
                // aarch64 instead provides clock_nanosleep as its sleep ABI.
                #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
                let sleeping = sleeping || number == nix::libc::SYS_nanosleep;
                sleeping
            } else {
                // An untimed channel park is idle; a timed debounce or worker
                // join is not proof that reconciliation has finished.
                let mut argument = || {
                    arguments
                        .next()
                        .and_then(|value| value.strip_prefix("0x"))
                        .and_then(|value| u64::from_str_radix(value, 16).ok())
                };
                let _address = argument();
                let operation = argument();
                let expected = argument();
                let timeout = argument();
                number == nix::libc::SYS_futex
                    && operation.is_some_and(|operation| {
                        let command = operation & 0x7f;
                        command == nix::libc::FUTEX_WAIT as u64
                            || command == nix::libc::FUTEX_WAIT_BITSET as u64
                    })
                    && expected == Some(u64::from(u32::MAX))
                    && timeout == Some(0)
            }
        };
        loop {
            let exit = child.try_wait()?;
            if exit.is_some() {
                return Ok(false);
            }
            if Instant::now() >= deadline {
                return Err(io::Error::other(format!(
                    "watch did not reach its required idle phase: required_polling={required_polling:?}, exit={exit:?}, last_wait={observed_wait:?}"
                )).into());
            }
            let inotify = has_inotify(&descriptors)?;
            let polling = !inotify;
            let channel = fs::read_to_string(&wait_channel)
                .unwrap_or_else(|error| format!("unavailable: {error}"));
            let sampled_syscall = fs::read_to_string(&syscall)?;
            let waiting = is_wait(&sampled_syscall, polling);
            observed_wait = Some((inotify, channel, sampled_syscall.clone()));
            if required_polling.is_some_and(|required| required != polling) || !waiting {
                thread::sleep(Duration::from_millis(10));
                continue;
            }
            if fs::read_to_string(&syscall)? != sampled_syscall {
                continue;
            }
            signal(child, "-STOP", signal_program)?;
            // Resume before returning any error; the caller additionally kills
            // and reaps the owned process on every unsuccessful operation.
            let stopped = (|| -> Result<bool, Box<dyn Error>> {
                while !fs::read_to_string(&status)?.lines().any(|line| {
                    line.starts_with("State:") && line.split_whitespace().nth(1) == Some("T")
                }) {
                    if child.try_wait()?.is_some() || Instant::now() >= deadline {
                        return Err(io::Error::other("owned watch did not stop").into());
                    }
                    thread::sleep(Duration::from_millis(1));
                }
                Ok(fs::read_to_string(&syscall)? == sampled_syscall
                    && has_inotify(&descriptors)? != polling)
            })();
            match stopped {
                Ok(true) => {
                    let result = edit();
                    let resumed = signal(child, "-CONT", signal_program);
                    result?;
                    resumed?;
                    return Ok(true);
                }
                result => {
                    let resumed = signal(child, "-CONT", signal_program);
                    result?;
                    resumed?;
                }
            }
        }
    }

    fn stop_noise(
        stop: &AtomicBool,
        actor: &mut Option<thread::JoinHandle<io::Result<usize>>>,
    ) -> io::Result<usize> {
        stop.store(true, Ordering::Release);
        actor.take().map_or(Ok(0), |actor| {
            actor
                .join()
                .map_err(|_panic| io::Error::other("policy flood actor panicked"))?
        })
    }

    fn await_source(
        child: &mut Child,
        database: &Path,
        path: &str,
    ) -> Result<bool, Box<dyn Error>> {
        let deadline = Instant::now() + Duration::from_secs(60);
        while AtlasStore::open_read_only(database)?
            .load_node_by_path(path)?
            .is_none()
        {
            if child.try_wait()?.is_some() {
                return Ok(false);
            }
            if Instant::now() >= deadline {
                return Err(
                    io::Error::other(format!("watch did not publish source edit {path}")).into(),
                );
            }
            thread::sleep(Duration::from_millis(10));
        }
        Ok(true)
    }

    // The witness never signals a PID, even on the unguarded regression path.
    // A reaped child must be rejected before any signal command is launched.
    let signal_fixture = tempfile::tempdir()?;
    let witness = signal_fixture.path().join("signal");
    fs::write(&witness, "#!/bin/sh\n: > \"$0.called\"\n")?;
    fs::set_permissions(&witness, fs::Permissions::from_mode(0o700))?;
    let mut exited = StdCommand::new("/bin/sh").args(["-c", "exit 0"]).spawn()?;
    rust_binding_require(exited.wait()?.success(), "signal fixture did not exit")?;
    let rejected = signal(&mut exited, "-CONT", &witness);
    rust_binding_require(
        rejected.is_err(),
        "an exited child must be rejected before launching its signal command",
    )?;
    rust_binding_require(
        !witness.with_extension("called").exists(),
        "signal command ran after the child was reaped",
    )?;

    for later_noise in [false, true] {
        let temp = tempfile::tempdir()?;
        let directory = temp.path().canonicalize()?;
        let root = directory.join(TEST_REPO_DIR);
        fs::create_dir_all(root.join(SRC_DIR_NAME))?;
        fs::write(root.join(".gitignore"), ".projectatlas/\n")?;
        fs::write(
            root.join("README.md"),
            "# Watch\n[source](src/file0000.rs)\n[later](src/later.rs)\n",
        )?;
        // Keep the original representative source corpus. Native callback/fence
        // overlap is schedule-dependent; the shared-runner unit forces it.
        for ordinal in 0..512 {
            fs::write(
                root.join(format!("src/file{ordinal:04}.rs")),
                format!("pub fn item_{ordinal}() {{}}\n"),
            )?;
        }
        let database = directory.join("state/atlas.db");
        let rules = directory.join(EXTERNAL_POLICY_RULES_FILE);
        let git_config = directory.join("selected.gitconfig");
        fs::write(&rules, "")?;
        fs::write(&git_config, format!("[core]\nexcludesFile = {rules:?}\n"))?;
        let executable = mcp_contract_executable();
        let command = || {
            let mut command = StdCommand::new(&executable);
            command
                .current_dir(&root)
                .args(["--format", "json", "--db"])
                .arg(&database)
                .env("GIT_CONFIG_GLOBAL", &git_config)
                .env("GIT_CONFIG_SYSTEM", "")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env(
                    "XDG_CONFIG_HOME",
                    directory.join(XDG_CONFIGURATION_DIRECTORY),
                )
                .env("PROJECTATLAS_NO_TELEMETRY", "1");
            command
        };
        Command::from_std(command())
            .arg("init")
            .timeout(Duration::from_secs(60))
            .assert()
            .success();
        let (identity, purposes, revision) = {
            let store = AtlasStore::open_for_project(&database, &root)?;
            store.set_purpose(
                "README.md",
                "Retain watch guide responsibility",
                PurposeSource::Agent,
            )?;
            store.set_purpose(
                "src/file0000.rs",
                "Retain source responsibility",
                PurposeSource::Agent,
            )?;
            (
                store.project_instance_id()?,
                mcp_database_snapshot(&database)?.authored_purposes,
                store.authored_purpose_revision()?,
            )
        };
        fs::write(root.join("src/ready.rs"), "pub fn ready() {}\n")?;
        let stop = Arc::new(AtomicBool::new(false));
        let start_noise = || {
            stop.store(false, Ordering::Release);
            let stop = Arc::clone(&stop);
            let noise = directory.join("λ-sibling");
            let (sender, ready) = mpsc::sync_channel(1);
            let actor = thread::spawn(move || -> io::Result<usize> {
                let mut writes = 0;
                while !stop.load(Ordering::Acquire) {
                    fs::write(&noise, writes.to_string())?;
                    writes += 1;
                    if writes == 1 {
                        sender.send(()).map_err(io::Error::other)?;
                    }
                    thread::sleep(Duration::from_millis(1));
                }
                Ok(writes)
            });
            (actor, ready)
        };
        let mut actor = None;
        let mut writes = 0;
        let mut watch = None;
        let operation = (|| -> Result<(), Box<dyn Error>> {
            if !later_noise {
                // Exercise noise before startup as well as after a quiet
                // native capture, without assuming callbacks overlap a fence.
                let (spawned, ready) = start_noise();
                actor = Some(spawned);
                ready.recv_timeout(Duration::from_secs(60))?;
            }
            watch = Some(
                command()
                    .arg("watch")
                    .arg(&root)
                    .args(["--poll-seconds", "1", "--max-cycles", "4"])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()?,
            );
            let child = watch
                .as_mut()
                .ok_or_else(|| io::Error::other("watch child missing"))?;
            rust_binding_require(
                await_source(child, &database, "src/ready.rs")?,
                "watch exited before its initial source publication",
            )?;
            writes += stop_noise(&stop, &mut actor)?;
            // Publication precedes the final fence. Quiesce the producer and
            // verify the owned child is idle before authoring the next edit.
            // A quiet startup must be native; noisy startup may already poll.
            let edited = during_watch_wait(child, later_noise.then_some(false), || {
                let (spawned, ready) = start_noise();
                actor = Some(spawned);
                ready.recv_timeout(Duration::from_secs(60))?;
                fs::write(&rules, "src/file0000.rs\n")?;
                fs::write(root.join("src/later.rs"), "pub fn later() {}\n")?;
                Ok(())
            })?;
            rust_binding_require(edited, "watch exited before its required later edits")?;
            rust_binding_require(
                await_source(child, &database, "src/later.rs")?,
                "watch exited before publishing its required later edits",
            )?;
            writes += stop_noise(&stop, &mut actor)?;
            // Native mode counts refreshes, including conservative rechecks;
            // polling also counts no-op samples. Drive any remaining cycles,
            // allowing the bounded command to finish before these extra edits.
            for ordinal in 0..2 {
                let path = format!("src/progress_{ordinal}.rs");
                let edited = during_watch_wait(child, None, || {
                    fs::write(
                        root.join(&path),
                        format!("pub fn progress_{ordinal}() {{}}\n"),
                    )?;
                    Ok(())
                })?;
                if !edited || !await_source(child, &database, &path)? {
                    break;
                }
            }
            let deadline = Instant::now() + Duration::from_secs(60);
            while child.try_wait()?.is_none() {
                if Instant::now() >= deadline {
                    return Err(io::Error::other(
                        "native policy flood prevented bounded watch completion",
                    )
                    .into());
                }
                thread::sleep(Duration::from_millis(10));
            }
            Ok(())
        })();
        let remaining_writes = stop_noise(&stop, &mut actor);
        let output = match watch {
            Some(mut child) => {
                if child.try_wait()?.is_none() {
                    child.kill()?;
                }
                Some(child.wait_with_output()?)
            }
            None => None,
        };
        if let Err(source) = operation {
            return Err(WatchFixtureCommandError {
                operation: if later_noise {
                    "continuous watch later policy flood"
                } else {
                    "continuous watch initial policy flood"
                },
                source,
                stdout: output.as_ref().map_or_else(String::new, |output| {
                    String::from_utf8_lossy(&output.stdout).into_owned()
                }),
                stderr: output.as_ref().map_or_else(String::new, |output| {
                    String::from_utf8_lossy(&output.stderr).into_owned()
                }),
            }
            .into());
        }
        let output = output.ok_or_else(|| io::Error::other("watch output missing"))?;
        writes += remaining_writes?;
        rust_binding_require(writes > 0, "policy flood actor produced no sibling writes")?;
        rust_binding_require(
            output.status.success(),
            &format!("watch failed: {}", String::from_utf8_lossy(&output.stderr)),
        )?;
        let report: Value = serde_json::from_slice(&output.stdout)?;
        require_json_usize(&report, &["cycles"], 4)?;
        match report["mode"].as_str() {
            Some("notify") => rust_binding_require(
                report["fallback_reason"].is_null(),
                "native watch unexpectedly reported a fallback",
            )?,
            Some("portable-polling") => {
                require_json_contains(&report, &["fallback_reason"], "bounded native refresh")?;
            }
            mode => return Err(io::Error::other(format!("unexpected watch mode {mode:?}")).into()),
        }
        let relations = Command::from_std(command())
            .args([
                "symbols",
                "relations",
                "--view",
                "detailed",
                "--file",
                "README.md",
                "--direction",
                "outbound",
                "--relation",
                "documents",
                "--limit",
                "10",
            ])
            .timeout(Duration::from_secs(60))
            .output()?;
        rust_binding_require(
            relations.status.success(),
            "post-flood document query failed",
        )?;
        let relations: Value = serde_json::from_slice(&relations.stdout)?;
        let rows = relations["symbol_relations"]["rows"]
            .as_array()
            .ok_or_else(|| io::Error::other("post-flood document rows missing"))?;
        let mut outcomes = rows
            .iter()
            .map(|row| {
                (
                    row["relation"]["resolution"]["status"]
                        .as_str()
                        .unwrap_or_default(),
                    row["document_unresolved_reason"]
                        .as_str()
                        .unwrap_or_default(),
                )
            })
            .collect::<Vec<_>>();
        outcomes.sort_unstable();
        rust_binding_equal(
            &outcomes,
            &vec![("resolved", ""), ("unresolved", "ignored")],
        )?;
        let store = AtlasStore::open_read_only(&database)?;
        rust_binding_equal(&store.project_instance_id()?, &identity)?;
        rust_binding_equal(
            &mcp_database_snapshot(&database)?.authored_purposes,
            &purposes,
        )?;
        rust_binding_equal(&store.authored_purpose_revision()?, &revision)?;
    }
    Ok(())
}

#[test]
fn source_root_replacement_preserves_cli_mcp_external_bindings() -> Result<(), Box<dyn Error>> {
    // Native platforms may split replacement notifications into several batches.
    // Retain the replacement margin, two closure phases and two external policy phases.
    const WATCH_CYCLE_BUDGET: usize = 12;
    // The large closure includes complete parser/graph publication in debug CI.
    // This fixture bound is not an indexing or warm-read performance SLO.
    const WATCH_PHASE_TIMEOUT: Duration = Duration::from_secs(60);

    /// Author the same project namespace on a different directory object.
    fn write_project(root: &Path, target: &str) -> Result<(), Box<dyn Error>> {
        rust_binding_project(root, "2024")?;
        write_source(root, target)
    }

    /// Edit only an existing descendant, leaving policy and directory entries unchanged.
    fn write_source(root: &Path, target: &str) -> Result<(), Box<dyn Error>> {
        fs::write(
            root.join(RUST_LIBRARY_PATH),
            format!("pub fn {target}() {{}}\npub fn caller() {{ {target}(); }}\n"),
        )?;
        Ok(())
    }

    /// Prepare complete source before the short supported directory replacement gap.
    fn replace_project(root: &Path, directory: &Path) -> Result<(), Box<dyn Error>> {
        let replacement = directory.join("replacement-root");
        write_project(&replacement, "replacement_target")?;
        fs::rename(root, directory.join("retired-root")).map_err(|source| {
            WatchFixtureIoError::new("source-root retirement failed", root, source)
        })?;
        fs::rename(replacement, root).map_err(|source| {
            WatchFixtureIoError::new("source-root replacement installation failed", root, source)
        })?;
        Ok(())
    }

    /// Observe durable publication without refreshing it from the test process.
    fn watch_symbol_is_published(database: &Path, name: &str) -> Result<bool, Box<dyn Error>> {
        Ok(AtlasStore::open_read_only(database)?
            .load_symbols(Some(RUST_LIBRARY_PATH), None, 10)?
            .iter()
            .any(|symbol| symbol.name == name))
    }

    /// Wait for a required logical phase while the native command remains alive.
    fn await_watch_symbol(
        child: &mut Child,
        database: &Path,
        name: &str,
    ) -> Result<(), Box<dyn Error>> {
        let deadline = Instant::now() + WATCH_PHASE_TIMEOUT;
        loop {
            if watch_symbol_is_published(database, name)? {
                return Ok(());
            }
            if let Some(status) = child.try_wait()? {
                return Err(
                    io::Error::other(format!("watch exited before {name}: {status}")).into(),
                );
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("watch missed {name}"),
                )
                .into());
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Observe a policy-only source addition through durable read-only state.
    fn await_watch_policy_source(
        child: &mut Child,
        database: &Path,
        path: &str,
    ) -> Result<(), Box<dyn Error>> {
        let deadline = Instant::now() + WATCH_PHASE_TIMEOUT;
        while AtlasStore::open_read_only(database)?
            .load_node_by_path(path)?
            .is_none()
        {
            if let Some(status) = child.try_wait()? {
                return Err(
                    io::Error::other(format!("watch exited before {path}: {status}")).into(),
                );
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("watch missed external policy source {path}"),
                )
                .into());
            }
            thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }

    /// Replace a natively movable namespace while retaining the selected input spelling.
    fn replace_policy(
        directory: &Path,
        git_config: &Path,
        rules: &Path,
    ) -> Result<(), Box<dyn Error>> {
        #[cfg(windows)]
        let replaced = git_config
            .parent()
            .ok_or_else(|| io::Error::other("policy config has no parent"))?
            .to_path_buf();
        #[cfg(not(windows))]
        let replaced = directory.join(EXTERNAL_POLICY_ANCESTOR_DIRECTORY);
        fs::rename(&replaced, directory.join(RETIRED_POLICY_DIRECTORY)).map_err(|source| {
            WatchFixtureIoError::new("live policy-directory retirement failed", &replaced, source)
        })?;
        fs::create_dir_all(
            git_config
                .parent()
                .ok_or_else(|| io::Error::other("policy config has no parent"))?,
        )
        .map_err(|source| {
            WatchFixtureIoError::new(
                "live policy-directory recreation failed",
                git_config,
                source,
            )
        })?;
        fs::write(git_config, format!("[core]\nexcludesFile = {rules:?}\n")).map_err(|source| {
            WatchFixtureIoError::new("live policy-config write failed", git_config, source)
        })?;
        fs::write(rules, "policy-followup.rs\n").map_err(|source| {
            WatchFixtureIoError::new("live policy-rule write failed", rules, source)
        })?;
        Ok(())
    }

    for surface in ["cli", "mcp"] {
        let temp = tempfile::tempdir()?;
        let directory = temp.path();
        let root = directory.join(UNICODE_SOURCE_ROOT_DIRECTORY);
        let database = directory.join(EXTERNAL_DATABASE_FILE_NAME);
        let config = directory.join(EXTERNAL_PROJECT_CONFIGURATION_FILE);
        let git_config = directory
            .join(EXTERNAL_POLICY_DIRECTORY)
            .join(EXTERNAL_GIT_CONFIGURATION_FILE);
        let rules = directory
            .join(EXTERNAL_POLICY_DIRECTORY)
            .join(EXTERNAL_POLICY_RULES_FILE);
        write_project(&root, "initial_target")?;
        fs::create_dir_all(directory.join(EXTERNAL_POLICY_DIRECTORY))?;
        fs::write(root.join("policy-target.rs"), "pub fn policy_target() {}\n")?;
        fs::write(
            root.join("policy-followup.rs"),
            "pub fn policy_followup() {}\n",
        )?;
        fs::write(&rules, "policy-target.rs\npolicy-followup.rs\n")?;
        if surface == "cli" {
            let mut expanded = String::from("pub fn initial_target() {}\n");
            for ordinal in 0..=projectatlas_core::graph::GraphLimits::MAX_ROWS {
                writeln!(&mut expanded, "pub fn closure_item_{ordinal}() {{}}")?;
            }
            fs::write(root.join(RUST_LIBRARY_PATH), expanded)?;
        }
        let root_text = root
            .to_str()
            .ok_or_else(|| io::Error::other("fixture root is not UTF-8"))?;
        fs::write(&config, format!("[project]\nroot = {root_text:?}\n"))?;
        fs::write(&git_config, format!("[core]\nexcludesFile = {rules:?}\n"))?;
        let git_config_text = git_config
            .to_str()
            .ok_or_else(|| io::Error::other("fixture config is not UTF-8"))?;
        let environment = [
            ("GIT_CONFIG_GLOBAL", Some(git_config_text)),
            ("GIT_CONFIG_SYSTEM", Some("")),
            ("GIT_CONFIG_NOSYSTEM", Some("1")),
            ("PROJECTATLAS_NO_TELEMETRY", Some("1")),
        ];
        let executable = mcp_contract_executable();
        let mut initialize = StdCommand::new(&executable);
        initialize
            .current_dir(&root)
            .arg("--config")
            .arg(&config)
            .arg("--db")
            .arg(&database)
            .arg("init");
        for (key, value) in environment {
            if let Some(value) = value {
                initialize.env(key, value);
            }
        }
        let initialized = initialize.output()?;
        if !initialized.status.success() {
            return Err(io::Error::other(format!(
                "external root init failed: stdout={} stderr={}",
                String::from_utf8_lossy(&initialized.stdout),
                String::from_utf8_lossy(&initialized.stderr)
            ))
            .into());
        }
        let (identity, purposes, revision) = {
            let store = AtlasStore::open_for_project(&database, &root)?;
            store.set_purpose(
                SRC_DIR_NAME,
                "Own the replacement source namespace",
                PurposeSource::Agent,
            )?;
            store.set_purpose(
                RUST_LIBRARY_PATH,
                "Retain authored responsibility through root replacement",
                PurposeSource::Agent,
            )?;
            (
                store.project_instance_id()?,
                approved_purposes(&store)?,
                store.authored_purpose_revision()?,
            )
        };
        rust_binding_equal(&purposes.len(), &2)?;

        if surface == "cli" {
            // A newly published sentinel proves that native coverage was installed,
            // rather than mistaking the earlier initializer's publication for readiness.
            let source = root.join(RUST_LIBRARY_PATH);
            let text = format!(
                "pub fn watcher_ready() {{}}\n{}",
                fs::read_to_string(&source)?
            );
            fs::write(source, text)?;
            let mut command = StdCommand::new(&executable);
            command
                .current_dir(directory)
                .args(["--format", "json"])
                .arg("--config")
                .arg(&config)
                .arg("--db")
                .arg(&database)
                .arg("watch")
                .arg(&root)
                .args(["--poll-seconds", "1", "--max-cycles"])
                .arg(WATCH_CYCLE_BUDGET.to_string())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            for (key, value) in environment {
                if let Some(value) = value {
                    command.env(key, value);
                }
            }
            let mut child = command.spawn()?;
            let operation = (|| -> Result<(), Box<dyn Error>> {
                await_watch_symbol(&mut child, &database, "watcher_ready")?;
                replace_policy(directory, &git_config, &rules)?;
                await_watch_policy_source(&mut child, &database, "policy-target.rs")?;
                fs::write(&rules, "")?;
                await_watch_policy_source(&mut child, &database, "policy-followup.rs")?;
                // One ordinary file event can exceed incremental graph limits even
                // though native queue overflow never occurred. Recover through the
                // same controlled production owner, then shrink the persisted closure.
                let mut expanded = String::from("pub fn closure_target() {}\n");
                for ordinal in 0..=projectatlas_core::graph::GraphLimits::MAX_ROWS {
                    writeln!(&mut expanded, "pub fn closure_item_{ordinal}() {{}}")?;
                }
                fs::write(root.join(RUST_LIBRARY_PATH), expanded)?;
                await_watch_symbol(&mut child, &database, "closure_target")?;
                write_source(&root, "compact_target")?;
                await_watch_symbol(&mut child, &database, "compact_target")?;
                replace_project(&root, directory)?;
                await_watch_symbol(&mut child, &database, "replacement_target")?;
                write_source(&root, "edited_target")?;
                await_watch_symbol(&mut child, &database, "edited_target")?;
                // Logical phases do not correspond one-to-one to native batches.
                // After proving the child edit, finish the bounded command with
                // distinct sequential edits. Wait for each publication before
                // writing another, so native debounce cannot coalesce the drain.
                for ordinal in 0..WATCH_CYCLE_BUDGET {
                    if child.try_wait()?.is_some() {
                        break;
                    }
                    let sentinel = format!("watcher_finished_{ordinal}");
                    let source = root.join(RUST_LIBRARY_PATH);
                    let mut text = fs::read_to_string(&source)?;
                    writeln!(&mut text, "pub fn {sentinel}() {{}}")?;
                    fs::write(source, text)?;
                    let deadline = Instant::now() + MCP_CONTRACT_RESPONSE_TIMEOUT;
                    while child.try_wait()?.is_none()
                        && !watch_symbol_is_published(&database, &sentinel)?
                    {
                        if Instant::now() >= deadline {
                            return Err(io::Error::new(
                                io::ErrorKind::TimedOut,
                                "watch did not complete its replacement refreshes",
                            )
                            .into());
                        }
                        thread::sleep(Duration::from_millis(20));
                    }
                }
                rust_binding_require(
                    child.try_wait()?.is_some(),
                    "native watch exceeded its bounded completion drain",
                )?;
                Ok(())
            })();
            // Kill only on failure; successful native completion produces its
            // public mode report, which excludes a polling-fallback false pass.
            if operation.is_err() {
                let _stopped = child.kill();
            }
            let output = child.wait_with_output()?;
            if let Err(error) = operation {
                return Err(WatchFixtureCommandError {
                    operation: "CLI replacement failed",
                    source: error,
                    stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                    stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
                }
                .into());
            }
            rust_binding_require(output.status.success(), "watch refreshes failed")?;
            let report: Value = serde_json::from_slice(&output.stdout)?;
            rust_binding_equal(&report.pointer("/mode"), &Some(&json!("notify")))?;
            rust_binding_equal(
                &report.pointer("/cycles"),
                &Some(&json!(WATCH_CYCLE_BUDGET)),
            )?;
        } else {
            let (mut session, _) = McpContractSession::spawn_configured(
                &executable,
                directory,
                &database,
                Some(&config),
                &environment,
            )?;
            let operation = (|| -> Result<(), Box<dyn Error>> {
                // Use the server's explicit DB/config binding. Per-call
                // project_path intentionally selects that root's conventional DB.
                let arguments = json!({"view": "detailed", "file": RUST_LIBRARY_PATH, "symbol": "caller", "relation": "calls", "limit": 10});
                let refresh = json!({"path": root});
                let targets = |session: &mut McpContractSession| -> Result<BTreeSet<(String, String)>, Box<dyn Error>> {
                    let value: Value = toon_format::decode_default(&session.call_tool("atlas_symbol_relations", &arguments)?)?;
                    let rows = value.pointer("/symbol_relations/rows").and_then(Value::as_array).ok_or_else(|| io::Error::other(format!("missing replacement call rows: {value}")))?;
                    Ok(rust_binding_targets(rows))
                };
                for _ in 0..2 {
                    rust_binding_equal(
                        &targets(&mut session)?,
                        &BTreeSet::from([(
                            RUST_LIBRARY_PATH.to_string(),
                            "initial_target".to_string(),
                        )]),
                    )?;
                }
                replace_policy(directory, &git_config, &rules)?;
                for path in ["policy-target.rs", "policy-followup.rs"] {
                    if path == "policy-followup.rs" {
                        fs::write(&rules, "")?;
                    }
                    let before = AtlasStore::open_read_only(&database)?.index_publication()?;
                    let summary_arguments = json!({"file": path, "limit": 10});
                    let mut admitted = session.call_tool_with_refresh_recovery(
                        "atlas_file_summary",
                        &summary_arguments,
                    )?;
                    if admitted.pointer("/error/kind").and_then(Value::as_str)
                        == Some("refresh_required")
                    {
                        // Exact fallback may require the explicit refresh owner;
                        // ordinary observed source refresh can already be current.
                        rust_binding_equal(
                            &AtlasStore::open_read_only(&database)?.index_publication()?,
                            &before,
                        )?;
                        session.call_tool("atlas_watch_once", &refresh)?;
                        admitted = toon_format::decode_default(
                            &session.call_tool("atlas_file_summary", &summary_arguments)?,
                        )?;
                    }
                    require_json_string(&admitted, &["file_summary", "file_path"], path)?;
                }
                replace_project(&root, directory)?;
                session.call_tool("atlas_watch_once", &refresh)?;
                for _ in 0..2 {
                    rust_binding_equal(
                        &targets(&mut session)?,
                        &BTreeSet::from([(
                            RUST_LIBRARY_PATH.to_string(),
                            "replacement_target".to_string(),
                        )]),
                    )?;
                }
                write_source(&root, "edited_target")?;
                let expected =
                    BTreeSet::from([(RUST_LIBRARY_PATH.to_string(), "edited_target".to_string())]);
                let deadline = Instant::now() + MCP_CONTRACT_RESPONSE_TIMEOUT;
                loop {
                    if targets(&mut session)? == expected {
                        break;
                    }
                    if Instant::now() >= deadline {
                        return Err(io::Error::new(
                            io::ErrorKind::TimedOut,
                            "MCP replacement child edit was not observed",
                        )
                        .into());
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                Ok(())
            })();
            complete_mcp_test_after_shutdown(operation, || session.shutdown())?;
        }
        let store = AtlasStore::open_for_project(&database, &root)?;
        rust_binding_equal(&store.project_instance_id()?, &identity)?;
        rust_binding_equal(&approved_purposes(&store)?, &purposes)?;
        rust_binding_equal(&store.authored_purpose_revision()?, &revision)?;
        rust_binding_require(
            !root.join(ATLAS_DIR_NAME).join("projectatlas.db").exists(),
            "replacement created an implicit database instead of retaining the explicit binding",
        )?;
    }
    Ok(())
}

#[test]
fn external_policy_ancestor_restart_preserves_cli_mcp_observation() -> Result<(), Box<dyn Error>> {
    const CYCLES: usize = 8;

    fn await_watch(
        child: &mut Child,
        database: &Path,
        label: &str,
        mut observed: impl FnMut(&AtlasStore) -> Result<bool, Box<dyn Error>>,
    ) -> Result<(), Box<dyn Error>> {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if observed(&AtlasStore::open_read_only(database)?)? {
                return Ok(());
            }
            if child.try_wait()?.is_some() || Instant::now() >= deadline {
                return Err(io::Error::other(format!(
                    "restarted native watch did not observe {label}"
                ))
                .into());
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn source_target(
        session: &mut McpContractSession,
    ) -> Result<BTreeSet<(String, String)>, Box<dyn Error>> {
        let arguments = json!({"view":"detailed", "file":RUST_LIBRARY_PATH, "symbol":"caller", "relation":"calls", "limit":10});
        let value: Value =
            toon_format::decode_default(&session.call_tool("atlas_symbol_relations", &arguments)?)?;
        let rows = value
            .pointer("/symbol_relations/rows")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                io::Error::other(format!("restarted MCP source rows missing: {value}"))
            })?;
        Ok(rust_binding_targets(rows))
    }

    fn policy_outcome(
        session: &mut McpContractSession,
        root: &Path,
        database: &Path,
    ) -> Result<String, Box<dyn Error>> {
        let arguments =
            json!({"view":"detailed", "file":"README.md", "relation":"documents", "limit":10});
        let before = AtlasStore::open_read_only(database)?.index_publication()?;
        let mut value =
            session.call_tool_with_refresh_recovery("atlas_symbol_relations", &arguments)?;
        if value.pointer("/error/kind").and_then(Value::as_str) == Some("refresh_required") {
            rust_binding_equal(
                &AtlasStore::open_read_only(database)?.index_publication()?,
                &before,
            )?;
            session.call_tool("atlas_watch_once", &json!({"path":root}))?;
            value = toon_format::decode_default(
                &session.call_tool("atlas_symbol_relations", &arguments)?,
            )?;
        }
        let rows = value
            .pointer("/symbol_relations/rows")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                io::Error::other(format!("restarted MCP policy rows missing: {value}"))
            })?;
        rust_binding_equal(&rows.len(), &1)?;
        let row = &rows[0];
        if row
            .pointer("/relation/resolution/status")
            .and_then(Value::as_str)
            == Some("resolved")
        {
            Ok("resolved".to_string())
        } else {
            row.get("document_unresolved_reason")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| io::Error::other(format!("policy outcome missing: {row}")).into())
        }
    }

    for surface in ["cli", "mcp"] {
        let temp = tempfile::tempdir()?;
        let directory = temp.path().canonicalize()?;
        let root = directory.join(UNICODE_SOURCE_ROOT_DIRECTORY);
        rust_binding_project(&root, "2024")?;
        fs::write(
            root.join(RUST_LIBRARY_PATH),
            "pub fn initial_target() {}\npub fn caller() { initial_target(); }\n",
        )?;
        fs::write(
            root.join(OBSERVED_SOURCE_PATH),
            "pub fn policy_target() {}\n",
        )?;
        fs::write(root.join("README.md"), "# Restart\n[target](source.rs)\n")?;
        let database = directory.join(EXTERNAL_DATABASE_FILE_NAME);
        let config = directory.join(EXTERNAL_PROJECT_CONFIGURATION_FILE);
        let git_config = directory
            .join(EXTERNAL_POLICY_DIRECTORY)
            .join(EXTERNAL_GIT_CONFIGURATION_FILE);
        let rules = directory
            .join(EXTERNAL_POLICY_DIRECTORY)
            .join(EXTERNAL_POLICY_RULES_FILE);
        fs::create_dir_all(directory.join(EXTERNAL_POLICY_DIRECTORY))?;
        fs::write(&config, format!("[project]\nroot = {root:?}\n"))?;
        fs::write(&git_config, format!("[core]\nexcludesFile = {rules:?}\n"))?;
        fs::write(&rules, format!("{OBSERVED_SOURCE_PATH}\n"))?;
        let git_config_text = git_config
            .to_str()
            .ok_or_else(|| io::Error::other("policy config is not UTF-8"))?;
        let environment = [
            ("GIT_CONFIG_GLOBAL", Some("/dev/null")),
            ("GIT_CONFIG_SYSTEM", Some(git_config_text)),
            ("GIT_CONFIG_NOSYSTEM", Some("0")),
            ("PROJECTATLAS_NO_TELEMETRY", Some("1")),
        ];
        let executable = mcp_contract_executable();
        let command = || {
            let mut command = StdCommand::new(&executable);
            command
                .current_dir(&root)
                .args(["--format", "json", "--config"])
                .arg(&config)
                .arg("--db")
                .arg(&database);
            for (key, value) in environment {
                if let Some(value) = value {
                    command.env(key, value);
                }
            }
            command
        };
        Command::from_std(command())
            .arg("init")
            .timeout(Duration::from_secs(60))
            .assert()
            .success();
        {
            let store = AtlasStore::open_for_project(&database, &root)?;
            store.set_purpose(
                "README.md",
                "Retain restart guide responsibility",
                PurposeSource::Agent,
            )?;
            store.set_purpose(
                RUST_LIBRARY_PATH,
                "Retain restart source responsibility",
                PurposeSource::Agent,
            )?;
            rust_binding_require(
                store.load_node_by_path(OBSERVED_SOURCE_PATH)?.is_none(),
                "initial external rule did not exclude source",
            )?;
        }
        let before = mcp_database_snapshot(&database)?;

        // Fully stop and reap the observer before moving an ancestor above its
        // watched directory. Windows need not permit that move while it is live.
        if surface == "cli" {
            let output = Command::from_std(command())
                .args(["watch", "--max-cycles", "1"])
                .timeout(Duration::from_secs(60))
                .output()?;
            rust_binding_require(
                output.status.success(),
                "initial native CLI observer did not stop",
            )?;
            let report: Value = serde_json::from_slice(&output.stdout)?;
            require_json_string(&report, &["mode"], "notify")?;
        } else {
            let (mut session, _) = McpContractSession::spawn_configured(
                &executable,
                &directory,
                &database,
                Some(&config),
                &environment,
            )?;
            let operation = (|| -> Result<(), Box<dyn Error>> {
                for _ in 0..2 {
                    rust_binding_equal(
                        &policy_outcome(&mut session, &root, &database)?,
                        &"ignored".to_string(),
                    )?;
                }
                Ok(())
            })();
            complete_mcp_test_after_shutdown(operation, || session.shutdown())?;
        }
        let higher = directory.join(EXTERNAL_POLICY_ANCESTOR_DIRECTORY);
        fs::rename(&higher, directory.join(RETIRED_POLICY_DIRECTORY)).map_err(|source| {
            WatchFixtureIoError::new("stopped policy-ancestor retirement failed", &higher, source)
        })?;
        fs::create_dir_all(directory.join(EXTERNAL_POLICY_DIRECTORY)).map_err(|source| {
            WatchFixtureIoError::new("stopped policy-ancestor recreation failed", &higher, source)
        })?;
        fs::write(&git_config, format!("[core]\nexcludesFile = {rules:?}\n")).map_err(
            |source| {
                WatchFixtureIoError::new("stopped policy-config write failed", &git_config, source)
            },
        )?;
        fs::write(&rules, "").map_err(|source| {
            WatchFixtureIoError::new("stopped policy-rule write failed", &rules, source)
        })?;

        if surface == "cli" {
            let mut child = command()
                .args(["watch", "--poll-seconds", "1", "--max-cycles"])
                .arg(CYCLES.to_string())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()?;
            let operation = (|| -> Result<(), Box<dyn Error>> {
                await_watch(&mut child, &database, "fresh policy discovery", |store| {
                    Ok(store.load_node_by_path(OBSERVED_SOURCE_PATH)?.is_some())
                })?;
                fs::write(&rules, format!("{OBSERVED_SOURCE_PATH}\n"))?;
                await_watch(&mut child, &database, "later policy edit", |store| {
                    Ok(store.load_node_by_path(OBSERVED_SOURCE_PATH)?.is_none())
                })?;
                fs::write(
                    root.join(RUST_LIBRARY_PATH),
                    "pub fn edited_target() {}\npub fn caller() { edited_target(); }\n",
                )?;
                await_watch(&mut child, &database, "later source edit", |store| {
                    Ok(store
                        .load_symbols(Some(RUST_LIBRARY_PATH), None, 10)?
                        .iter()
                        .any(|symbol| symbol.name == "edited_target"))
                })?;
                for ordinal in 0..CYCLES {
                    if child.try_wait()?.is_some() {
                        break;
                    }
                    let name = format!("restart_finished_{ordinal}");
                    fs::write(
                        root.join(RUST_LIBRARY_PATH),
                        format!("pub fn {name}() {{}}\n"),
                    )?;
                    let deadline = Instant::now() + Duration::from_secs(60);
                    while child.try_wait()?.is_none()
                        && !AtlasStore::open_read_only(&database)?
                            .load_symbols(Some(RUST_LIBRARY_PATH), None, 10)?
                            .iter()
                            .any(|symbol| symbol.name == name)
                    {
                        if Instant::now() >= deadline {
                            return Err(io::Error::other(
                                "restarted CLI did not finish its bounded cycles",
                            )
                            .into());
                        }
                        thread::sleep(Duration::from_millis(20));
                    }
                }
                rust_binding_require(
                    child.try_wait()?.is_some(),
                    "restarted CLI exceeded its cycle drain",
                )?;
                Ok(())
            })();
            if operation.is_err() {
                let _stopped = child.kill();
            }
            let output = child.wait_with_output()?;
            if let Err(error) = operation {
                return Err(WatchFixtureCommandError {
                    operation: "CLI restart failed",
                    source: error,
                    stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                    stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
                }
                .into());
            }
            rust_binding_require(output.status.success(), "restarted native CLI failed")?;
            let report: Value = serde_json::from_slice(&output.stdout)?;
            require_json_string(&report, &["mode"], "notify")?;
            require_json_usize(&report, &["cycles"], CYCLES)?;
        } else {
            let (mut session, _) = McpContractSession::spawn_configured(
                &executable,
                &directory,
                &database,
                Some(&config),
                &environment,
            )?;
            let operation = (|| -> Result<(), Box<dyn Error>> {
                session.call_tool("atlas_watch_once", &json!({"path":root}))?;
                for _ in 0..2 {
                    rust_binding_equal(
                        &policy_outcome(&mut session, &root, &database)?,
                        &"resolved".to_string(),
                    )?;
                }
                fs::write(&rules, format!("{OBSERVED_SOURCE_PATH}\n"))?;
                let deadline = Instant::now() + Duration::from_secs(60);
                while policy_outcome(&mut session, &root, &database)? != "ignored" {
                    if Instant::now() >= deadline {
                        return Err(
                            io::Error::other("restarted MCP missed later policy edit").into()
                        );
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                fs::write(
                    root.join(RUST_LIBRARY_PATH),
                    "pub fn edited_target() {}\npub fn caller() { edited_target(); }\n",
                )?;
                let expected =
                    BTreeSet::from([(RUST_LIBRARY_PATH.to_string(), "edited_target".to_string())]);
                let deadline = Instant::now() + Duration::from_secs(60);
                while source_target(&mut session)? != expected {
                    if Instant::now() >= deadline {
                        return Err(
                            io::Error::other("restarted MCP missed later source edit").into()
                        );
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                Ok(())
            })();
            complete_mcp_test_after_shutdown(operation, || session.shutdown())?;
        }
        let after = mcp_database_snapshot(&database)?;
        rust_binding_equal(&after.project_instance_id, &before.project_instance_id)?;
        rust_binding_equal(&after.authored_purposes, &before.authored_purposes)?;
        rust_binding_equal(&after.purpose_revision, &before.purpose_revision)?;
        rust_binding_require(
            !root.join(ATLAS_DIR_NAME).join("projectatlas.db").exists(),
            "restart created an implicit database",
        )?;
    }
    Ok(())
}

/// Add operation context while retaining the original native fixture I/O error.
#[derive(Debug, thiserror::Error)]
#[error("{operation} at {path:?}: {source}")]
struct WatchFixtureIoError {
    operation: &'static str,
    path: PathBuf,
    #[source]
    source: io::Error,
}

impl WatchFixtureIoError {
    fn new(operation: &'static str, path: &Path, source: io::Error) -> Self {
        Self {
            operation,
            path: path.to_path_buf(),
            source,
        }
    }
}

/// Retain child diagnostics without replacing the original fixture error chain.
#[derive(Debug, thiserror::Error)]
#[error("{operation}: {source}; stdout={stdout} stderr={stderr}")]
struct WatchFixtureCommandError {
    operation: &'static str,
    #[source]
    source: Box<dyn Error>,
    stdout: String,
    stderr: String,
}

/// Conventional library path shared by the Rust navigation fixtures.
const RUST_LIBRARY_PATH: &str = "src/lib.rs";
/// Explicit Git configuration used by the external-policy fixtures.
const EXTERNAL_GIT_CONFIGURATION_FILE: &str = "selected.gitconfig";
/// Selected policy namespace beneath the higher ordinary replacement ancestor.
const EXTERNAL_POLICY_DIRECTORY: &str = "policy/current/nested";
/// Higher policy ancestor moved only where native handles permit it or after shutdown.
const EXTERNAL_POLICY_ANCESTOR_DIRECTORY: &str = "policy/current";
/// Retired policy namespace kept separate from its replacement.
const RETIRED_POLICY_DIRECTORY: &str = "retired-policy";
/// Worker module used by the Rust binding fixtures.
const RUST_BINDING_WORKER_PATH: &str = "src/worker.rs";
/// Source declaration behind Rust forwarding aliases.
const RUST_BINDING_TARGET_PATH: &str = "src/target.rs";
/// Intermediate Rust forwarding module edited to repair a cycle.
const RUST_FORWARDING_MODULE_PATH: &str = "src/b.rs";
/// Added automatic Cargo test target used to prove membership invalidation.
const RUST_ADDED_TEST_TARGET_PATH: &str = "tests/two.rs";

/// Run the real command without telemetry and retain its public JSON response.
fn rust_binding_atlas(root: &Path, args: &[&str]) -> Result<Value, Box<dyn Error>> {
    let output = Command::new(mcp_contract_executable())
        .current_dir(root)
        .env("PROJECTATLAS_NO_TELEMETRY", "1")
        .args(["--format", "json"])
        .args(args)
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    Ok(serde_json::from_slice(&output)?)
}

/// Create only the fixture's project-owned configuration and authored source root.
fn rust_binding_project(root: &Path, edition: &str) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(root.join(SRC_DIR_NAME))?;
    fs::write(root.join(".gitignore"), ".projectatlas/\n")?;
    fs::write(
        root.join("Cargo.toml"),
        format!("[package]\nname='binding-proof'\nversion='0.1.0'\nedition='{edition}'\n"),
    )?;
    Ok(())
}

/// Read bounded call outcomes for one exact source declaration.
fn rust_binding_calls(root: &Path, file: &str, symbol: &str) -> Result<Vec<Value>, Box<dyn Error>> {
    let response = rust_binding_atlas(
        root,
        &[
            "symbols",
            "relations",
            "--view",
            "detailed",
            "--file",
            file,
            "--symbol",
            symbol,
            "--relation",
            "calls",
            "--limit",
            "30",
        ],
    )?;
    Ok(response
        .pointer("/symbol_relations/rows")
        .and_then(Value::as_array)
        .ok_or_else(|| io::Error::other("call rows missing"))?
        .clone())
}

/// Exact canonical target files and names, independent from result ordering.
fn rust_binding_targets(rows: &[Value]) -> BTreeSet<(String, String)> {
    rows.iter()
        .filter_map(|row| {
            let symbol = row.pointer("/target/entity/selector/symbol")?;
            Some((
                symbol.get("file")?.as_str()?.to_string(),
                symbol.get("name")?.as_str()?.to_string(),
            ))
        })
        .collect()
}

/// Preserve the honest unresolved state rather than accepting an empty result.
fn rust_binding_unresolved(rows: &[Value]) {
    assert!(!rows.is_empty());
    assert!(
        rows.iter().all(|row| row
            .pointer("/relation/resolution/status")
            .and_then(Value::as_str)
            == Some("unresolved")),
        "{rows:?}"
    );
}

/// Report exact actual and expected values through the test's fallible boundary.
fn rust_binding_equal<T: std::fmt::Debug + PartialEq>(
    actual: &T,
    expected: &T,
) -> Result<(), Box<dyn Error>> {
    if actual == expected {
        Ok(())
    } else {
        Err(io::Error::other(format!("expected {expected:?}, observed {actual:?}")).into())
    }
}

/// Keep fallible test functions free of panicking assertions.
fn rust_binding_require(condition: bool, detail: &str) -> Result<(), Box<dyn Error>> {
    if condition {
        Ok(())
    } else {
        Err(io::Error::other(detail.to_string()).into())
    }
}

/// Compare persisted aliased callers and canonical summaries through the installed MCP runtime.
fn assert_rust_binding_mcp_callers(root: &Path, library: &str) -> Result<(), Box<dyn Error>> {
    let database = root.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let before = mcp_database_snapshot(&database)?;
    let mut session = McpContractSession::spawn(&mcp_contract_executable(), root, &database)?;
    let result = (|| -> Result<(), Box<dyn Error>> {
        for (caller, expected) in [
            (
                "root_calls",
                BTreeSet::from([
                    (library.to_string(), "run".to_string()),
                    (library.to_string(), "private_run".to_string()),
                ]),
            ),
            (
                "forwarded",
                BTreeSet::from([("src/target.rs".to_string(), "work".to_string())]),
            ),
            ("shadow", BTreeSet::new()),
        ] {
            let text = session.call_tool(
                "atlas_symbol_relations",
                &json!({
                    "project_path": root,
                    "view": "detailed",
                    "file": "src/worker.rs",
                    "symbol": caller,
                    "relation": "calls",
                    "limit": 30
                }),
            )?;
            let response: Value = toon_format::decode_default(&text)?;
            let rows = response
                .pointer("/symbol_relations/rows")
                .and_then(Value::as_array)
                .ok_or_else(|| io::Error::other("MCP imported caller rows missing"))?;
            rust_binding_require(!rows.is_empty(), "MCP lost raw caller evidence")?;
            rust_binding_equal(&rust_binding_targets(rows), &expected)?;
            if caller == "shadow" {
                rust_binding_unresolved(rows);
            }
        }
        for (file, function, expected, excluded) in [
            (
                library,
                "run",
                "src/worker.rs::root_calls",
                "src/worker.rs::shadow",
            ),
            (
                "src/target.rs",
                "work",
                "src/worker.rs::forwarded",
                "src/worker.rs::shadow",
            ),
        ] {
            let text = session.call_tool(
                "atlas_file_summary",
                &json!({"project_path": root, "file": file}),
            )?;
            let response: Value = toon_format::decode_default(&text)?;
            let functions = response
                .pointer("/file_summary/functions")
                .and_then(Value::as_array)
                .ok_or_else(|| io::Error::other("MCP canonical summary functions missing"))?;
            let function = functions
                .iter()
                .find(|item| item["name"] == function)
                .ok_or_else(|| io::Error::other("MCP canonical target function missing"))?;
            let callers = function["called_by"]
                .as_array()
                .ok_or_else(|| io::Error::other("MCP canonical target callers missing"))?;
            rust_binding_require(
                callers.iter().any(|caller| caller == expected),
                "MCP omitted imported caller",
            )?;
            rust_binding_require(
                !callers.iter().any(|caller| caller == excluded),
                "MCP admitted shadowed caller",
            )?;
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || session.shutdown())?;
    rust_binding_equal(&mcp_database_snapshot(&database)?, &before)
}
/// Exercise shared root invalidation through both adapters and real publication.
fn exercise_cargo_root_cohort_lifecycle() -> Result<(), Box<dyn Error>> {
    const DISABLED_PACKAGE: &str = "disabled";
    const DISABLED_HELPER: &str = "disabled/src/bin/helper.rs";
    const LIBRARY_HELPER: &str = "src/helper.rs";
    const CUSTOM_ROOT: &str = "app/target1.rs";
    const RENAMED_ROOT: &str = "app/renamed.rs";
    const MOVED_ROOT: &str = "elsewhere/moved.rs";

    let temp = tempfile::tempdir()?;
    let root = temp.path();
    rust_binding_project(root, "2024")?;
    let root_source =
        "use crate::run as launch;\nfn run(){}\nfn caller(){launch();}\nfn main(){}\n";
    let mut manifest = fs::read_to_string(root.join("Cargo.toml"))?;
    let mut root_files = Vec::new();
    for directory in ["src/bin", "examples", "tests", "benches"] {
        fs::create_dir_all(root.join(directory))?;
        for index in 0..32 {
            let file = format!("{directory}/target{index}.rs");
            fs::write(root.join(&file), root_source)?;
            root_files.push(file);
        }
    }
    fs::create_dir_all(root.join("app"))?;
    for index in 0..32 {
        let file = format!("app/target{index}.rs");
        std::fmt::Write::write_fmt(
            &mut manifest,
            format_args!("[[bin]]\nname='custom{index}'\npath='{file}'\n"),
        )?;
        fs::write(root.join(&file), root_source)?;
        root_files.push(file);
    }
    for (index, file) in [
        "one.rs",
        "two.rs",
        "single/entry.rs",
        "nested/left/main.rs",
        "nested/right/main.rs",
    ]
    .into_iter()
    .enumerate()
    {
        if let Some(parent) = root.join(file).parent() {
            fs::create_dir_all(parent)?;
        }
        std::fmt::Write::write_fmt(
            &mut manifest,
            format_args!("[[bin]]\nname='control{index}'\npath='{file}'\n"),
        )?;
        fs::write(root.join(file), root_source)?;
        root_files.push(file.to_string());
    }
    fs::write(root.join("Cargo.toml"), &manifest)?;
    let disabled_manifest = "[package]\nname='disabled-proof'\nversion='0.1.0'\nedition='2024'\nautobins=false\nautoexamples=false\nautotests=false\nautobenches=false\n";
    let mut disabled_manifest = disabled_manifest.to_string();
    for directory in ["src/bin", "examples", "tests", "benches"] {
        fs::create_dir_all(root.join(DISABLED_PACKAGE).join(directory))?;
        for name in ["a", "b"] {
            let file = format!("{directory}/{name}.rs");
            std::fmt::Write::write_fmt(
                &mut disabled_manifest,
                format_args!(
                    "[[bin]]\nname='disabled_{}_{}'\npath='{file}'\n",
                    directory.replace('/', "_"),
                    name
                ),
            )?;
            fs::write(root.join(DISABLED_PACKAGE).join(file), root_source)?;
        }
    }
    fs::write(root.join("disabled/Cargo.toml"), disabled_manifest)?;
    fs::write(root.join(DISABLED_HELPER), "fn helper(){}")?;
    fs::write(
        root.join("src/lib.rs"),
        "mod helper; fn run(){} fn caller(){run();}",
    )?;
    let helper_source = "use crate::run as launch; fn caller(){launch();}";
    fs::write(root.join(LIBRARY_HELPER), helper_source)?;
    fs::write(root.join("app/shared.rs"), helper_source)?;
    fs::write(
        root.join("app/target0.rs"),
        format!("mod shared;\n{root_source}"),
    )?;
    rust_binding_atlas(root, &["init"])?;
    rust_binding_atlas(
        root,
        &[
            "purpose",
            "set",
            "app/shared.rs",
            "Retain root cohort caller evidence.",
        ],
    )?;
    let database = root.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let identity = AtlasStore::open_read_only(&database)?.project_instance_id()?;
    let purpose = || -> Result<(String, String, String, Option<String>), Box<dyn Error>> {
        let connection = Connection::open_with_flags(&database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Ok(connection.query_row("SELECT p.purpose,p.status,p.source,p.updated_by FROM purposes p JOIN nodes n ON n.id=p.node_id WHERE n.path='app/shared.rs'", [], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?)))?)
    };
    let authored = purpose()?;
    let mut session = McpContractSession::spawn(&mcp_contract_executable(), root, &database)?;
    let result = (|| -> Result<(), Box<dyn Error>> {
        for step in 0..11 {
            match step {
                1 | 3 => fs::write(
                    root.join(CUSTOM_ROOT),
                    format!("mod shared;\n{root_source}"),
                )?,
                2 => fs::remove_file(root.join(CUSTOM_ROOT))?,
                4 => fs::rename(root.join(CUSTOM_ROOT), root.join(RENAMED_ROOT))?,
                5 => fs::write(
                    root.join("Cargo.toml"),
                    manifest.replace("path='app/target1.rs'", "path='app/renamed.rs'"),
                )?,
                6 => {
                    fs::create_dir_all(root.join("elsewhere"))?;
                    fs::rename(root.join(RENAMED_ROOT), root.join(MOVED_ROOT))?;
                }
                7 => fs::write(
                    root.join("Cargo.toml"),
                    manifest.replace("path='app/target1.rs'", "path='elsewhere/moved.rs'"),
                )?,
                8 => fs::write(
                    root.join(LIBRARY_HELPER),
                    format!("{helper_source}\n// independent helper edit\n"),
                )?,
                9 => {
                    fs::remove_file(root.join(MOVED_ROOT))?;
                    fs::write(root.join(CUSTOM_ROOT), root_source)?;
                    fs::write(root.join(LIBRARY_HELPER), helper_source)?;
                    fs::write(root.join("Cargo.toml"), &manifest)?;
                }
                10 => fs::write(
                    root.join(DISABLED_HELPER),
                    "fn helper(){} // helper-only edit\n",
                )?,
                _ => {}
            }
            let refreshed = rust_binding_atlas(root, &["watch", "--once"])?;
            if step == 1 {
                let parsed = refreshed["last_symbols"]["parsed"]
                    .as_u64()
                    .ok_or_else(|| io::Error::other("cohort refresh counter missing"))?;
                rust_binding_require(
                    parsed <= 45,
                    &format!(
                        "custom-root edit recovered unrelated target directories: {parsed} parsed"
                    ),
                )?;
            }
            if step == 10 {
                let parsed = refreshed["last_symbols"]["parsed"]
                    .as_u64()
                    .ok_or_else(|| io::Error::other("helper refresh counter missing"))?;
                rust_binding_require(
                    parsed <= 2,
                    &format!("disabled helper edit refreshed unrelated roots: {parsed} parsed"),
                )?;
            }
            let connection =
                Connection::open_with_flags(&database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            let dependencies: i64 = connection.query_row(
                "SELECT count(*) FROM graph_relation_dependencies",
                [],
                |row| row.get(0),
            )?;
            rust_binding_require(
                dependencies >= 0 && dependencies <= i64::try_from(root_files.len())? * 24,
                &format!("unrelated root fan-out at step {step}: {dependencies} dependency rows"),
            )?;
            let helper_cohorts: i64 = connection.query_row(
                "SELECT count(*) FROM graph_entity_exports e JOIN graph_entities entity ON entity.project_instance_id=e.project_instance_id AND entity.entity_key=e.entity_key JOIN graph_resolution_keys key ON key.project_instance_id=e.project_instance_id AND key.resolution_domain=e.resolution_domain AND key.key_digest=e.key_digest WHERE entity.canonical_identity LIKE '%src/helper.rs%' AND key.canonical_identity LIKE '%Cargo.toml%|3:app'", [], |row| row.get(0))?;
            rust_binding_equal(&helper_cohorts, &0)?;
            let disabled_intersection: i64 = connection.query_row(
                "SELECT count(*) FROM graph_entity_exports producer JOIN graph_relation_dependencies consumer ON consumer.project_instance_id=producer.project_instance_id AND consumer.resolution_domain=producer.resolution_domain AND consumer.key_digest=producer.key_digest WHERE producer.owner_path='disabled/src/bin/helper.rs' AND consumer.owner_path='disabled/src/bin/a.rs'", [], |row| row.get(0))?;
            rust_binding_equal(&disabled_intersection, &0)?;
            drop(connection);
            let mut selected = vec![
                ("src/bin/target0.rs", "src/bin/target0.rs"),
                ("examples/target0.rs", "examples/target0.rs"),
                ("tests/target0.rs", "tests/target0.rs"),
                ("benches/target0.rs", "benches/target0.rs"),
                ("app/target0.rs", "app/target0.rs"),
                ("one.rs", "one.rs"),
                ("single/entry.rs", "single/entry.rs"),
                ("nested/left/main.rs", "nested/left/main.rs"),
                (LIBRARY_HELPER, "src/lib.rs"),
                ("disabled/src/bin/a.rs", "disabled/src/bin/a.rs"),
                ("disabled/examples/a.rs", "disabled/examples/a.rs"),
                ("disabled/tests/a.rs", "disabled/tests/a.rs"),
                ("disabled/benches/a.rs", "disabled/benches/a.rs"),
            ];
            if step == 5 {
                selected.push((RENAMED_ROOT, RENAMED_ROOT));
            }
            if step == 7 || step == 8 {
                selected.push((MOVED_ROOT, MOVED_ROOT));
            }
            for (file, target) in selected {
                let cli = rust_binding_calls(root, file, "caller")?;
                let text = session.call_tool("atlas_symbol_relations", &json!({"project_path":root,"view":"detailed","file":file,"symbol":"caller","relation":"calls","limit":10}))?;
                let mcp: Value = toon_format::decode_default(&text)?;
                let rows = mcp
                    .pointer("/symbol_relations/rows")
                    .and_then(Value::as_array)
                    .ok_or_else(|| io::Error::other("root cohort MCP rows missing"))?;
                for rows in [cli.as_slice(), rows.as_slice()] {
                    rust_binding_equal(&rows.len(), &1)?;
                    rust_binding_equal(
                        &rust_binding_targets(rows),
                        &[(target.to_string(), "run".to_string())].into(),
                    )?;
                    rust_binding_equal(
                        &rows[0]["relation"]["resolution"]["status"],
                        &json!("resolved"),
                    )?;
                }
            }
            let ambiguous = matches!(step, 1 | 3 | 5);
            let cli = rust_binding_calls(root, "app/shared.rs", "caller")?;
            let text = session.call_tool("atlas_symbol_relations", &json!({"project_path":root,"view":"detailed","file":"app/shared.rs","symbol":"caller","relation":"calls","limit":10}))?;
            let mcp: Value = toon_format::decode_default(&text)?;
            let rows = mcp
                .pointer("/symbol_relations/rows")
                .and_then(Value::as_array)
                .ok_or_else(|| io::Error::other("shared-root MCP rows missing"))?;
            for rows in [cli.as_slice(), rows.as_slice()] {
                rust_binding_equal(&rows.len(), &1)?;
                if ambiguous {
                    rust_binding_unresolved(rows);
                } else {
                    rust_binding_equal(
                        &rust_binding_targets(rows),
                        &[("app/target0.rs".to_string(), "run".to_string())].into(),
                    )?;
                }
            }
            let cli = rust_binding_atlas(root, &["summary", "app/target0.rs"])?;
            let text = session.call_tool(
                "atlas_file_summary",
                &json!({"project_path":root,"file":"app/target0.rs"}),
            )?;
            let mcp: Value = toon_format::decode_default(&text)?;
            for summary in [cli, mcp["file_summary"].clone()] {
                let functions = summary["functions"]
                    .as_array()
                    .ok_or_else(|| io::Error::other("root summary functions missing"))?;
                let function = functions
                    .iter()
                    .find(|function| function["name"] == "run")
                    .ok_or_else(|| io::Error::other("root run function missing"))?;
                let callers = function["called_by"]
                    .as_array()
                    .ok_or_else(|| io::Error::other("root summary callers missing"))?;
                rust_binding_equal(
                    &callers
                        .iter()
                        .any(|caller| caller == "app/shared.rs::caller"),
                    &(!ambiguous),
                )?;
            }
            let incremental = derived_result_snapshot(&database)?;
            rust_binding_atlas(root, &["scan", "."])?;
            rust_binding_equal(&derived_result_snapshot(&database)?, &incremental)?;
            rust_binding_equal(
                &AtlasStore::open_read_only(&database)?.project_instance_id()?,
                &identity,
            )?;
            rust_binding_equal(&purpose()?, &authored)?;
            let before = mcp_database_snapshot(&database)?;
            let noop = rust_binding_atlas(root, &["watch", "--once"])?;
            rust_binding_equal(&noop["last_symbols"]["parsed"], &json!(0))?;
            rust_binding_equal(&mcp_database_snapshot(&database)?, &before)?;
        }
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || session.shutdown())
}

#[test]
fn rust_root_aliases_follow_manifest_and_module_changes() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    rust_binding_project(root, "2024")?;
    let source = "pub fn run() {} fn private_run() {} pub mod run {pub fn child(){}} mod worker; pub mod target; pub use crate::target::work as forwarded; pub mod api {mod hidden {pub fn exposed(){}} pub use self::hidden::exposed as public;}";
    fs::write(root.join(RUST_LIBRARY_PATH), source)?;
    fs::write(root.join("src/api.rs"), source)?;
    fs::write(root.join(RUST_BINDING_TARGET_PATH), "pub fn work() {}")?;
    fs::write(
        root.join(RUST_BINDING_WORKER_PATH),
        "use crate::run as launch; use crate::{run as grouped}; use crate::private_run as local; use crate::forwarded as via; use crate::api::public as visible; fn root_calls(){launch(); grouped(); local();} fn namespace(){launch::child();} fn forwarded(){via();} fn public_alias(){visible();} fn shadow(launch:fn()){launch();}",
    )?;
    rust_binding_atlas(root, &["init"])?;
    for file in ["src/lib.rs", "src/api.rs"] {
        if file == "src/api.rs" {
            let manifest = fs::read_to_string(root.join("Cargo.toml"))?;
            fs::write(
                root.join("Cargo.toml"),
                format!("{manifest}\n[lib]\npath='src/api.rs'\n"),
            )?;
            rust_binding_atlas(root, &["watch", "--once"])?;
        }
        let db = root.join(ATLAS_DIR_NAME).join("projectatlas.db");
        assert_summary_called_by(root, &db, file, "run", "src/worker.rs::root_calls")?;
        assert_summary_called_by(
            root,
            &db,
            "src/target.rs",
            "work",
            "src/worker.rs::forwarded",
        )?;
        rust_binding_equal(
            &(rust_binding_targets(&rust_binding_calls(root, "src/worker.rs", "root_calls")?)),
            &([
                (file.to_string(), "run".to_string()),
                (file.to_string(), "private_run".to_string()),
            ]
            .into()),
        )?;
        rust_binding_equal(
            &(rust_binding_targets(&rust_binding_calls(root, "src/worker.rs", "namespace")?)),
            &([(file.to_string(), "child".to_string())].into()),
        )?;
        rust_binding_equal(
            &(rust_binding_targets(&rust_binding_calls(root, "src/worker.rs", "public_alias")?)),
            &([(file.to_string(), "exposed".to_string())].into()),
        )?;
        rust_binding_equal(
            &(rust_binding_targets(&rust_binding_calls(root, "src/worker.rs", "forwarded")?)),
            &([("src/target.rs".to_string(), "work".to_string())].into()),
        )?;
        rust_binding_unresolved(&rust_binding_calls(root, "src/worker.rs", "shadow")?);
        assert_rust_binding_mcp_callers(root, file)?;
    }
    rust_binding_require(
        root.join(RUST_LIBRARY_PATH).is_file(),
        "Rust CLI contract failed",
    )?;
    fs::remove_file(root.join(RUST_BINDING_TARGET_PATH))?;
    rust_binding_atlas(root, &["watch", "--once"])?;
    rust_binding_unresolved(&rust_binding_calls(root, "src/worker.rs", "forwarded")?);
    fs::write(root.join(RUST_BINDING_TARGET_PATH), "pub fn work() {}")?;
    rust_binding_atlas(root, &["watch", "--once"])?;
    rust_binding_equal(
        &(rust_binding_targets(&rust_binding_calls(root, "src/worker.rs", "forwarded")?)),
        &([("src/target.rs".to_string(), "work".to_string())].into()),
    )?;
    let noop = rust_binding_atlas(root, &["watch", "--once"])?;
    rust_binding_equal(
        &(noop.pointer("/last_symbols/parsed").and_then(Value::as_u64)),
        &(Some(0)),
    )?;
    exercise_cargo_root_cohort_lifecycle()?;
    Ok(())
}

#[test]
fn rust_namespace_aliases_keep_values_types_and_toolchain_identity() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    rust_binding_project(root, "2024")?;
    fs::write(
        root.join(RUST_LIBRARY_PATH),
        "mod worker; mod namespace {pub fn run(){}} fn tool(){} use crate::tool as namespace; fn module_and_value(){namespace::run(); namespace();} fn value(){} mod onlymodule {} use crate::onlymodule as value; fn inverse(){value();} pub use std::mem as memory; pub use std::mem::drop as discard; pub struct Service; impl Service {pub fn work(){}} pub struct Public(pub u8); pub mod types {pub struct Private(u8); pub struct Exposed(pub u8);} mod m {pub struct Foo {} impl Foo {pub fn bar(){}}} fn foo(){} use crate::m::Foo; use crate::foo as Foo; fn split_imports(){Foo::bar(); Foo();} fn local_imports(){use crate::m::Foo; use crate::foo as Foo; Foo::bar(); Foo();} fn local_duplicates(){use crate::foo as Alias; use crate::tool as Alias; Alias();} fn local_shadow(){use crate::m::Foo; use crate::foo as Foo; let Foo = || {}; Foo();} fn local_declaration(){use crate::m::Foo; fn Foo(){} Foo(); Foo::bar();} pub struct T; impl T {pub fn work(){}} fn local_impl(){struct T; impl T {pub fn work(_value: bool){}}} fn actual_owner(){crate::T::work();}",
    )?;
    fs::write(
        root.join(RUST_BINDING_WORKER_PATH),
        "use crate::Service; use crate::memory as ns; use crate::discard as dispose; use ::std::mem::drop as absolute; use crate::Public; use crate::types::{Private,Exposed}; fn external(){dispose(1); ns::drop(1); absolute(1); ::std::mem::drop(1);} fn associated(){Service::work();} fn constructors(){Public(1); Private(1); Exposed(1);}",
    )?;
    rust_binding_atlas(root, &["init"])?;
    rust_binding_equal(
        &(rust_binding_targets(&rust_binding_calls(root, "src/lib.rs", "module_and_value")?)),
        &([
            ("src/lib.rs".to_string(), "run".to_string()),
            ("src/lib.rs".to_string(), "tool".to_string()),
        ]
        .into()),
    )?;
    rust_binding_equal(
        &(rust_binding_targets(&rust_binding_calls(root, "src/lib.rs", "inverse")?)),
        &([("src/lib.rs".to_string(), "value".to_string())].into()),
    )?;
    rust_binding_equal(
        &rust_binding_targets(&rust_binding_calls(root, "src/lib.rs", "split_imports")?),
        &[
            ("src/lib.rs".to_string(), "bar".to_string()),
            ("src/lib.rs".to_string(), "foo".to_string()),
        ]
        .into(),
    )?;
    rust_binding_equal(
        &rust_binding_targets(&rust_binding_calls(root, "src/lib.rs", "local_imports")?),
        &[
            ("src/lib.rs".to_string(), "bar".to_string()),
            ("src/lib.rs".to_string(), "foo".to_string()),
        ]
        .into(),
    )?;
    let duplicates = rust_binding_calls(root, "src/lib.rs", "local_duplicates")?;
    rust_binding_require(
        !duplicates.is_empty()
            && duplicates.iter().all(|row| {
                row.pointer("/relation/resolution/status")
                    .and_then(Value::as_str)
                    == Some("ambiguous")
            }),
        "local same-value import candidates lost ambiguity",
    )?;
    rust_binding_unresolved(&rust_binding_calls(root, "src/lib.rs", "local_shadow")?);
    rust_binding_equal(
        &rust_binding_targets(&rust_binding_calls(
            root,
            "src/lib.rs",
            "local_declaration",
        )?),
        &[
            ("src/lib.rs".to_string(), "bar".to_string()),
            ("src/lib.rs".to_string(), "Foo".to_string()),
        ]
        .into(),
    )?;
    let actual_owner = rust_binding_calls(root, "src/lib.rs", "actual_owner")?;
    rust_binding_equal(
        &rust_binding_targets(&actual_owner),
        &[("src/lib.rs".to_string(), "work".to_string())].into(),
    )?;
    rust_binding_require(
        actual_owner.iter().all(|row| {
            row.pointer("/target/entity/selector/symbol/parent")
                .and_then(Value::as_str)
                == Some("T")
        }),
        "associated method lost its actual nominal owner",
    )?;
    let external = rust_binding_calls(root, "src/worker.rs", "external")?;
    rust_binding_require(!external.is_empty(), "Rust CLI contract failed")?;
    rust_binding_require(
        external.iter().all(|row| {
            row.pointer("/relation/resolution/status")
                .and_then(Value::as_str)
                == Some("external")
                && row
                    .pointer("/target/entity/selector/external/identity")
                    .and_then(Value::as_str)
                    == Some("std::mem::drop")
        }),
        &format!("{external:?}"),
    )?;
    rust_binding_equal(
        &(rust_binding_targets(&rust_binding_calls(root, "src/worker.rs", "associated")?)),
        &([("src/lib.rs".to_string(), "work".to_string())].into()),
    )?;
    let constructors = rust_binding_calls(root, "src/worker.rs", "constructors")?;
    rust_binding_equal(
        &(rust_binding_targets(&constructors)),
        &([
            ("src/lib.rs".to_string(), "Public".to_string()),
            ("src/lib.rs".to_string(), "Exposed".to_string()),
        ]
        .into()),
    )?;
    rust_binding_require(
        constructors.iter().any(|row| {
            row.pointer("/relation/resolution/status")
                .and_then(Value::as_str)
                == Some("unresolved")
        }),
        "Rust CLI contract failed",
    )?;
    Ok(())
}

#[test]
fn rust_absolute_and_bare_use_paths_follow_the_owning_edition() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    rust_binding_project(root, "2015")?;
    fs::write(
        root.join(RUST_LIBRARY_PATH),
        "mod std {pub mod mem {pub fn drop(_v:u8){}}} mod foo {pub fn run(){}} mod nested {use foo::run as launch; use ::std::mem::drop as absolute; pub fn caller(){launch(); absolute(1); ::std::mem::drop(1);}}",
    )?;
    rust_binding_atlas(root, &["init"])?;
    rust_binding_equal(
        &(rust_binding_targets(&rust_binding_calls(root, "src/lib.rs", "caller")?)),
        &([
            ("src/lib.rs".to_string(), "run".to_string()),
            ("src/lib.rs".to_string(), "drop".to_string()),
        ]
        .into()),
    )?;
    let manifest = fs::read_to_string(root.join("Cargo.toml"))?;
    fs::write(root.join("Cargo.toml"), manifest.replace("2015", "2024"))?;
    rust_binding_atlas(root, &["watch", "--once"])?;
    let rows = rust_binding_calls(root, "src/lib.rs", "caller")?;
    rust_binding_require(rust_binding_targets(&rows).is_empty(), &format!("{rows:?}"))?;
    rust_binding_require(
        rows.iter().any(|row| {
            row.pointer("/relation/resolution/status")
                .and_then(Value::as_str)
                == Some("external")
        }),
        "Rust CLI contract failed",
    )?;
    rust_binding_require(
        rows.iter().any(|row| {
            row.pointer("/relation/resolution/status")
                .and_then(Value::as_str)
                == Some("unresolved")
        }),
        "Rust CLI contract failed",
    )?;
    Ok(())
}

#[test]
fn rust_added_automatic_roots_and_broken_cycles_repair_unchanged_consumers()
-> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    rust_binding_project(root, "2024")?;
    fs::create_dir_all(root.join("tests/shared"))?;
    fs::write(root.join("tests/one.rs"), "mod shared; pub fn run(){}")?;
    fs::write(
        root.join("tests/shared/mod.rs"),
        "use crate::run as launch; fn caller(){launch();}",
    )?;
    fs::write(
        root.join(RUST_LIBRARY_PATH),
        "mod worker; pub mod a; pub mod b;",
    )?;
    fs::write(
        root.join(RUST_BINDING_WORKER_PATH),
        "use crate::a::run as cycle; fn caller(){cycle();}",
    )?;
    fs::write(root.join("src/a.rs"), "pub use crate::b::run;")?;
    fs::write(
        root.join(RUST_FORWARDING_MODULE_PATH),
        "pub use crate::a::run;",
    )?;
    rust_binding_atlas(root, &["init"])?;
    rust_binding_equal(
        &(rust_binding_targets(&rust_binding_calls(root, "tests/shared/mod.rs", "caller")?)),
        &([("tests/one.rs".to_string(), "run".to_string())].into()),
    )?;
    rust_binding_unresolved(&rust_binding_calls(root, "src/worker.rs", "caller")?);
    fs::write(
        root.join(RUST_ADDED_TEST_TARGET_PATH),
        "mod shared; pub fn run(){}",
    )?;
    fs::write(root.join(RUST_FORWARDING_MODULE_PATH), "pub fn run(){}")?;
    rust_binding_atlas(root, &["watch", "--once"])?;
    rust_binding_unresolved(&rust_binding_calls(root, "tests/shared/mod.rs", "caller")?);
    rust_binding_equal(
        &(rust_binding_targets(&rust_binding_calls(root, "src/worker.rs", "caller")?)),
        &([("src/b.rs".to_string(), "run".to_string())].into()),
    )?;
    fs::remove_file(root.join(RUST_ADDED_TEST_TARGET_PATH))?;
    rust_binding_atlas(root, &["watch", "--once"])?;
    rust_binding_equal(
        &(rust_binding_targets(&rust_binding_calls(root, "tests/shared/mod.rs", "caller")?)),
        &([("tests/one.rs".to_string(), "run".to_string())].into()),
    )?;
    Ok(())
}

#[test]
fn go_clause_bindings_agree_across_cli_mcp_and_refresh() -> Result<(), Box<dyn Error>> {
    let cases: &[(&str, &str, &[bool])] = &[
        (
            "expression",
            "func caller(x int){switch x{case 0:run:=func(){};run();case 1:run()};run()}",
            &[false, true, true],
        ),
        (
            "type-cases",
            "func caller(x any){switch x.(type){case int:run:=func(){};run();case string:run();default:run()};run()}",
            &[false, true, true, true],
        ),
        (
            "select-default-first",
            "func caller(ch chan int){select{default:run:=func(){};run();case <-ch:run()};run()}",
            &[false, true, true],
        ),
        (
            "receive-binding",
            "func caller(ch chan func()){select{case run:= <-ch:run();default:run()};run()}",
            &[false, true, true],
        ),
        (
            "switch-initializer",
            "func caller(x int){switch run:=func(){};x{case 0:run();default:run()};run()}",
            &[false, false, true],
        ),
        (
            "type-alias",
            "func caller(x any){switch run:=x.(type){case func():run();case func()int:run();default:_=run};run()}",
            &[false, false, true],
        ),
        (
            "same-clause",
            "func caller(x int){switch x{case 0:run();run:=func(){};run();default:run()}}",
            &[true, false, true],
        ),
        (
            "unicode-crlf",
            "func caller(x int){switch x{case 0:run:=func(){};run();case 1:run()};run()}",
            &[false, true, true],
        ),
        (
            "only-shadow",
            "func caller(x int){switch run:=func(){};x{case 0:run();default:run()}}",
            &[false, false],
        ),
    ];
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    fs::write(root.join(".gitignore"), ".projectatlas/\n")?;
    let sources = cases
        .iter()
        .map(|(label, body, _)| {
            let source = format!("package fixture\nfunc run()int{{return 0}}\n{body}\n");
            if *label == "unicode-crlf" {
                source.replace("run", "rún").replace('\n', "\r\n")
            } else {
                source
            }
        })
        .collect::<Vec<_>>();
    for ((label, _, _), source) in cases.iter().zip(&sources) {
        fs::create_dir_all(root.join(label))?;
        fs::write(root.join(label).join("calls.go"), source)?;
    }
    let database = root.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let executable = mcp_contract_executable();
    run_packaged_cli_json(&executable, root, &database, &["init"])?;
    let identity = AtlasStore::open_read_only(&database)?.project_instance_id()?;
    let mut session = McpContractSession::spawn(&executable, root, &database)?;
    let result = (|| -> Result<(), Box<dyn Error>> {
        let shadow_index = cases
            .iter()
            .position(|case| case.0 == "only-shadow")
            .ok_or_else(|| io::Error::other("Go mutation fixture missing"))?;
        for renamed in [false, true, false] {
            let shadow_source = if renamed {
                sources[shadow_index]
                    .replace("run:=func(){}", "other:=func(){}")
                    .replace("case 0:", "case 0:_=other;")
            } else {
                sources[shadow_index].clone()
            };
            fs::write(root.join("only-shadow/calls.go"), &shadow_source)?;
            run_packaged_cli_json(&executable, root, &database, &["watch", "--once"])?;
            for rebuilt in [false, true] {
                if rebuilt {
                    run_packaged_cli_json(&executable, root, &database, &["symbols", "build"])?;
                }
                for ((label, _, expected), source) in cases.iter().zip(&sources) {
                    let file = format!("{label}/calls.go");
                    let callee = if *label == "unicode-crlf" {
                        "rún"
                    } else {
                        "run"
                    };
                    let current = if *label == "only-shadow" {
                        &shadow_source
                    } else {
                        source
                    };
                    let expected = if *label == "only-shadow" && renamed {
                        vec![true, true]
                    } else {
                        expected.to_vec()
                    };
                    let mut positions = Vec::new();
                    for (byte, _) in current.match_indices(&format!("{callee}()")) {
                        let prefix = &current[..byte];
                        let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
                        if line <= 2 {
                            continue;
                        }
                        let column = prefix.rsplit('\n').next().unwrap_or("").chars().count();
                        positions.push((u64::try_from(line)?, u64::try_from(column)?));
                    }
                    rust_binding_equal(&positions.len(), &expected.len())?;
                    let expected_sites = positions
                        .into_iter()
                        .zip(&expected)
                        .map(|((line, column), resolved)| (line, column, *resolved))
                        .collect::<Vec<_>>();
                    let cli = run_packaged_cli_json(
                        &executable,
                        root,
                        &database,
                        &[
                            "symbols",
                            "relations",
                            "--view",
                            "detailed",
                            "--file",
                            &file,
                            "--symbol",
                            "caller",
                            "--relation",
                            "calls",
                            "--include-occurrences",
                            "--occurrence-limit",
                            "100",
                            "--occurrence-total-limit",
                            "100",
                            "--limit",
                            "10",
                        ],
                    )?;
                    let text = session.call_tool(
                        "atlas_symbol_relations",
                        &json!({
                            "project_path":root, "view":"detailed", "file":file, "symbol":"caller",
                            "relation":"calls", "include_occurrences":true, "occurrence_limit":100,
                            "occurrence_total_limit":100, "limit":10
                        }),
                    )?;
                    let mcp: Value = toon_format::decode_default(&text)?;
                    for response in [cli, mcp] {
                        rust_binding_equal(
                            &response["symbol_relations"]["truncated"],
                            &json!(false),
                        )?;
                        let rows = response
                            .pointer("/symbol_relations/rows")
                            .and_then(Value::as_array)
                            .ok_or_else(|| io::Error::other("Go clause call rows missing"))?;
                        let mut sites = Vec::new();
                        for row in rows {
                            rust_binding_equal(&row["occurrences_truncated"], &json!(false))?;
                            let resolved = row["relation"]["resolution"]["status"] == "resolved";
                            if resolved {
                                let symbol = &row["target"]["entity"]["selector"]["symbol"];
                                rust_binding_equal(&symbol["file"], &json!(file))?;
                                rust_binding_equal(&symbol["name"], &json!(callee))?;
                                rust_binding_equal(&symbol["parent"], &Value::Null)?;
                            }
                            for occurrence in row["occurrences"]
                                .as_array()
                                .ok_or_else(|| io::Error::other("Go clause occurrences missing"))?
                            {
                                let line = occurrence["span"]["start_line"]
                                    .as_u64()
                                    .ok_or_else(|| io::Error::other("Go source line missing"))?;
                                let column = occurrence["span"]["start_column"]
                                    .as_u64()
                                    .ok_or_else(|| io::Error::other("Go source column missing"))?;
                                sites.push((line, column, resolved));
                            }
                        }
                        sites.sort_unstable();
                        if sites != expected_sites {
                            return Err(io::Error::other(format!(
                                "{label}: expected {expected_sites:?}, actual {sites:?}"
                            ))
                            .into());
                        }
                    }
                    let cli =
                        run_packaged_cli_json(&executable, root, &database, &["summary", &file])?;
                    let text = session.call_tool(
                        "atlas_file_summary",
                        &json!({"project_path":root,"file":file}),
                    )?;
                    let mcp: Value = toon_format::decode_default(&text)?;
                    for summary in [cli, mcp["file_summary"].clone()] {
                        let function = summary["functions"]
                            .as_array()
                            .and_then(|functions| {
                                functions.iter().find(|function| {
                                    function["name"] == callee
                                        && function["parent"].as_str().unwrap_or("").is_empty()
                                })
                            })
                            .ok_or_else(|| {
                                io::Error::other("Go package function summary missing")
                            })?;
                        let caller = format!("{file}::caller");
                        let present = function["called_by"]
                            .as_array()
                            .ok_or_else(|| io::Error::other("Go summary callers missing"))?
                            .iter()
                            .any(|entry| entry == &caller);
                        rust_binding_equal(&present, &expected.iter().any(|resolved| *resolved))?;
                    }
                }
                rust_binding_equal(
                    &AtlasStore::open_read_only(&database)?.project_instance_id()?,
                    &identity,
                )?;
            }
        }
        let before = AtlasStore::open_read_only(&database)?.index_publication()?;
        let noop = run_packaged_cli_json(&executable, root, &database, &["watch", "--once"])?;
        rust_binding_equal(
            &noop.pointer("/last_symbols/parsed").and_then(Value::as_u64),
            &Some(0),
        )?;
        rust_binding_equal(
            &AtlasStore::open_read_only(&database)?.index_publication()?,
            &before,
        )?;
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || session.shutdown())
}

#[test]
fn python_directive_calls_agree_across_cli_mcp_and_refresh() -> Result<(), Box<dyn Error>> {
    type ExpectedComprehensionTarget<'a> = (&'a str, &'a str, Option<&'a str>);
    const WORKER_FILE: &str = "worker.py";
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    fs::write(root.join(".gitignore"), ".projectatlas/\n")?;
    fs::write(
        root.join(WORKER_FILE),
        "def run(): pass\ndef safe(): pass\n",
    )?;
    for (file, source) in [
        (
            "global.py",
            "def run(): pass\ndef caller():\n global run\n run = run()\n run()\n",
        ),
        (
            "nonlocal.py",
            "def outer():\n def run(): pass\n def caller():\n  nonlocal run\n  run = run()\n  run()\n",
        ),
        (
            "imported.py",
            "def caller():\n global launch\n from worker import run as launch\n launch()\n launch = unknown\n launch()\ndef clean():\n from worker import safe\n safe()\n",
        ),
    ] {
        fs::write(root.join(file), source)?;
    }
    let comprehension_cases: &[(
        &str,
        &str,
        Option<&str>,
        &[ExpectedComprehensionTarget<'_>],
        usize,
        usize,
    )] = &[
        (
            "comp_module.py",
            "def run():return [0]\ndef keep():return 0\n[(run:=None) for _ in run()]\n",
            None,
            &[("comp_module.py", "run", None)],
            1,
            1,
        ),
        (
            "comp_global.py",
            "def run():return [0]\ndef keep():return 0\ndef caller():\n global run\n [(run:=None) for _ in run()]\n run()\n keep()\n",
            Some("caller"),
            &[
                ("comp_global.py", "run", None),
                ("comp_global.py", "keep", None),
            ],
            3,
            2,
        ),
        (
            "comp_local.py",
            "def keep():return 0\ndef caller():\n def run():return [0]\n [(run:=None) for _ in run()]\n run()\n keep()\n",
            Some("caller"),
            &[
                ("comp_local.py", "run", Some("caller")),
                ("comp_local.py", "keep", None),
            ],
            3,
            2,
        ),
        (
            "comp_nonlocal.py",
            "def keep():return 0\ndef outer():\n def run():return [0]\n def caller():\n  nonlocal run\n  [(run:=None) for _ in run()]\n  run()\n  keep()\n",
            Some("caller"),
            &[
                ("comp_nonlocal.py", "run", Some("outer")),
                ("comp_nonlocal.py", "keep", None),
            ],
            3,
            2,
        ),
        (
            "comp_imported.py",
            "from comprehension_worker import run as launch, keep\ndef caller():\n global launch\n [(launch:=None) for _ in launch()]\n launch()\n keep()\n",
            Some("caller"),
            &[
                ("comprehension_worker.py", "run", None),
                ("comprehension_worker.py", "keep", None),
            ],
            3,
            2,
        ),
        (
            "comp_repeated.py",
            "def run():return [0]\ndef keep():return 0\ndef caller():\n global run\n [(run(),keep(),(run:=None)) for _ in [0,1]]\n run()\n",
            Some("caller"),
            &[("comp_repeated.py", "keep", None)],
            3,
            1,
        ),
        (
            "comp_filter.py",
            "def run():return [0]\ndef keep():return 0\ndef caller():\n global run\n [(run(),keep()) for _ in [0] if (run:=lambda:[1])]\n",
            Some("caller"),
            &[("comp_filter.py", "keep", None)],
            2,
            1,
        ),
        (
            "comp_singleton.py",
            "def run():return [0]\ndef keep():return 0\ndef caller():\n global run\n [(run:=run()) for _ in [1]]\n run()\n keep()\n",
            Some("caller"),
            &[
                ("comp_singleton.py", "run", None),
                ("comp_singleton.py", "keep", None),
            ],
            3,
            2,
        ),
        (
            "comp_nested.py",
            "def run():return [0]\ndef keep():return 0\ndef caller():\n global run\n [[(run:=None) for _ in run()] for _ in [1]]\n run()\n keep()\n",
            Some("caller"),
            &[
                ("comp_nested.py", "run", None),
                ("comp_nested.py", "keep", None),
            ],
            3,
            2,
        ),
        (
            "comp_class_invalid.py",
            "def run():return [0]\ndef keep():return 0\ndef caller():\n class C:\n  [(run:=None) for _ in run()]\n run()\n keep()\n",
            Some("caller"),
            &[
                ("comp_class_invalid.py", "run", None),
                ("comp_class_invalid.py", "keep", None),
            ],
            3,
            2,
        ),
        (
            "comp_target_invalid.py",
            "def run():return [0]\ndef keep():return 0\ndef caller():\n global run\n [(run:=None) for run in run()]\n run()\n keep()\n",
            Some("caller"),
            &[
                ("comp_target_invalid.py", "run", None),
                ("comp_target_invalid.py", "keep", None),
            ],
            3,
            2,
        ),
        (
            "comp_iterable_invalid.py",
            "def run():return [0]\ndef keep():return 0\ndef caller():\n global run\n [keep() for _ in (run:=run())]\n run()\n keep()\n",
            Some("caller"),
            &[
                ("comp_iterable_invalid.py", "run", None),
                ("comp_iterable_invalid.py", "keep", None),
            ],
            4,
            2,
        ),
        (
            "comp_unicode.py",
            "def rún():return [0]\r\ndef keep():return 0\r\ndef caller():\r\n global rún\r\n [(rún:=None) for _ in rún()]\r\n rún()\r\n keep()\r\n",
            Some("caller"),
            &[
                ("comp_unicode.py", "rún", None),
                ("comp_unicode.py", "keep", None),
            ],
            3,
            2,
        ),
    ];
    fs::write(
        root.join("comprehension_worker.py"),
        "def run():return [0]\ndef keep():return 0\n",
    )?;
    for (file, source, ..) in comprehension_cases {
        fs::write(root.join(file), source)?;
    }
    let database = root.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let executable = mcp_contract_executable();
    run_packaged_cli_json(&executable, root, &database, &["init"])?;
    let identity = AtlasStore::open_read_only(&database)?.project_instance_id()?;
    let mut session = McpContractSession::spawn(&executable, root, &database)?;
    let result = (|| -> Result<(), Box<dyn Error>> {
        for refreshed in [false, true] {
            if refreshed {
                fs::write(
                    root.join(WORKER_FILE),
                    "def run():\n return 1\ndef safe(): pass\n",
                )?;
                run_packaged_cli_json(&executable, root, &database, &["watch", "--once"])?;
            }
            for (file, target_file) in [
                ("global.py", "global.py"),
                ("nonlocal.py", "nonlocal.py"),
                ("imported.py", WORKER_FILE),
            ] {
                let cli = run_packaged_cli_json(
                    &executable,
                    root,
                    &database,
                    &[
                        "symbols",
                        "relations",
                        "--view",
                        "detailed",
                        "--file",
                        file,
                        "--symbol",
                        "caller",
                        "--relation",
                        "calls",
                        "--limit",
                        "10",
                    ],
                )?;
                let text = session.call_tool(
                    "atlas_symbol_relations",
                    &json!({
                        "project_path": root, "view": "detailed", "file": file,
                        "symbol": "caller", "relation": "calls", "limit": 10,
                    }),
                )?;
                let mcp: Value = toon_format::decode_default(&text)?;
                for response in [cli, mcp] {
                    let rows = response
                        .pointer("/symbol_relations/rows")
                        .and_then(Value::as_array)
                        .ok_or_else(|| io::Error::other("Python directive caller rows missing"))?;
                    rust_binding_equal(&rows.len(), &2)?;
                    rust_binding_equal(
                        &rust_binding_targets(rows),
                        &BTreeSet::from([(target_file.to_string(), "run".to_string())]),
                    )?;
                    rust_binding_equal(
                        &rows
                            .iter()
                            .filter(|row| {
                                row.pointer("/relation/resolution/status")
                                    .and_then(Value::as_str)
                                    == Some("resolved")
                            })
                            .count(),
                        &1,
                    )?;
                }
                assert_summary_called_by(
                    root,
                    &database,
                    target_file,
                    "run",
                    &format!("{file}::caller"),
                )?;
                let text = session.call_tool(
                    "atlas_file_summary",
                    &json!({"project_path": root, "file": target_file}),
                )?;
                let summary: Value = toon_format::decode_default(&text)?;
                let callers = summary
                    .pointer("/file_summary/functions")
                    .and_then(Value::as_array)
                    .and_then(|functions| {
                        functions.iter().find(|function| function["name"] == "run")
                    })
                    .and_then(|function| function["called_by"].as_array())
                    .ok_or_else(|| io::Error::other("Python directive summary callers missing"))?;
                rust_binding_require(
                    callers
                        .iter()
                        .any(|caller| caller == &format!("{file}::caller")),
                    "MCP omitted Python directive caller",
                )?;
            }
            rust_binding_equal(
                &AtlasStore::open_read_only(&database)?.project_instance_id()?,
                &identity,
            )?;
        }
        for (suffix, resolved) in [
            ("def mutate():\n global run\n run = unknown\n", false),
            ("run = unknown\n", false),
            ("", true),
        ] {
            fs::write(
                root.join(WORKER_FILE),
                format!("def run(): pass\ndef safe(): pass\n{suffix}"),
            )?;
            run_packaged_cli_json(&executable, root, &database, &["watch", "--once"])?;
            for rebuilt in [false, true] {
                if rebuilt {
                    run_packaged_cli_json(&executable, root, &database, &["symbols", "build"])?;
                }
                for (caller, expected, expected_rows) in [
                    (
                        "caller",
                        if resolved {
                            BTreeSet::from([(WORKER_FILE.to_string(), "run".to_string())])
                        } else {
                            BTreeSet::new()
                        },
                        if resolved { 2 } else { 1 },
                    ),
                    (
                        "clean",
                        BTreeSet::from([(WORKER_FILE.to_string(), "safe".to_string())]),
                        1,
                    ),
                ] {
                    let cli = run_packaged_cli_json(
                        &executable,
                        root,
                        &database,
                        &[
                            "symbols",
                            "relations",
                            "--view",
                            "detailed",
                            "--file",
                            "imported.py",
                            "--symbol",
                            caller,
                            "--relation",
                            "calls",
                            "--limit",
                            "10",
                        ],
                    )?;
                    let text = session.call_tool(
                        "atlas_symbol_relations",
                        &json!({
                            "project_path": root, "view": "detailed", "file": "imported.py",
                            "symbol": caller, "relation": "calls", "limit": 10,
                        }),
                    )?;
                    let mcp: Value = toon_format::decode_default(&text)?;
                    for response in [cli, mcp] {
                        let rows = response
                            .pointer("/symbol_relations/rows")
                            .and_then(Value::as_array)
                            .ok_or_else(|| {
                                io::Error::other("Python export repair caller rows missing")
                            })?;
                        rust_binding_equal(&rows.len(), &expected_rows)?;
                        rust_binding_equal(&rust_binding_targets(rows), &expected)?;
                    }
                }
                let text = session.call_tool(
                    "atlas_file_summary",
                    &json!({"project_path": root, "file": WORKER_FILE}),
                )?;
                let summary: Value = toon_format::decode_default(&text)?;
                for (name, caller, present) in [
                    ("run", "imported.py::caller", resolved),
                    ("safe", "imported.py::clean", true),
                ] {
                    let callers = summary
                        .pointer("/file_summary/functions")
                        .and_then(Value::as_array)
                        .and_then(|functions| {
                            functions.iter().find(|function| function["name"] == name)
                        })
                        .and_then(|function| function["called_by"].as_array())
                        .ok_or_else(|| io::Error::other("Python export repair summary missing"))?;
                    rust_binding_equal(&callers.iter().any(|value| value == caller), &present)?;
                }
            }
            rust_binding_equal(
                &AtlasStore::open_read_only(&database)?.project_instance_id()?,
                &identity,
            )?;
        }
        for restored in [false, true, false] {
            let (file, source, ..) = comprehension_cases
                .iter()
                .find(|case| case.0 == "comp_global.py")
                .ok_or_else(|| io::Error::other("comprehension mutation fixture missing"))?;
            fs::write(
                root.join(file),
                if restored {
                    source.replace("(run:=None)", "(other:=None)")
                } else {
                    (*source).to_string()
                },
            )?;
            run_packaged_cli_json(&executable, root, &database, &["watch", "--once"])?;
            for rebuilt in [false, true] {
                if rebuilt {
                    run_packaged_cli_json(&executable, root, &database, &["symbols", "build"])?;
                }
                for (file, _, caller, expected, expected_rows, resolved) in comprehension_cases {
                    let mut args = vec![
                        "symbols",
                        "relations",
                        "--view",
                        "detailed",
                        "--file",
                        file,
                        "--relation",
                        "calls",
                        "--include-occurrences",
                        "--limit",
                        "10",
                    ];
                    if let Some(caller) = caller {
                        args.extend(["--symbol", *caller]);
                    }
                    let cli = run_packaged_cli_json(&executable, root, &database, &args)?;
                    let text=session.call_tool("atlas_symbol_relations",&json!({"project_path":root,"view":"detailed","file":file,"symbol":caller,"relation":"calls","limit":10,"include_occurrences":true}))?;
                    let mcp: Value = toon_format::decode_default(&text)?;
                    let targets = expected
                        .iter()
                        .map(|(file, name, _)| ((*file).to_string(), (*name).to_string()))
                        .collect::<BTreeSet<_>>();
                    let resolved = if *file == "comp_global.py" && restored {
                        3
                    } else {
                        *resolved
                    };
                    for response in [cli, mcp] {
                        let rows = response
                            .pointer("/symbol_relations/rows")
                            .and_then(Value::as_array)
                            .ok_or_else(|| io::Error::other("comprehension rows missing"))?;
                        let mut occurrences = 0;
                        let mut resolved_occurrences = 0;
                        for row in rows {
                            rust_binding_equal(&row["occurrences_truncated"], &json!(false))?;
                            let count = row["occurrences"]
                                .as_array()
                                .ok_or_else(|| io::Error::other("call occurrences missing"))?
                                .len();
                            occurrences += count;
                            if row["relation"]["resolution"]["status"] == "resolved" {
                                resolved_occurrences += count;
                            }
                        }
                        if occurrences != *expected_rows {
                            return Err(io::Error::other(format!(
                                "{file}: expected {expected_rows} source calls, actual {occurrences}"
                            ))
                            .into());
                        }
                        rust_binding_equal(&rust_binding_targets(rows), &targets)?;
                        rust_binding_equal(&resolved_occurrences, &resolved)?;
                        for row in rows
                            .iter()
                            .filter(|row| row["relation"]["resolution"]["status"] == "resolved")
                        {
                            let symbol = &row["target"]["entity"]["selector"]["symbol"];
                            let parent = expected
                                .iter()
                                .find(|(target, name, _)| {
                                    symbol["file"] == *target && symbol["name"] == *name
                                })
                                .ok_or_else(|| io::Error::other("unexpected comprehension target"))?
                                .2;
                            rust_binding_equal(&symbol["parent"], &json!(parent))?;
                        }
                    }
                    if let Some(caller) = caller {
                        for (target, name, parent) in *expected {
                            let cli = run_packaged_cli_json(
                                &executable,
                                root,
                                &database,
                                &["summary", target],
                            )?;
                            let text = session.call_tool(
                                "atlas_file_summary",
                                &json!({"project_path":root,"file":target}),
                            )?;
                            let mcp: Value = toon_format::decode_default(&text)?;
                            for summary in [cli, mcp["file_summary"].clone()] {
                                let function = summary["functions"]
                                    .as_array()
                                    .and_then(|functions| {
                                        functions.iter().find(|function| {
                                            function["name"] == *name
                                                && function["parent"].as_str().unwrap_or("")
                                                    == parent.unwrap_or("")
                                        })
                                    })
                                    .ok_or_else(|| {
                                        io::Error::other(format!(
                                            "{file}: summary target missing {name}"
                                        ))
                                    })?;
                                let callers =
                                    function["called_by"].as_array().ok_or_else(|| {
                                        io::Error::other("comprehension summary callers missing")
                                    })?;
                                rust_binding_require(
                                    callers
                                        .iter()
                                        .any(|entry| entry == &format!("{file}::{caller}")),
                                    "comprehension summary omitted caller",
                                )?;
                            }
                        }
                        if matches!(*file, "comp_repeated.py" | "comp_filter.py") {
                            let text = session.call_tool(
                                "atlas_file_summary",
                                &json!({"project_path":root,"file":file}),
                            )?;
                            let summary: Value = toon_format::decode_default(&text)?;
                            let run = summary["file_summary"]["functions"]
                                .as_array()
                                .and_then(|functions| {
                                    functions.iter().find(|function| {
                                        function["name"] == "run" && function["parent"] == ""
                                    })
                                })
                                .ok_or_else(|| {
                                    io::Error::other("loop negative summary target missing")
                                })?;
                            rust_binding_require(
                                !run["called_by"].as_array().is_some_and(|callers| {
                                    callers
                                        .iter()
                                        .any(|entry| entry == &format!("{file}::{caller}"))
                                }),
                                "loop-carried unknown gained a caller",
                            )?;
                        }
                    }
                }
                rust_binding_equal(
                    &AtlasStore::open_read_only(&database)?.project_instance_id()?,
                    &identity,
                )?;
            }
        }
        let before = AtlasStore::open_read_only(&database)?.index_publication()?;
        let noop = run_packaged_cli_json(&executable, root, &database, &["watch", "--once"])?;
        rust_binding_equal(
            &noop.pointer("/last_symbols/parsed").and_then(Value::as_u64),
            &Some(0),
        )?;
        rust_binding_equal(
            &AtlasStore::open_read_only(&database)?.index_publication()?,
            &before,
        )?;
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || session.shutdown())
}

#[test]
fn bare_var_redeclarations_preserve_cli_mcp_calls_and_export_refresh() -> Result<(), Box<dyn Error>>
{
    use std::fmt::Write as _;
    for extension in ["js", "ts", "tsx"] {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let worker = format!("worker.{extension}");
        let barrel = format!("barrel.{extension}");
        let importer = format!("main.{extension}");
        let local = format!("local.{extension}");
        let generator_worker = format!("generator_worker.{extension}");
        let generator_barrel = format!("generator_barrel.{extension}");
        let generator_importer = format!("generator_importer.{extension}");
        let resource_barrel = format!("resource_barrel.{extension}");
        let resource_importer = format!("resource_importer.{extension}");
        let resource_target = format!("resource_target.{extension}");
        let module = format!("./{}", "x".repeat(65_536));
        let slots = (0..512)
            .map(|index| format!("run as e{index}"))
            .collect::<Vec<_>>();
        let (first, second) = slots.split_at(slots.len() / 2);
        fs::write(
            root.join(&resource_barrel),
            format!(
                "export {{{}}} from \"{module}\";export {{{}}} from \"{module}\";",
                first.join(","),
                second.join(","),
            ),
        )?;
        fs::write(root.join(&resource_target), "export function work(){}")?;
        let mut member_calls = String::new();
        for index in (0..512).step_by(2) {
            write!(&mut member_calls, "ns.e{index}();")?;
        }
        fs::write(
            root.join(&resource_importer),
            format!(
                "import * as ns from './{resource_barrel}'; import {{work}} from './{resource_target}'; function caller(){{{member_calls}}} function probe(){{ns.e0();}} function secondProbe(){{ns.e256();}} function clean(){{work();}}"
            ),
        )?;
        fs::write(root.join(".gitignore"), ".projectatlas/\n")?;
        fs::write(
            root.join(&barrel),
            format!("export {{run as launch}} from './{worker}';\n"),
        )?;
        fs::write(
            root.join(&importer),
            format!(
                "import {{launch}} from './{barrel}'; import {{safe}} from './{worker}'; function caller(){{launch();}} function clean(){{safe();}}\n"
            ),
        )?;
        fs::write(
            root.join(&local),
            "function run(){} var run; function caller(){run();}\n",
        )?;
        fs::write(
            root.join(&generator_worker),
            "export default function* generated(){} export async function* asynchronous(){}\n",
        )?;
        fs::write(
            root.join(&generator_barrel),
            format!("export {{default as sequence, asynchronous}} from './{generator_worker}';\n"),
        )?;
        fs::write(
            root.join(&generator_importer),
            format!(
                "import {{sequence, asynchronous}} from './{generator_barrel}'; function generate(){{sequence();}} function asyncGenerate(){{asynchronous();}}\n"
            ),
        )?;
        let mut environments = vec![
            (
                format!("body.{extension}"),
                "function caller(replacement){function run(){} var run=replacement; run();}\n",
                false,
            ),
            (
                format!("parameters.{extension}"),
                "function run(){} function caller(value=run()){var run=null;}\n",
                true,
            ),
            (
                format!("static.{extension}"),
                "function run(){} class Example{static{var run=null;}} function caller(){run();}\n",
                true,
            ),
            (
                format!("generator_scope.{extension}"),
                "function run(){} function* unused(){var run=null;} function caller(){run();}\n",
                true,
            ),
            (
                format!("async_generator_scope.{extension}"),
                "function run(){} async function* unused(){var run=null;} function caller(){run();}\n",
                true,
            ),
            (
                format!("generator_parameters.{extension}"),
                "function run(){} function* caller(value=run()){var run=null;}\n",
                true,
            ),
            (
                format!("generator_calls.{extension}"),
                "function run(){} function* caller(){run();}\n",
                true,
            ),
            (
                format!("generator_shadow.{extension}"),
                "function run(){} function* caller(run){run();}\n",
                false,
            ),
        ];
        if matches!(extension, "ts" | "tsx") {
            environments.push((
                format!("namespace.{extension}"),
                "function run(){} namespace N{var run=null;} function caller(){run();}\n",
                true,
            ));
        }
        for host in ["vue", "svelte", "html"] {
            environments.push((
                format!("generator_host.{host}"),
                "<script>function run(){} async function* unused(){var run=null;} function* caller(){run();}</script>\n",
                true,
            ));
        }
        for (file, content, _) in &environments {
            fs::write(root.join(file), content)?;
        }
        let database = root.join(ATLAS_DIR_NAME).join("projectatlas.db");
        let executable = mcp_contract_executable();
        fs::write(
            root.join(&worker),
            "export var run = () => {}; var run; export function safe(){}\n",
        )?;
        run_packaged_cli_json(&executable, root, &database, &["init"])?;
        let identity = AtlasStore::open_read_only(&database)?.project_instance_id()?;
        let mut session = McpContractSession::spawn(&executable, root, &database)?;
        let result = (|| -> Result<(), Box<dyn Error>> {
            for (suffix, resolved) in [
                ("var run;", true),
                ("var run = unknown;", false),
                ("var run; var run;", true),
            ] {
                fs::write(
                    root.join(&worker),
                    format!("export var run = () => {{}}; {suffix} export function safe(){{}}\n"),
                )?;
                run_packaged_cli_json(&executable, root, &database, &["watch", "--once"])?;
                for rebuilt in [false, true] {
                    if rebuilt {
                        run_packaged_cli_json(&executable, root, &database, &["symbols", "build"])?;
                    }
                    if rebuilt && extension == "js" && suffix == "var run;" {
                        let before = AtlasStore::open_read_only(&database)?.index_publication()?;
                        let path = root.join(&resource_importer);
                        let mut content = fs::read_to_string(&path)?;
                        content.push_str("\n// refresh forwarding source through MCP\n");
                        fs::write(&path, content)?;
                        session
                            .call_tool("atlas_scan", &json!({"project_path": root, "path": "."}))?;
                        rust_binding_require(
                            AtlasStore::open_read_only(&database)?.index_publication()? != before,
                            "MCP forwarding refresh did not publish its changed source",
                        )?;
                    }
                    let mut checks = vec![
                        (
                            importer.as_str(),
                            "caller",
                            worker.as_str(),
                            "run",
                            resolved,
                        ),
                        (importer.as_str(), "clean", worker.as_str(), "safe", true),
                        (local.as_str(), "caller", local.as_str(), "run", true),
                        (
                            generator_importer.as_str(),
                            "generate",
                            generator_worker.as_str(),
                            "generated",
                            true,
                        ),
                        (
                            generator_importer.as_str(),
                            "asyncGenerate",
                            generator_worker.as_str(),
                            "asynchronous",
                            true,
                        ),
                    ];
                    checks.extend([
                        (
                            resource_importer.as_str(),
                            "probe",
                            resource_target.as_str(),
                            "work",
                            false,
                        ),
                        (
                            resource_importer.as_str(),
                            "secondProbe",
                            resource_target.as_str(),
                            "work",
                            false,
                        ),
                        (
                            resource_importer.as_str(),
                            "clean",
                            resource_target.as_str(),
                            "work",
                            true,
                        ),
                    ]);
                    checks.extend(environments.iter().map(|(file, _, present)| {
                        (file.as_str(), "caller", file.as_str(), "run", *present)
                    }));
                    for (file, caller, target_file, target, present) in checks {
                        let cli = run_packaged_cli_json(
                            &executable,
                            root,
                            &database,
                            &[
                                "symbols",
                                "relations",
                                "--view",
                                "detailed",
                                "--file",
                                file,
                                "--symbol",
                                caller,
                                "--relation",
                                "calls",
                                "--include-occurrences",
                                "--limit",
                                "10",
                            ],
                        )?;
                        let text = session.call_tool(
                            "atlas_symbol_relations",
                            &json!({
                                "project_path": root, "view": "detailed", "file": file,
                                "symbol": caller, "relation": "calls", "limit": 10, "include_occurrences": true,
                            }),
                        )?;
                        let mcp: Value = toon_format::decode_default(&text)?;
                        let expected = if present {
                            BTreeSet::from([(target_file.to_string(), target.to_string())])
                        } else {
                            BTreeSet::new()
                        };
                        for response in [cli, mcp] {
                            let rows = response
                                .pointer("/symbol_relations/rows")
                                .and_then(Value::as_array)
                                .ok_or_else(|| io::Error::other("bare var caller rows missing"))?;
                            rust_binding_equal(&rows.len(), &1)?;
                            rust_binding_equal(&rust_binding_targets(rows), &expected)?;
                            if file == resource_importer
                                && matches!(caller, "probe" | "secondProbe")
                            {
                                rust_binding_equal(
                                    &rows[0]["occurrences_truncated"],
                                    &json!(false),
                                )?;
                                let occurrences =
                                    rows[0]["occurrences"].as_array().ok_or_else(|| {
                                        io::Error::other("forwarding probe occurrence missing")
                                    })?;
                                rust_binding_equal(&occurrences.len(), &1)?;
                            }
                        }
                        // Nested body declarations are proved by exact graph targets above.
                        if file.starts_with("body.") {
                            continue;
                        }
                        let text = session.call_tool(
                            "atlas_file_summary",
                            &json!({
                                "project_path": root, "file": target_file,
                            }),
                        )?;
                        let summary: Value = toon_format::decode_default(&text)?;
                        let callers = summary
                            .pointer("/file_summary/functions")
                            .and_then(Value::as_array)
                            .and_then(|functions| {
                                functions.iter().find(|function| function["name"] == target)
                            })
                            .and_then(|function| function["called_by"].as_array())
                            .ok_or_else(|| io::Error::other("bare var summary callers missing"))?;
                        rust_binding_equal(
                            &callers
                                .iter()
                                .any(|value| value == &format!("{file}::{caller}")),
                            &present,
                        )?;
                    }
                }
                rust_binding_equal(
                    &AtlasStore::open_read_only(&database)?.project_instance_id()?,
                    &identity,
                )?;
            }
            let before = AtlasStore::open_read_only(&database)?.index_publication()?;
            let noop = run_packaged_cli_json(&executable, root, &database, &["watch", "--once"])?;
            rust_binding_equal(
                &noop.pointer("/last_symbols/parsed").and_then(Value::as_u64),
                &Some(0),
            )?;
            rust_binding_equal(
                &AtlasStore::open_read_only(&database)?.index_publication()?,
                &before,
            )?;
            Ok(())
        })();
        complete_mcp_test_after_shutdown(result, || session.shutdown())?;
    }
    Ok(())
}

/// Shared ECMAScript dependency fixture used by binding and capacity contracts.
const ECMASCRIPT_WORKER_FILE_NAME: &str = "worker.js";

#[test]
fn reopened_container_calls_agree_across_cli_mcp_and_refresh() -> Result<(), Box<dyn Error>> {
    const CPP_NAMESPACE_FILE: &str = "toggle.cpp";
    const TS_NAMESPACE_FILE: &str = "toggle.ts";
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    fs::write(root.join(".gitignore"), ".projectatlas/\n")?;
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname=\"binding-owners\"\nversion=\"0.1.0\"\nedition=\"2024\"\n[lib]\npath=\"mixed_import.rs\"\n[[bin]]\nname=\"collision\"\npath=\"collision_import.rs\"\n",
    )?;
    fs::write(
        root.join("module-info.java"),
        "module atlas.core { exports atlas.api; }\n",
    )?;
    fs::write(root.join("valid_worker.ts"), "export function run(){}\n")?;
    let qualified = [
        (
            "qualified_parenthesized.cpp",
            "void run(){}\nnamespace N{void run(){}\nvoid caller();}\nvoid (N::caller)(){run();}\n",
            "void ( N :: caller ) ( )",
            Some("N"),
            true,
        ),
        (
            "qualified_inline.cpp",
            "void run(){}\nnamespace N{inline namespace V{struct C{void run(){}\nvoid caller();};}}\nvoid N::V::C::caller(){run();}\n",
            "void N :: V :: C :: caller ( )",
            Some("N::V::C"),
            true,
        ),
        (
            "qualified_inline_barrier.cpp",
            "void run(){}\nstruct C{void run(){}void caller();};\nnamespace N{inline namespace V{struct C{void run(){}\nvoid caller();};}\nvoid C::caller(){run();}}\n",
            "void C :: caller ( )",
            None,
            false,
        ),
        (
            "qualified_typedef.cpp",
            "void run(){}\nstruct C{void run(){}void caller();};\nnamespace N{struct Other{void run(){}\nvoid caller();};typedef Other First,C;\nvoid C::caller(){run();}}\n",
            "void C :: caller ( )",
            None,
            false,
        ),
        (
            "qualified_late.cpp",
            "void run(){}\nnamespace M{}\nnamespace N{void run(){}\nvoid caller();}\nvoid N::caller(){run();}\nusing namespace M;\n",
            "void N :: caller ( )",
            Some("N"),
            true,
        ),
        (
            "qualified_inline_global.cpp",
            "inline namespace V{void other(){}}\nvoid run(){}\nvoid caller(){run();}\n",
            "void caller ( )",
            None,
            true,
        ),
        (
            "qualified_namespace.cpp",
            "void run(){}\nnamespace N {void run(){}\nvoid caller();}\nvoid N::caller(){run();}\n",
            "void N :: caller ( )",
            Some("N"),
            true,
        ),
        (
            "qualified_class.cpp",
            "void run(){}\nstruct C {void run(){}\nvoid caller();};\nvoid C::caller(){run();}\n",
            "void C :: caller ( )",
            Some("C"),
            true,
        ),
        (
            "qualified_nested.cpp",
            "void run(){}\nnamespace B {struct C {void run(){}\nvoid caller();};}\nvoid B::C::caller(){run();}\n",
            "void B :: C :: caller ( )",
            Some("B::C"),
            true,
        ),
        (
            "qualified_global.cpp",
            "void run(){}\nnamespace N {void caller();}\nvoid N::caller(){run();}\n",
            "void N :: caller ( )",
            None,
            true,
        ),
        (
            "qualified_unknown.cpp",
            "void run(){}\nvoid External::caller(){run();}\n",
            "void External :: caller ( )",
            None,
            false,
        ),
        (
            "qualified_base.cpp",
            "void run(){}\nstruct B {void run(){}};\nstruct C:B {void caller();};\nvoid C::caller(){run();}\n",
            "void C :: caller ( )",
            None,
            false,
        ),
        (
            "qualified_shadow.cpp",
            "void run(){}\nnamespace N {void run(){}\nvoid caller();}\nvoid N::caller(){auto run=[]{};run();}\n",
            "void N :: caller ( )",
            Some("N"),
            false,
        ),
        (
            "qualified_leak.cpp",
            "void run(){}\nnamespace N {void run();}\nvoid N::run(){}\nvoid caller(){run();}\n",
            "void caller ( )",
            None,
            true,
        ),
    ];
    let cases = [
        (
            "initializer_val.kt",
            "fun run()=1\nfun initial(){val run=run()}\nfun later(){val run={1};run()}\n",
            "initial", "run", true,
        ),
        (
            "initializer_val.kt",
            "fun run()=1\nfun initial(){val run=run()}\nfun later(){val run={1};run()}\n",
            "later", "run", false,
        ),
        (
            "initializer_var.kt", "fun run()=1\nfun initial(){var run=run()}\n",
            "initial", "run", true,
        ),
        (
            "initializer_destructured.kt", "fun run()=Pair(1,2)\nfun initial(){val (run,other)=run()}\n",
            "initial", "run", true,
        ),
        (
            "initializer_delegated.kt", "fun run()=lazy{1}\nfun initial(){val run by run()}\n",
            "initial", "run", true,
        ),
        (
            "initializer_loop.kt", "fun run()=listOf(1)\nfun initial(){for(run in run()){}}\nfun later(items:List<()->Int>){for(run in items){run()}}\n",
            "initial", "run", true,
        ),
        (
            "initializer_loop.kt", "fun run()=listOf(1)\nfun initial(){for(run in run()){}}\nfun later(items:List<()->Int>){for(run in items){run()}}\n",
            "later", "run", false,
        ),
        (
            "reopened.cpp",
            "namespace N { void run() {} }\nnamespace N { void caller() { run(); } }\n",
            "caller",
            "run",
            true,
        ),
        (
            "nested.cpp",
            "namespace A::B { void run() {} }\nnamespace A { namespace B { void caller() { run(); } } }\n",
            "caller",
            "run",
            true,
        ),
        (
            "anonymous.cpp",
            "namespace { void run() {} }\nvoid caller() { run(); }\n",
            "caller",
            "run",
            true,
        ),
        (
            "conflict.cpp",
            "namespace { void run() {} }\nvoid run() {}\nvoid caller() { run(); }\n",
            "caller",
            "run",
            false,
        ),
        (
            "future.cpp",
            "namespace N { void caller() { run(); } }\nnamespace N { void run() {} }\n",
            "caller",
            "run",
            false,
        ),
        (
            "partial.cs",
            "namespace @N { partial class @C<@T> { static void @Run() {} } }\nnamespace N { partial class C<T> { static void Caller() { Run(); } } }\n",
            "Caller",
            "@Run",
            true,
        ),
        (
            "private.ts",
            "namespace N { function run() {} }\nnamespace N { export function caller() { run(); } }\n",
            "caller",
            "run",
            false,
        ),
        (
            "closure.ts",
            "namespace N { function run() {} export function caller() { run(); } }\nnamespace N { export function unrelated() {} }\n",
            "caller",
            "run",
            true,
        ),
        (
            "owner.cpp",
            "void run(){}\nunion Owner {void run(){}};\nvoid caller(){run();}\n",
            "caller",
            "run",
            true,
        ),
        (
            "owner.kt",
            "fun run()=1\nobject Owner {fun run()=2}\nfun caller(){run()}\n",
            "caller",
            "run",
            true,
        ),
        (
            "owner_enum.zig",
            "fn run() void {}\nconst Owner=enum {value, pub fn run() void {}};\npub fn caller() void {run();}\n",
            "caller",
            "run",
            true,
        ),
        (
            "owner_union.zig",
            "fn run() void {}\nconst Owner=union {value:u8, pub fn run() void {}};\npub fn caller() void {run();}\n",
            "caller",
            "run",
            true,
        ),
        (
            "owner_opaque.zig",
            "fn run() void {}\nconst Owner=opaque {pub fn run() void {}};\npub fn caller() void {run();}\n",
            "caller",
            "run",
            true,
        ),
        (
            "owner.rs",
            "fn run(){}\nstruct Api; impl Api {const run:u8=0;fn caller(){run();}}\n",
            "caller",
            "run",
            true,
        ),
        (
            "owner.java",
            "interface Left {default void run(){}}\ninterface Right {default void run(){} default void caller(){run();}}\n",
            "caller",
            "run",
            true,
        ),
        (
            "constructor.kt",
            "fun run(){}\nclass Api(val run:()->Unit){fun caller(){run()}}\n",
            "caller",
            "run",
            false,
        ),
        (
            "initializer.kt",
            "fun run(){}\nclass Api(run:()->Unit){val value=run();fun caller(){run()}}\n",
            "caller",
            "run",
            true,
        ),
        (
            "owner_while.cpp",
            "using Callback=void(*)(); void run(){}\nvoid caller(){while(auto run=static_cast<Callback>(nullptr)){} run();}\n",
            "caller",
            "run",
            true,
        ),
        (
            "owner_nested.kt",
            "fun run(){}\nclass Outer{\nfun run(){}\nclass Nested{fun caller(){run()}}\n}\n",
            "caller",
            "run",
            true,
        ),
        (
            "late_property.kt",
            "fun run(){}\nclass Api{\nfun caller(){run()}\nval run:()->Unit={}\n}\n",
            "caller",
            "run",
            false,
        ),
        (
            "accessor_field.kt",
            "fun field(){}\nclass Api{val item:Int get(){fun inside(){field()};return 0}}\nfun caller(){field()}\n",
            "inside",
            "field",
            false,
        ),
        (
            "accessor_field.kt",
            "fun field(){}\nclass Api{val item:Int get(){fun inside(){field()};return 0}}\nfun caller(){field()}\n",
            "caller",
            "field",
            true,
        ),
        (
            "accessor_value.cs",
            "using System;class Api{static void value(){} Action Item{set{void inside(){value();}}get{void caller(){value();}return null;}}}\n",
            "inside",
            "value",
            false,
        ),
        (
            "accessor_value.cs",
            "using System;class Api{static void value(){} Action Item{set{void inside(){value();}}get{void caller(){value();}return null;}}}\n",
            "caller",
            "value",
            true,
        ),
        (
            "primary.cs",
            "using System;class Outer{static void run(){}record Api(Action run){void inside(){run();}}static void caller(){run();}}\n",
            "inside",
            "run",
            false,
        ),
        (
            "primary.cs",
            "using System;class Outer{static void run(){}record Api(Action run){void inside(){run();}}static void caller(){run();}}\n",
            "caller",
            "run",
            true,
        ),
        (
            "component.java",
            "class Outer{static void run(){}record Api(Runnable run){void inside(){run();}}static void caller(){run();}}\n",
            "inside",
            "run",
            false,
        ),
        (
            "component.java",
            "class Outer{static void run(){}record Api(Runnable run){void inside(){run();}}static void caller(){run();}}\n",
            "caller",
            "run",
            true,
        ),
        (
            "enum_method.java",
            "class Outer{static void values(){}enum Api{ONE;void inside(){values();}}static void caller(){values();}}\n",
            "inside",
            "values",
            false,
        ),
        (
            "enum_method.java",
            "class Outer{static void values(){}enum Api{ONE;void inside(){values();}}static void caller(){values();}}\n",
            "caller",
            "values",
            true,
        ),
        (
            "collision.cs",
            "class Api{static void caller(){\n{void run(){}\nrun();}\n{void run(){}\nrun();}\n}}\n",
            "caller",
            "run",
            false,
        ),
        (
            "owner_record.java",
            "record Left(){void run(){}}\nrecord Right(){void run(){}void caller(){run();}}\n",
            "caller",
            "run",
            true,
        ),
        (
            "owner_record.cs",
            "record Left{void run(){}}\nrecord Right{void run(){}void caller(){run();}}\n",
            "caller",
            "run",
            true,
        ),
        (
            "owner_record_struct.cs",
            "record struct Left{void run(){}}\nrecord struct Right{void run(){}void caller(){run();}}\n",
            "caller",
            "run",
            true,
        ),
        (
            "owner_union.cpp",
            "union Left{void run(){}};\nunion Right{void run(){}void caller(){run();}};\n",
            "caller",
            "run",
            true,
        ),
        (
            "prototype.cpp",
            "namespace N{void run();}\nnamespace N{void run(){}void caller(){run();}}\n",
            "caller",
            "run",
            true,
        ),
        (
            "out_of_class.cpp",
            "class Api{public:void run();void caller(){run();}};\nvoid Api::run(){}\n",
            "caller",
            "run",
            true,
        ),
        (
            "partial_method.cs",
            "partial class Api{partial void run();}\npartial class Api{partial void run(){}void caller(){run();}}\n",
            "caller",
            "run",
            true,
        ),
        (
            "collision.java",
            "class Outer{void caller(){\n{record Box(){void run(){}void callerLeft(){run();}}}\n{record Box(){void run(){}void callerRight(){run();}}}\n}}\n",
            "callerLeft",
            "run",
            false,
        ),
        (
            "local_function.cs",
            "class Api{static void run(){}static void caller(){void run(){}run();}}\n",
            "caller",
            "run",
            true,
        ),
        (
            "collision_import.rs",
            "mod a{pub struct run{}}\nfn outer(){\n{fn caller(){use crate::a::run;fn run(){}run();}}\n{fn caller(){use crate::a::run;fn run(){}run();}}\n}\n",
            "caller",
            "run",
            false,
        ),
        (
            "mixed_import.rs",
            "mod a{pub struct Run{}}\nfn caller(){use crate::a::Run;fn Run(){}Run();}\n",
            "caller",
            "Run",
            true,
        ),
        (
            "invalid_neighbor.ts",
            "import {helper} from './LeakedIdentity\0one';\nimport './LeakedIdentity\0two';\nimport * as worker from './valid_worker.ts';\nexport function caller(){worker.run();}\n",
            "caller",
            "run",
            true,
        ),
        (
            "invalid_collision.js",
            "import './bad\0identity';\nfunction caller(){\n{function run(){}\nrun();}\n{function run(){}\nrun();}\n}\n",
            "caller",
            "run",
            false,
        ),
    ].into_iter().chain(qualified.iter().map(|(file, source, _, _, expected)| (*file, *source, "caller", "run", *expected))).collect::<Vec<_>>();
    for (file, content, _, _, _) in &cases {
        fs::write(root.join(file), content)?;
    }
    let database = root.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let executable = mcp_contract_executable();
    // Both toggle files exist at init and are edited in each subsequent phase.
    fs::write(
        root.join(CPP_NAMESPACE_FILE),
        "namespace N { void run() {} }\nnamespace N { void caller() { run(); } }\n",
    )?;
    fs::write(
        root.join(TS_NAMESPACE_FILE),
        "namespace N { export function run() {} }\nnamespace N { export function caller() { run(); } }\n",
    )?;
    run_packaged_cli_json(&executable, root, &database, &["init"])?;
    let identity = AtlasStore::open_read_only(&database)?.project_instance_id()?;
    let mut session = McpContractSession::spawn(&executable, root, &database)?;
    let result = (|| -> Result<(), Box<dyn Error>> {
        for present in [true, false, true] {
            fs::write(
                root.join(CPP_NAMESPACE_FILE),
                format!(
                    "namespace N {{ void run() {{}} }}\nnamespace {} {{ void caller() {{ run(); }} }}\n",
                    if present { "N" } else { "Other" }
                ),
            )?;
            fs::write(
                root.join(TS_NAMESPACE_FILE),
                format!(
                    "namespace N {{ {}function run() {{}} }}\nnamespace N {{ export function caller() {{ run(); }} }}\n",
                    if present { "export " } else { "" }
                ),
            )?;
            run_packaged_cli_json(&executable, root, &database, &["watch", "--once"])?;
            for rebuild in [false, true] {
                if rebuild {
                    run_packaged_cli_json(&executable, root, &database, &["symbols", "build"])?;
                }
                let checks = cases
                    .iter()
                    .map(|(file, _, caller, target, expected)| (*file, *caller, *target, *expected))
                    .chain([
                        (CPP_NAMESPACE_FILE, "caller", "run", present),
                        (TS_NAMESPACE_FILE, "caller", "run", present),
                    ]);
                for (file, caller, target, expected) in checks {
                    let qualified_case = qualified.iter().find(|case| case.0 == file);
                    let mut query = vec![
                        "symbols",
                        "relations",
                        "--view",
                        "detailed",
                        "--file",
                        file,
                        "--symbol",
                        caller,
                        "--relation",
                        "calls",
                        "--limit",
                        "10",
                    ];
                    if let Some((_, _, signature, _, _)) = qualified_case {
                        query.extend(["--symbol-signature", *signature]);
                    }
                    let cli = run_packaged_cli_json(&executable, root, &database, &query)?;
                    let text = session.call_tool(
                        "atlas_symbol_relations",
                        &json!({
                            "project_path": root, "view": "detailed", "file": file,
                            "symbol": caller, "relation": "calls", "limit": 10,
                            "symbol_signature": qualified_case.map(|case| case.2),
                        }),
                    )?;
                    let mcp: Value = toon_format::decode_default(&text)?;
                    let target_file = if file == "invalid_neighbor.ts" {
                        "valid_worker.ts"
                    } else {
                        file
                    };
                    let targets = if expected {
                        BTreeSet::from([(target_file.to_string(), target.to_string())])
                    } else {
                        BTreeSet::new()
                    };
                    for response in [cli, mcp] {
                        let rows = response
                            .pointer("/symbol_relations/rows")
                            .and_then(Value::as_array)
                            .ok_or_else(|| io::Error::other("container caller rows missing"))?;
                        let expected_rows = if file == "owner_while.cpp" { 2 } else { 1 };
                        if rows.len() != expected_rows {
                            return Err(io::Error::other(format!(
                                "container call count for {file}: {rows:?}"
                            ))
                            .into());
                        }
                        rust_binding_equal(&rust_binding_targets(rows), &targets)?;
                        if expected && let Some((_, _, _, parent, _)) = qualified_case {
                            for row in rows {
                                rust_binding_equal(
                                    &row["target"]["entity"]["selector"]["symbol"]["parent"],
                                    &json!(parent),
                                )?;
                            }
                        }
                        if expected && (file.starts_with("owner") || file == "local_function.cs") {
                            let parent = if matches!(
                                file,
                                "owner.java"
                                    | "owner_record.java"
                                    | "owner_record.cs"
                                    | "owner_record_struct.cs"
                                    | "owner_union.cpp"
                            ) {
                                json!("Right")
                            } else if file == "local_function.cs" {
                                json!("Api::caller")
                            } else {
                                Value::Null
                            };
                            for row in rows.iter().filter(|row| {
                                row["target"]["entity"]["selector"]["symbol"]["name"] == target
                            }) {
                                rust_binding_equal(
                                    &row["target"]["entity"]["selector"]["symbol"]["parent"],
                                    &parent,
                                )?;
                            }
                        }
                    }
                    let text = session.call_tool(
                        "atlas_file_summary",
                        &json!({"project_path": root, "file": target_file}),
                    )?;
                    let summary: Value = toon_format::decode_default(&text)?;
                    if file == "partial.cs" {
                        rust_binding_equal(&summary["file_summary"]["package"], &json!("@N"))?;
                        let classes = summary["file_summary"]["classes"]
                            .as_array()
                            .ok_or_else(|| io::Error::other("partial classes missing"))?;
                        let parents = classes
                            .iter()
                            .map(|class| (class["name"].as_str(), class["parent"].as_str()))
                            .collect::<BTreeSet<_>>();
                        rust_binding_equal(
                            &parents,
                            &BTreeSet::from([(Some("@C"), Some("@N")), (Some("C"), Some("N"))]),
                        )?;
                    }
                    let callers = ["functions", "methods"]
                        .into_iter()
                        .filter_map(|kind| summary["file_summary"][kind].as_array())
                        .flatten()
                        .find(|function| {
                            function["name"] == target
                                && qualified_case.is_none_or(|case| {
                                    function["parent"].as_str().unwrap_or("")
                                        == case.3.unwrap_or("").rsplit("::").next().unwrap_or("")
                                })
                                && (file != "out_of_class.cpp" || function["parent"] == "Api")
                                && (!matches!(file, "local_function.cs" | "mixed_import.rs")
                                    || function["parent"] == "caller")
                                && (!matches!(
                                    file,
                                    "owner.java"
                                        | "owner_record.java"
                                        | "owner_record.cs"
                                        | "owner_record_struct.cs"
                                        | "owner_union.cpp"
                                ) || function["parent"] == "Right")
                        })
                        .and_then(|function| function["called_by"].as_array())
                        .ok_or_else(|| {
                            io::Error::other(format!(
                                "container summary target missing: {file}: {summary}"
                            ))
                        })?;
                    let reference = format!("{file}::{caller}");
                    if callers.iter().any(|value| value == &reference) != expected {
                        return Err(io::Error::other(format!(
                            "file summary caller {reference} for {target_file}::{target} \
                             (refresh: {present}, full rebuild: {rebuild}): \
                             expected presence {expected}, observed callers {callers:?}",
                        ))
                        .into());
                    }
                    if file == "partial_method.cs" {
                        let methods = summary["file_summary"]["methods"]
                            .as_array()
                            .ok_or("partial method summaries missing")?;
                        let declarations = methods
                            .iter()
                            .filter(|method| method["name"] == target && method["parent"] == "Api")
                            .collect::<Vec<_>>();
                        if declarations.len() != 2
                            || declarations.iter().any(|method| {
                                !method["called_by"].as_array().is_some_and(|callers| {
                                    callers.iter().any(|caller| caller == &reference)
                                })
                            })
                        {
                            return Err(io::Error::other(format!(
                                "the partial declaration and implementation should share the resolved caller: {declarations:?}",
                            ))
                            .into());
                        }
                    }
                }
                for (file, package) in [("module-info.java", "atlas.core"), ("partial.cs", "@N")] {
                    let cli =
                        run_packaged_cli_json(&executable, root, &database, &["summary", file])?;
                    rust_binding_equal(&cli["package"], &json!(package))?;
                    let text = session.call_tool(
                        "atlas_file_summary",
                        &json!({"project_path": root, "file": file}),
                    )?;
                    let mcp: Value = toon_format::decode_default(&text)?;
                    rust_binding_equal(&mcp["file_summary"]["package"], &json!(package))?;
                }
                rust_binding_equal(
                    &AtlasStore::open_read_only(&database)?.project_instance_id()?,
                    &identity,
                )?;
            }
        }
        let before = AtlasStore::open_read_only(&database)?.index_publication()?;
        let noop = run_packaged_cli_json(&executable, root, &database, &["watch", "--once"])?;
        rust_binding_equal(
            &noop.pointer("/last_symbols/parsed").and_then(Value::as_u64),
            &Some(0),
        )?;
        rust_binding_equal(
            &AtlasStore::open_read_only(&database)?.index_publication()?,
            &before,
        )?;
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || session.shutdown())
}

#[test]
fn ecmascript_source_contexts_preserve_cli_mcp_targets_and_host_roles() -> Result<(), Box<dyn Error>>
{
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    fs::write(root.join(".gitignore"), ".projectatlas/\n")?;
    fs::write(
        root.join(ECMASCRIPT_WORKER_FILE_NAME),
        "export function run(){}\n",
    )?;
    let mut cases = Vec::new();
    for extension in ["js", "ts", "tsx"] {
        for name in ["eval", "arguments", "await", "yield", "interface"] {
            let file = format!("loose_{name}.{extension}");
            cases.push((
                file.clone(),
                format!("function {name}(){{}} const caller=()=>{name}();\n"),
                file,
                name.to_string(),
                true,
            ));
        }
    }
    for (file, source, target, present) in [
        (
            "strict_reference.js",
            "function eval(){} function caller(){'use strict';eval();}",
            "eval",
            true,
        ),
        (
            "strict_binding.js",
            "function eval(){'use strict';} function caller(){eval();}",
            "eval",
            false,
        ),
        (
            "implicit_arguments.js",
            "function arguments(){} function caller(){arguments();}",
            "arguments",
            false,
        ),
        (
            "module_binding.js",
            "export {}; function eval(){} function caller(){eval();}",
            "eval",
            false,
        ),
        (
            "classic_globals.html",
            "<script>function run(){}</script><script type=module>function caller(){run();}</script>",
            "run",
            true,
        ),
        (
            "module_isolation.html",
            "<script type=module>function run(){}</script><script>function caller(){run();}</script>",
            "run",
            false,
        ),
        (
            "module_siblings.html",
            "<script type=module>function run(){}</script><script type=module>function caller(){run();}</script>",
            "run",
            false,
        ),
        (
            "classic_typescript.html",
            "<script lang=ts>function run(){}</script><script lang=ts>function caller(){run();}</script>",
            "run",
            true,
        ),
        (
            "normal_setup.vue",
            "<script>function run(){}</script><script setup>function caller(){run();}</script>",
            "run",
            true,
        ),
        (
            "setup_normal.vue",
            "<script>function caller(){run();}</script><script setup>function run(){}</script>",
            "run",
            false,
        ),
        (
            "module_instance.svelte",
            "<script module>function run(){}</script><script>function caller(){run();}</script>",
            "run",
            true,
        ),
        (
            "instance_module.svelte",
            "<script module>function caller(){run();}</script><script>function run(){}</script>",
            "run",
            false,
        ),
        (
            "duplicate_normal.vue",
            "<script>function run(){}</script><script>function caller(){run();}</script>",
            "run",
            false,
        ),
        (
            "duplicate_module.svelte",
            "<script module>function run(){}</script><script module>function caller(){run();}</script>",
            "run",
            false,
        ),
    ] {
        cases.push((
            file.to_string(),
            source.to_string(),
            file.to_string(),
            target.to_string(),
            present,
        ));
    }
    for (file, source, present) in [
        (
            "classic_import.html",
            "<script>import {run} from './worker.js'; function caller(){run();}</script>",
            false,
        ),
        (
            "module_import.html",
            "<script type=module>import {run} from './worker.js'; function caller(){run();}</script>",
            true,
        ),
        (
            "module_setup_import.vue",
            "<script>function caller(){run();}</script><script setup>import {run} from './worker.js';</script>",
            true,
        ),
        (
            "module_instance_import.svelte",
            "<script module>function caller(){run();}</script><script>import {run} from './worker.js';</script>",
            true,
        ),
        (
            "commonjs_import.cjs",
            "import {run} from './worker.js'; function caller(){run();}",
            false,
        ),
        (
            "typed_module_import.ts",
            "import {run} from './worker.js'; function caller(){run();}",
            true,
        ),
    ] {
        cases.push((
            file.to_string(),
            source.to_string(),
            "worker.js".to_string(),
            "run".to_string(),
            present,
        ));
    }
    for (target_file, attributes, present) in [
        ("normal_target.vue", "", true),
        ("setup_target.vue", "setup", false),
        ("module_target.svelte", "module", true),
        ("instance_target.svelte", "", false),
        ("module_target.html", "type=module", true),
        ("classic_target.html", "", false),
        (
            "conflicting_target.svelte",
            "context=instance context=module",
            false,
        ),
    ] {
        fs::write(
            root.join(target_file),
            format!("<script {attributes}>export function run(){{}}</script>"),
        )?;
        let file = format!("consumer_{}.js", target_file.replace('.', "_"));
        cases.push((
            file,
            format!("import {{run}} from './{target_file}'; function caller(){{run();}}"),
            target_file.to_string(),
            "run".to_string(),
            present,
        ));
    }
    for (file, source, ..) in &cases {
        fs::write(root.join(file), source)?;
    }
    let mut field_cases = Vec::new();
    for (extension, open, close) in [
        ("js", "", ""),
        ("ts", "", ""),
        ("tsx", "", ""),
        ("html", "<script>", "</script>"),
        ("htm", "<script type=module>", "</script>"),
        ("vue", "<script lang=ts>", "</script>"),
        ("svelte", "<script>", "</script>"),
    ] {
        for (kind, member, present) in [
            ("instance", "value = run()", true),
            ("static", "static value = run()", false),
            ("computed", "[run()] = 0", false),
            ("capture", "value=(run=unknown)", false),
        ] {
            let file = format!("field_{kind}.{extension}");
            let source = format!("{open}class Api {{ {member}; }} const run = () => {{}};{close}");
            let source = if kind == "capture" {
                format!(
                    "{open}class Mutator {{value=(run=unknown);}} let run=()=>{{}}; class Api {{value=run();}}{close}"
                )
            } else {
                source
            };
            fs::write(root.join(&file), &source)?;
            field_cases.push((file, source, present));
        }
    }
    let database = root.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let executable = mcp_contract_executable();
    run_packaged_cli_json(&executable, root, &database, &["init"])?;
    let identity = AtlasStore::open_read_only(&database)?.project_instance_id()?;
    let mut session = McpContractSession::spawn(&executable, root, &database)?;
    let result = (|| -> Result<(), Box<dyn Error>> {
        for phase in 0..3 {
            if phase == 1 {
                let (file, source, _, _, present) = &mut cases[0];
                source.push_str("\nexport {};\n");
                fs::write(root.join(file), source)?;
                *present = false;
                let (file, source, present) = &mut field_cases[0];
                *source = source.replace("value = run()", "static value = run()");
                *present = false;
                fs::write(root.join(file), source)?;
                run_packaged_cli_json(&executable, root, &database, &["watch", "--once"])?;
            } else if phase == 2 {
                run_packaged_cli_json(&executable, root, &database, &["symbols", "build"])?;
            }
            for (file, _, target_file, target, present) in &cases {
                let cli = run_packaged_cli_json(
                    &executable,
                    root,
                    &database,
                    &[
                        "symbols",
                        "relations",
                        "--view",
                        "detailed",
                        "--file",
                        file,
                        "--symbol",
                        "caller",
                        "--relation",
                        "calls",
                        "--limit",
                        "10",
                    ],
                )?;
                let text = session.call_tool(
                    "atlas_symbol_relations",
                    &json!({
                        "project_path": root, "view": "detailed", "file": file,
                        "symbol": "caller", "relation": "calls", "limit": 10,
                    }),
                )?;
                let mcp: Value = toon_format::decode_default(&text)?;
                let expected = if *present {
                    BTreeSet::from([(target_file.clone(), target.clone())])
                } else {
                    BTreeSet::new()
                };
                for response in [cli, mcp] {
                    let rows = response
                        .pointer("/symbol_relations/rows")
                        .and_then(Value::as_array)
                        .ok_or_else(|| {
                            io::Error::other(format!("source context caller rows missing: {file}"))
                        })?;
                    if rows.len() != 1 || rust_binding_targets(rows) != expected {
                        return Err(io::Error::other(format!("source context targets differ: phase={phase} file={file} expected={expected:?} rows={rows:?}")).into());
                    }
                }
                let cli_summary =
                    run_packaged_cli_json(&executable, root, &database, &["summary", target_file])?;
                let text = session.call_tool(
                    "atlas_file_summary",
                    &json!({"project_path": root, "file": target_file}),
                )?;
                let mcp_summary: Value = toon_format::decode_default(&text)?;
                for summary in [
                    &cli_summary,
                    mcp_summary.get("file_summary").ok_or_else(|| {
                        io::Error::other("MCP source context summary envelope missing")
                    })?,
                ] {
                    let function =
                        summary
                            .get("functions")
                            .and_then(Value::as_array)
                            .and_then(|functions| {
                                functions
                                    .iter()
                                    .find(|function| function["name"] == *target)
                            });
                    // Conflicting host attributes can exclude the whole region;
                    // absence is valid only for this deliberately unadmitted case.
                    if function.is_none() && target_file == "conflicting_target.svelte" && !present
                    {
                        continue;
                    }
                    let callers = function
                        .and_then(|function| function["called_by"].as_array())
                        .ok_or_else(|| {
                            io::Error::other(format!(
                                "source context target summary missing: {target_file}::{target}"
                            ))
                        })?;
                    rust_binding_equal(
                        &callers
                            .iter()
                            .any(|value| value == &format!("{file}::caller")),
                        present,
                    )?;
                }
            }
            for (file, _, present) in &field_cases {
                let cli = run_packaged_cli_json(
                    &executable,
                    root,
                    &database,
                    &[
                        "symbols",
                        "relations",
                        "--view",
                        "detailed",
                        "--file",
                        file,
                        "--relation",
                        "calls",
                        "--limit",
                        "10",
                    ],
                )?;
                let text = session.call_tool("atlas_symbol_relations",
                    &json!({"project_path":root,"view":"detailed","file":file,"relation":"calls","limit":10}))?;
                let mcp: Value = toon_format::decode_default(&text)?;
                let expected = if *present {
                    BTreeSet::from([(file.clone(), "run".to_string())])
                } else {
                    BTreeSet::new()
                };
                for response in [cli, mcp] {
                    let rows = response
                        .pointer("/symbol_relations/rows")
                        .and_then(Value::as_array)
                        .ok_or_else(|| io::Error::other("field caller rows missing"))?;
                    rust_binding_equal(&rows.len(), &1)?;
                    rust_binding_equal(&rust_binding_targets(rows), &expected)?;
                }
                let cli = run_packaged_cli_json(&executable, root, &database, &["summary", file])?;
                let text = session.call_tool(
                    "atlas_file_summary",
                    &json!({"project_path":root,"file":file}),
                )?;
                let mcp: Value = toon_format::decode_default(&text)?;
                for summary in [&cli, &mcp["file_summary"]] {
                    let callers = summary["functions"]
                        .as_array()
                        .and_then(|functions| {
                            functions.iter().find(|function| function["name"] == "run")
                        })
                        .and_then(|function| function["called_by"].as_array())
                        .ok_or_else(|| io::Error::other("field target summary missing"))?;
                    rust_binding_equal(&!callers.is_empty(), present)?;
                }
            }
        }
        rust_binding_equal(
            &AtlasStore::open_read_only(&database)?.project_instance_id()?,
            &identity,
        )?;
        let before = AtlasStore::open_read_only(&database)?.index_publication()?;
        let noop = run_packaged_cli_json(&executable, root, &database, &["watch", "--once"])?;
        rust_binding_equal(
            &noop.pointer("/last_symbols/parsed").and_then(Value::as_u64),
            &Some(0),
        )?;
        rust_binding_equal(
            &AtlasStore::open_read_only(&database)?.index_publication()?,
            &before,
        )?;
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || session.shutdown())
}

#[test]
fn lexical_capacity_preserves_navigation_and_repairs_after_source_reduction()
-> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    fs::write(root.join(".gitignore"), ".projectatlas/\n")?;
    fs::write(
        root.join(ECMASCRIPT_WORKER_FILE_NAME),
        "export function run() {}\n",
    )?;
    let source = "import {run as launch} from './worker.js'; function caller(){launch();}\n";
    for index in 0..4 {
        fs::write(
            root.join(format!("main_{index}.js")),
            format!("{source}{}", "{} ".repeat(50_000)),
        )?;
    }
    let database = root.join(ATLAS_DIR_NAME).join("projectatlas.db");
    let executable = mcp_contract_executable();
    run_packaged_cli_json(&executable, root, &database, &["init"])?;
    let identity = AtlasStore::open_read_only(&database)?.project_instance_id()?;
    let mut session = McpContractSession::spawn(&executable, root, &database)?;
    let result = (|| -> Result<(), Box<dyn Error>> {
        for reduced in [false, true] {
            if reduced {
                for index in 0..4 {
                    fs::write(root.join(format!("main_{index}.js")), source)?;
                }
                run_packaged_cli_json(&executable, root, &database, &["watch", "--once"])?;
            }
            let slice = run_packaged_cli_json(
                &executable,
                root,
                &database,
                &["slice", "main_0.js", "--start-line", "1", "--end-line", "1"],
            )?;
            rust_binding_require(
                slice.to_string().contains("function caller"),
                "capacity refusal lost exact source navigation",
            )?;
            let text = session.call_tool(
                "atlas_symbol_relations",
                &json!({
                    "project_path": root, "view": "detailed", "file": "main_0.js",
                    "symbol": "caller", "relation": "calls", "limit": 10
                }),
            )?;
            let response: Value = toon_format::decode_default(&text)?;
            let rows = response
                .pointer("/symbol_relations/rows")
                .and_then(Value::as_array)
                .ok_or_else(|| io::Error::other("capacity regression omitted raw MCP call rows"))?;
            rust_binding_equal(&rows.len(), &1)?;
            if reduced {
                rust_binding_equal(
                    &rust_binding_targets(rows),
                    &BTreeSet::from([("worker.js".to_string(), "run".to_string())]),
                )?;
                assert_summary_called_by(root, &database, "worker.js", "run", "main_0.js::caller")?;
            } else {
                rust_binding_unresolved(rows);
            }
            rust_binding_equal(
                &AtlasStore::open_read_only(&database)?.project_instance_id()?,
                &identity,
            )?;
        }
        let before = AtlasStore::open_read_only(&database)?.index_publication()?;
        let noop = run_packaged_cli_json(&executable, root, &database, &["watch", "--once"])?;
        rust_binding_equal(
            &noop.pointer("/last_symbols/parsed").and_then(Value::as_u64),
            &Some(0),
        )?;
        rust_binding_equal(
            &AtlasStore::open_read_only(&database)?.index_publication()?,
            &before,
        )?;
        Ok(())
    })();
    complete_mcp_test_after_shutdown(result, || session.shutdown())
}

#[test]
fn same_line_call_occurrences_keep_exact_ranges_after_refresh_and_rebuild()
-> Result<(), Box<dyn Error>> {
    /// Read the deduplicated call edge while retaining each admitted source site.
    fn occurrences(root: &Path) -> Result<Vec<Value>, Box<dyn Error>> {
        let response = rust_binding_atlas(
            root,
            &[
                "symbols",
                "relations",
                "--view",
                "detailed",
                "--file",
                RUST_LIBRARY_PATH,
                "--symbol",
                "caller",
                "--relation",
                "calls",
                "--include-occurrences",
                "--occurrence-limit",
                "300",
                "--occurrence-total-limit",
                "300",
                "--output-bytes",
                "1048576",
                "--limit",
                "10",
            ],
        )?;
        let rows = response
            .pointer("/symbol_relations/rows")
            .and_then(Value::as_array)
            .ok_or_else(|| io::Error::other("missing occurrence rows"))?;
        rust_binding_require(
            rows.len() == 1,
            "same-target calls lost logical deduplication",
        )?;
        let row = &rows[0];
        rust_binding_require(
            row.pointer("/relation/resolution/status")
                .and_then(Value::as_str)
                == Some("resolved")
                && row
                    .pointer("/target/entity/selector/symbol/name")
                    .and_then(Value::as_str)
                    == Some("target")
                && row.get("occurrences_truncated").and_then(Value::as_bool) == Some(false),
            &format!("{row:?}"),
        )?;
        Ok(row
            .get("occurrences")
            .and_then(Value::as_array)
            .ok_or_else(|| io::Error::other("missing source occurrences"))?
            .clone())
    }
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    rust_binding_project(root, "2024")?;
    let mut source = "pub fn target() {}\n".to_string();
    for alias in 0..256 {
        writeln!(source, "use crate::target as alias{alias};")?;
    }
    let mut caller = "fn caller(){let _=\"💡π\";target();".to_string();
    for alias in 0..256 {
        write!(caller, "alias{alias}();")?;
    }
    caller.push_str("}\n");
    let first_column = caller[..caller
        .find("target();")
        .ok_or_else(|| io::Error::other("missing first call fixture"))?]
        .chars()
        .count();
    source.push_str(&caller);
    fs::write(root.join(RUST_LIBRARY_PATH), &source)?;
    rust_binding_atlas(root, &["init"])?;
    let initial = occurrences(root)?;
    rust_binding_equal(&initial.len(), &257)?;
    rust_binding_equal(
        &initial[0]
            .pointer("/span/start_column")
            .and_then(Value::as_u64),
        &Some(first_column as u64),
    )?;
    rust_binding_require(
        initial.windows(2).all(|pair| {
            pair[0]
                .pointer("/span/start_column")
                .and_then(Value::as_u64)
                < pair[1]
                    .pointer("/span/start_column")
                    .and_then(Value::as_u64)
        }),
        "distinct same-line sites lost source order",
    )?;
    fs::write(
        root.join(RUST_LIBRARY_PATH),
        source.replace("💡π", "💡π追加"),
    )?;
    rust_binding_atlas(root, &["watch", "--once"])?;
    let incremental = occurrences(root)?;
    rust_binding_equal(&incremental.len(), &257)?;
    rust_binding_equal(
        &incremental[0]
            .pointer("/span/start_column")
            .and_then(Value::as_u64),
        &Some(first_column as u64 + 2),
    )?;
    rust_binding_atlas(root, &["symbols", "build"])?;
    let rebuilt = occurrences(root)?;
    let spans = |rows: &[Value]| {
        rows.iter()
            .map(|row| row.get("span").cloned())
            .collect::<Vec<_>>()
    };
    rust_binding_equal(&spans(&incremental), &spans(&rebuilt))?;
    let db = root.join(ATLAS_DIR_NAME).join("projectatlas.db");
    assert_summary_called_by(root, &db, RUST_LIBRARY_PATH, "target", "src/lib.rs::caller")?;
    let before_noop = AtlasStore::open_read_only(&db)?.index_publication()?;
    let noop = rust_binding_atlas(root, &["watch", "--once"])?;
    rust_binding_equal(
        &noop.pointer("/last_symbols/parsed").and_then(Value::as_u64),
        &Some(0),
    )?;
    rust_binding_equal(
        &AtlasStore::open_read_only(&db)?.index_publication()?,
        &before_noop,
    )?;
    Ok(())
}
