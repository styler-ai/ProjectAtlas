//! Read a single pinned, verified graph snapshot through the CLI service adapters.

use crate::{
    AtlasStore, CliError, CodeSliceBudget, ConfidenceClass, ContentSelection,
    DetailedRelationBudget, DetailedRelationQuery, GraphLimits, IndexWorkControl, IndexWorkStage,
    RelationAnchor, RelationDirection, RelationResolutionFilter, SymbolSliceSelector,
    classified_ranked_file_nodes_with_reasons, load_detailed_relation_page,
    parse_coverage_relation, read_indexed_code_slice_from_source_bounded_with_selection,
    read_indexed_file_content, read_symbol_slice_from_source_bounded_with_selection,
    render_classified_ranked_file_rows, validated_indexed_file_key,
};
use serde::Deserialize;
use serde_json::json;
use std::path::Path;

use super::Checkout;

/// Limit the complete response, including the snapshot identifier and cursor.
const OUTPUT: u32 = 256 * 1024;

/// All requests after discovery bind to the exact structural and authored revisions.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Request {
    /// Resolve file names and approved purposes through the existing ranked file funnel.
    Find {
        /// Bounded path or purpose query.
        query: String,
        /// Admitted file classifications.
        selection: ContentSelection,
    },
    /// Expand one exact file or symbol. Direction and classification are explicit.
    Graph {
        /// Request service-owned communities instead of a detailed page.
        #[serde(default)]
        communities: bool,
        /// Opaque project, generation and purpose binding.
        snapshot: String,
        /// Exact file or declaration selected by the user.
        anchor: RelationAnchor,
        /// Traversal orientation from the anchor.
        direction: RelationDirection,
        /// Admitted file classifications.
        selection: ContentSelection,
        /// Optional service relation family.
        relation: Option<String>,
        /// One or two hops.
        depth: u32,
        /// Opaque service continuation for this query.
        cursor: Option<String>,
    },
    /// Inspect a bounded range of one verified source or document.
    Slice {
        /// Opaque project, generation and purpose binding.
        snapshot: String,
        /// Exact file or declaration selected by the user.
        anchor: RelationAnchor,
        /// First requested file line, one-based.
        line: usize,
    },
}

/// Construct an error without exposing local filesystem details.
fn invalid(message: &str) -> CliError {
    CliError::InvalidInput(message.into())
}

/// Read-only access never triggers the normal agent path's automatic repair.
pub(super) fn read(
    checkout: &Checkout,
    request: &Request,
    control: &IndexWorkControl,
) -> Result<String, CliError> {
    let read = checkout.observations.with_observed_current_read(
        &checkout.db,
        &checkout.root,
        checkout.config.as_deref(),
        control,
        |store, _stamp| {
            if store.project_instance_id()? != Some(checkout.project) {
                return Err(invalid("wrong_checkout"));
            }
            let generation = store
                .repository_graph_generation()?
                .ok_or_else(|| invalid("missing_index"))?;
            let revision = store.authored_purpose_revision()?;
            let binding = serde_json::to_vec(&(checkout.project, generation, revision))?;
            let id = blake3::hash(&binding).to_hex().to_string();
            let output = project(store, request, &id, checkout, control)?;
            control.check(IndexWorkStage::ScanFinalization)?;
            if output.len() > OUTPUT as usize {
                return Err(invalid("output_limit"));
            }
            Ok(output)
        },
    )?;
    Ok(read.value)
}

