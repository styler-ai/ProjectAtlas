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
    /// Read bounded navigation leads for an unmapped checkout.
    StartingPoints {
        /// The exact structural and purpose revision selected in the workspace.
        snapshot: String,
    },
    /// Read a bounded repository network at one verified revision.
    Network {
        /// Worktree revision selected in the live workspace.
        snapshot: String,
        /// Admitted file classifications.
        selection: ContentSelection,
    },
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
        /// Request exact assignment focus eligibility for a dependency map.
        #[serde(default)]
        map: bool,
        /// Traversal orientation from the anchor.
        direction: RelationDirection,
        /// Admitted file classifications.
        selection: ContentSelection,
        /// Optional service relation family.
        relation: Option<String>,
        /// Up to four cursor-bound levels for a local graph. Other projections keep their own bound.
        depth: u32,
        /// Opaque service continuation for this query.
        cursor: Option<String>,
    },
    /// Check one exact declaration for the live Architecture Monitor.
    Usage {
        /// Exact project, generation and purpose binding.
        snapshot: String,
        /// The inspected declaration, independent of graph filters.
        anchor: RelationAnchor,
    },
    /// Inspect a bounded range of one verified source or document.
    Slice {
        /// Opaque project, generation and purpose binding.
        snapshot: String,
        /// Exact file or declaration selected by the user.
        anchor: RelationAnchor,
        /// Optional exact declaration in an admitted infrastructure view.
        resource: Option<String>,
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
            checkout.verify_store(store)?;
            let id = snapshot_id(store, checkout)?;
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
        Request::StartingPoints { snapshot }
        | Request::Network { snapshot, .. }
        | Request::Graph { snapshot, .. }
        | Request::Usage { snapshot, .. }
        | Request::Slice { snapshot, .. }
            if snapshot != id =>
        {
            return Err(invalid("stale_snapshot"));
        }
        _ => {}
    }
    match request {
        Request::Usage { anchor, .. } => {
            let result = projectatlas_service::declaration_usage(
                store,
                anchor.clone(),
                relation_budget(1)?,
                Some(control),
            )?;
            Ok(serde_json::to_string(&result.map(|finding| {
                json!({
                    "status": finding.status, "summary": finding.summary,
                })
            }))?)
        }
        Request::StartingPoints { .. } => {
            use projectatlas_core::language::ContentClassification::{Documentation, Source};
            use projectatlas_service::architecture::starting_points;
            let (source, documents) = store.with_navigation_read_control(control, || {
                Ok::<_, CliError>((
                    starting_points(store, Source)?,
                    starting_points(store, Documentation)?,
                ))
            })?;
            Ok(serde_json::to_string(&json!({
                "snapshot":id,"source":source,"documents":documents,
            }))?)
        }
        Request::Network { selection, .. } => {
            let network = projectatlas_service::network::overview(store, *selection, control)?;
            Ok(serde_json::to_string(&json!({
                "snapshot":id,"network":network,"checkout":checkout.name(),
                "project":checkout.project,
                "project_path":checkout.root.to_str().ok_or_else(||invalid("non_utf8_root"))?,
            }))?)
        }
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
                "checkout": checkout.name(),
                "project_path": checkout.root.to_str().ok_or_else(||invalid("non_utf8_root"))?,
                "project":checkout.project, "snapshot":id, "files":rows, "truncated":matches.len()>12,
            }))?)
        }
        Request::Graph {
            communities,
            anchor,
            map,
            direction,
            selection,
            relation,
            depth,
            cursor,
            ..
        } => {
            if !(1..=4).contains(depth) || ((*map || *communities) && *depth > 2) {
                return Err(invalid("depth_limit"));
            }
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
                budget: relation_budget(*depth)?,
                cursor: cursor.clone(),
            };
            if *communities {
                if *map {
                    return Err(invalid("conflicting_graph_views"));
                }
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
                            &json!({"snapshot":id,"analysis":report,
                                "checkout":checkout.name(),
                                "project":checkout.project,
                                "project_path":checkout.root.to_str().ok_or_else(||invalid("non_utf8_root"))?,
                            }),
                        )?)
                    })?;
                return Ok(output);
            }
            let draft = load_detailed_relation_page(store, &query, Some(control))?;
            let mut eligibility = Vec::new();
            let mut links = None;
            let (_, output) =
                draft.fit_output(Some(control), |page| -> Result<String, CliError> {
                    // The service fits the full report first, then shorter prefixes.
                    // Never re-query symbol rows when it shrinks a page.
                    if *map && eligibility.is_empty() {
                        eligibility = focus_eligibility(store, page, control)?;
                    }
                    if !*map && links.is_none() {
                        links = Some(projectatlas_service::network::local_links(store, page, control)?);
                    }
                    Ok(serde_json::to_string(
                        &json!({"snapshot":id, "graph":page, "links":links,
                            "focus":eligibility.get(..=page.rows.len()),
                            "checkout":checkout.name(),
                            "project":checkout.project,
                            "project_path":checkout.root.to_str().ok_or_else(||invalid("non_utf8_root"))?,
                        }),
                    )?)
                })?;
            Ok(output)
        }
        Request::Slice {
            anchor,
            line,
            resource,
            ..
        } => {
            if *line == 0 {
                return Err(invalid("invalid_line"));
            }
            let file = match anchor {
                RelationAnchor::File { file } | RelationAnchor::Symbol { file, .. } => file,
            };
            let (last, selection) = if let Some(resource) = resource {
                let end =
                    super::live::declaration_end(checkout, id, file.as_str(), resource, *line)
                        .ok_or_else(|| invalid("stale_snapshot"))?;
                (
                    end.min(line.saturating_add(39)),
                    ContentSelection::UnspecifiedLegacy,
                )
            } else {
                (line.saturating_add(39), ContentSelection::Both)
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
                        Some(last),
                        &content,
                        budget,
                        selection,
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

/// Bound graph exploration and declaration checks to the same read budget.
fn relation_budget(depth: u32) -> Result<DetailedRelationBudget, CliError> {
    let limits =
        GraphLimits::new(24, 4, depth, OUTPUT).map_err(|_error| invalid("invalid_limit"))?;
    Ok(
        DetailedRelationBudget::from_graph_limits(limits).with_aggregate_limits(
            // Inspect at most a page before returning a continuation. A larger
            // frontier could exhaust the node budget before projecting any rows.
            Some(24),
            Some(50),
            Some(50),
            None,
            None,
            Some(2000),
        )?,
    )
}

/// Use one revision for graph requests and architecture links.
pub(super) fn snapshot_id(store: &AtlasStore, checkout: &Checkout) -> Result<String, CliError> {
    let generation = store
        .repository_graph_generation()?
        .ok_or_else(|| invalid("missing_index"))?;
    snapshot_at(store, checkout, generation)
}

/// Check a prior graph against the same project's current purpose revision.
pub(super) fn snapshot_at(
    store: &AtlasStore,
    checkout: &Checkout,
    generation: projectatlas_core::IndexGeneration,
) -> Result<String, CliError> {
    let revision = store.authored_purpose_revision()?;
    let binding = serde_json::to_vec(&(checkout.project, generation, revision))?;
    Ok(blake3::hash(&binding).to_hex().to_string())
}

/// Match unqualified activity only to a unique indexed declaration. A
/// qualified graph selector on its own cannot disambiguate a host event.
fn focus_eligibility(
    store: &AtlasStore,
    page: &projectatlas_service::DetailedRelationReport,
    control: &IndexWorkControl,
) -> Result<Vec<bool>, CliError> {
    use projectatlas_core::graph::EntitySelector;
    let selectors = std::iter::once(Some(&page.anchor))
        .chain(page.rows.iter().map(|row| row.target.as_ref()))
        .map(|node| node.map(|n| n.entity.selector()));
    let paths = selectors
        .clone()
        .filter_map(|s| match s {
            Some(EntitySelector::Symbol { symbol }) => Some(symbol.file.as_str().to_owned()),
            _ => None,
        })
        .collect::<Vec<_>>();
    let batch = store.load_symbols_for_paths_bounded(
        &paths,
        projectatlas_db::SymbolBatchReadBudget::new(64, 4096, 4 * 1024 * 1024)?,
        Some(control),
    )?;
    Ok(selectors
        .map(|s| match s {
            Some(EntitySelector::File { .. }) => true,
            Some(EntitySelector::Symbol { symbol }) if !batch.truncated => {
                let mut rows = batch
                    .rows
                    .iter()
                    .filter(|r| r.path == symbol.file.as_str() && r.name == symbol.name.as_str());
                rows.next().is_some_and(|r| {
                    r.kind == symbol.kind
                        && r.parent.as_deref()
                            == symbol
                                .parent
                                .as_ref()
                                .map(projectatlas_core::graph::GraphIdentityText::as_str)
                        && r.signature == symbol.signature.as_str()
                }) && rows.next().is_none()
            }
            _ => false,
        })
        .collect())
}