/// Preserve the service-owned graph representation and continuation, including empty pages.
fn project(
    store: &AtlasStore,
    request: &Request,
    id: &str,
    checkout: &Checkout,
    control: &IndexWorkControl,
) -> Result<String, CliError> {
    match request {
        Request::Graph { snapshot, .. } | Request::Slice { snapshot, .. } if snapshot != id => {
            return Err(invalid("stale_snapshot"));
        }
        _ => {}
    }
    match request {
        Request::Find { query, selection } => {
            if query.len() > 256 || query.split_whitespace().count() > 8 {
                return Err(invalid("query_limit"));
            }
            let matches = store.with_navigation_read_control(control, || {
                classified_ranked_file_nodes_with_reasons(
                    store, query, None, None, 13, false, *selection,
                )
            })?;
            let rows = render_classified_ranked_file_rows(&matches[..matches.len().min(12)]);
            Ok(serde_json::to_string(&json!({
                "checkout": checkout.root.file_name().and_then(|n| n.to_str()),
                "project_path": checkout.root.to_str().ok_or_else(||invalid("non_utf8_root"))?,
                "project":checkout.project, "snapshot":id, "files":rows, "truncated":matches.len()>12,
            }))?)
        }
        Request::Graph {
            communities,
            anchor,
            direction,
            selection,
            relation,
            depth,
            cursor,
            ..
        } => {
            if !(1..=2).contains(depth) {
                return Err(invalid("depth_limit"));
            }
            let limits = GraphLimits::new(24, 4, *depth, OUTPUT)
                .map_err(|_error| invalid("invalid_limit"))?;
            let query = DetailedRelationQuery {
                anchor: anchor.clone(),
                direction: *direction,
                relation: relation
                    .as_deref()
                    .map(parse_coverage_relation)
                    .transpose()?,
                minimum_confidence: ConfidenceClass::Low,
                resolution: RelationResolutionFilter::Any,
                include_occurrences: true,
                content_selection: *selection,
                budget: DetailedRelationBudget::from_graph_limits(limits).with_aggregate_limits(
                    // Inspect at most a page before returning a continuation. A larger
                    // frontier could exhaust the node budget before projecting any rows.
                    Some(24),
                    Some(50),
                    Some(50),
                    None,
                    None,
                    Some(2000),
                )?,
                cursor: cursor.clone(),
            };
            if *communities {
                let analysis = crate::RelationAnalysisQuery {
                    relations: query,
                    mode: crate::RelationAnalysisMode::Architecture,
                    trace_target: None,
                    vcs: None,
                    include_communities: true,
                    include_cycles: false,
                    include_dead_code: false,
                    entrypoint_profile: None,
                };
                let draft = crate::load_relation_analysis(store, &analysis, Some(control))?;
                let (_, output) =
                    draft.fit_output(|report, control| -> Result<String, CliError> {
                        control.check(IndexWorkStage::ScanFinalization)?;
                        Ok(serde_json::to_string(
                            &json!({"snapshot":id,"analysis":report}),
                        )?)
                    })?;
                return Ok(output);
            }
            let draft = load_detailed_relation_page(store, &query, Some(control))?;
            let (_, output) =
                draft.fit_output(Some(control), |page| -> Result<String, CliError> {
                    Ok(serde_json::to_string(
                        &json!({"snapshot":id, "graph":page}),
                    )?)
                })?;
            Ok(output)
        }
        Request::Slice { anchor, line, .. } => {
            if *line == 0 {
                return Err(invalid("invalid_line"));
            }
            let file = match anchor {
                RelationAnchor::File { file } | RelationAnchor::Symbol { file, .. } => file,
            };
            let path = Path::new(file.as_str());
            let key = validated_indexed_file_key(store, path)?;
            control.check(IndexWorkStage::SourceMetadata)?;
            let content = read_indexed_file_content(store, &key)?;
            control.check(IndexWorkStage::SourceHash)?;
            let budget = CodeSliceBudget::new(32 * 1024)?;
            let draft = match anchor {
                RelationAnchor::File { .. } => {
                    read_indexed_code_slice_from_source_bounded_with_selection(
                        store,
                        path,
                        *line,
                        Some(line.saturating_add(39)),
                        &content,
                        budget,
                        ContentSelection::Both,
                    )?
                }
                RelationAnchor::Symbol {
                    name,
                    symbol_kind,
                    parent,
                    signature,
                    ..
                } => read_symbol_slice_from_source_bounded_with_selection(
                    store,
                    path,
                    &SymbolSliceSelector {
                        name,
                        kind: symbol_kind.map(|kind| kind.to_string()).as_deref(),
                        parent: parent.as_deref(),
                        signature: signature.as_deref(),
                        line: None,
                    },
                    &content,
                    budget,
                    ContentSelection::Both,
                )?,
            };
            draft.fit_output(|slice| {
                Ok(serde_json::to_string(
                    &json!({"snapshot":id,"slice":slice}),
                )?)
            })
        }
    }
}
