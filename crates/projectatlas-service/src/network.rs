//! A bounded view of actual file connections in one verified publication.
//! The caller owns the read snapshot, cancellation and response limit.

use crate::{ServiceResult, file_content_classifications_by_path, relations::classification_path};
use projectatlas_core::graph::{
    GraphContractError, GraphRelationKind, LogicalRelation, RelationOccurrence, SourceSpan,
};
use projectatlas_core::language::{ContentClassification, ContentSelection};
use projectatlas_core::symbols::RelationKind;
use projectatlas_core::{IndexWorkControl, IndexWorkStage};
use projectatlas_db::{
    AtlasStore, DbError, DbResult, RepositoryGraphPage, RepositoryGraphReadBudget,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Keep independent files visible without streaming the entire repository.
const FILES: u32 = 96;
/// Each family has a separate allowance so calls cannot crowd out documentation.
const FAMILY: u32 = 96;
/// Keep evidence inside one bounded occurrence batch.
const RELATIONS: u32 = 192;

/// Limit raw database work independently of the final response. A missing
/// batch means only the optional source spans exceeded the read budget.
fn occurrences(
    store: &AtlasStore,
    edges: &[LogicalRelation],
    limit: u32,
    bytes: u64,
    control: &IndexWorkControl,
) -> DbResult<Option<Vec<RepositoryGraphPage<RelationOccurrence>>>> {
    let rows = RELATIONS * limit;
    let budget = RepositoryGraphReadBudget::new(RELATIONS, rows, bytes, 1, rows)?;
    match store.repository_graph_occurrence_pages_bounded(edges, limit, budget, Some(control)) {
        Ok(batch) => Ok(Some(batch.pages)),
        Err(DbError::GraphContract(GraphContractError::InvalidLimits {
            reason: "graph read decoded bytes exceed the batch budget",
        })) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Hierarchy alone does not establish a dependency in either the TUI or Center.
#[must_use]
pub const fn network_relation(kind: GraphRelationKind) -> bool {
    !matches!(kind, GraphRelationKind::Legacy(RelationKind::Contains))
}

/// Links between already reached entities, separate from the node-simple
/// traversal used by CLI and MCP. They never add a traversal step.
#[derive(Serialize)]
pub struct LocalLinks {
    /// Edges encountered at this step, including cycles and alternate paths.
    rows: Vec<Revisited>,
    /// More siblings remain on the current frontier.
    more_siblings: bool,
    /// The evidence budget excluded at least one relation.
    truncated: bool,
}

/// Reuse the indexed direction, resolution and exact supporting locations.
#[derive(Serialize)]
struct Revisited {
    /// A real stored link to an earlier node.
    relation: LogicalRelation,
    /// Locations in the caller, even during inbound navigation.
    occurrences: Vec<RelationOccurrence>,
    /// Additional locations were not loaded.
    occurrences_truncated: bool,
}

/// Recover edges pruned by breadth-first node deduplication. Use the same
/// verified read transaction and load occurrences once before output fitting.
///
/// # Errors
///
/// Returns cancellation, storage or serialization errors to the caller.
pub fn local_links(
    store: &AtlasStore,
    page: &crate::DetailedRelationReport,
    control: &IndexWorkControl,
) -> ServiceResult<LocalLinks> {
    let count = page.pruned_relations.len().min(24);
    let mut links = LocalLinks {
        rows: Vec::new(),
        more_siblings: page.adjacency_continuation.is_some(),
        truncated: page.pruned_evidence_truncated || count < page.pruned_relations.len(),
    };
    if count == 0 {
        return Ok(links);
    }
    let edges = &page.pruned_relations[..count];
    // Reserve most of the response for the detailed page and its cursor.
    let mut remaining = 64 * 1024;
    let Some(pages) = occurrences(store, edges, 4, remaining, control)? else {
        links.truncated = true;
        return Ok(links);
    };
    for (relation, evidence) in edges.iter().zip(pages) {
        let row = Revisited {
            relation: relation.clone(),
            occurrences: evidence.rows,
            occurrences_truncated: evidence.truncated,
        };
        let size = serde_json::to_vec(&row)?.len() as u64;
        if size > remaining {
            links.truncated = true;
            break;
        }
        remaining -= size;
        links.rows.push(row);
    }
    Ok(links)
}

/// A projection of the indexed network, never a claim about runtime behavior.
#[derive(Serialize)]
pub struct Network {
    /// Displayed files in path order.
    files: Vec<File>,
    /// Directed cross-file links.
    links: Vec<Link>,
    /// Additional input or evidence was omitted.
    truncated: bool,
}

/// File identity is the exact checkout-relative path. Metrics describe only this graph.
#[derive(Serialize)]
struct File {
    /// Exact path in this checkout.
    path: String,
    /// Indexed content role.
    classification: ContentClassification,
    /// First file in the connected group, absent for isolates.
    group: Option<usize>,
    /// Number of distinct neighbors.
    degree: usize,
    /// Directed `PageRank` within this sample.
    rank: f64,
}

/// Indices address the files in this response only. Preserve direction and family.
#[derive(Serialize)]
struct Link {
    /// Source file index.
    source: usize,
    /// Destination file index.
    target: usize,
    /// Exact relation family.
    kind: GraphRelationKind,
    /// Number of distinct logical relations in this group.
    count: usize,
    /// Sampled source locations in the source file.
    occurrences: Vec<SourceSpan>,
    /// Additional input or evidence was omitted.
    truncated: bool,
}

/// A candidate still retains the actual relation for exact occurrence lookup.
struct Candidate {
    /// Path owning the source.
    source: String,
    /// Resolved target path.
    target: String,
    /// Indexed evidence for this file pair.
    relation: LogicalRelation,
}

/// Read a file network from the same normalized relations as local inspection.
/// The enclosing service adapter pins the selected checkout and publication.
///
/// # Errors
/// Returns an error on cancellation, an unavailable publication or invalid storage.
pub fn overview(
    store: &AtlasStore,
    selection: ContentSelection,
    control: &IndexWorkControl,
) -> ServiceResult<Network> {
    let mut candidates = Vec::new();
    let mut truncated = false;
    for kind in GraphRelationKind::ALL
        .into_iter()
        .filter(|kind| network_relation(*kind))
    {
        let page = store.repository_graph_file_links(kind, selection, FAMILY, control)?;
        truncated |= page.truncated;
        for row in page.rows {
            let detail = row.detail;
            if let (Some(source), Some(target)) = (
                classification_path(&detail.source),
                detail.target.as_ref().and_then(classification_path),
            ) && source != target
            {
                candidates.push(Candidate {
                    source,
                    target,
                    relation: detail.relation,
                });
            }
        }
    }
    // Prefer connected files before filling any remaining space with independent
    // file samples. Keep both ends or neither, including high-degree hubs.
    let mut selected = BTreeSet::new();
    let mut weights = BTreeMap::new();
    for edge in &candidates {
        *weights.entry(edge.source.clone()).or_insert(0_u32) += 1;
        *weights.entry(edge.target.clone()).or_insert(0_u32) += 1;
    }
    candidates.sort_by_key(|edge| std::cmp::Reverse(weights[&edge.source] + weights[&edge.target]));
    let mut kept = 0;
    candidates.retain(|edge| {
        let extra = usize::from(!selected.contains(&edge.source))
            + usize::from(!selected.contains(&edge.target));
        let fits = kept < RELATIONS as usize && selected.len() + extra <= FILES as usize;
        if fits {
            kept += 1;
            selected.insert(edge.source.clone());
            selected.insert(edge.target.clone());
        }
        truncated |= !fits;
        fits
    });
    let mut roles = store.with_navigation_read_control(control, || {
        file_content_classifications_by_path(store, selected.iter().cloned())
    })?;
    for role in [
        ContentClassification::Source,
        ContentClassification::Documentation,
    ] {
        if selection.includes(role) {
            let page = store.with_navigation_read_control(control, || {
                store.file_content_classification_page(role, None, FILES)
            })?;
            truncated |= page.truncated;
            for row in page.rows {
                if selected.len() < FILES as usize {
                    roles.insert(row.path.clone(), role);
                    selected.insert(row.path);
                } else if !selected.contains(&row.path) {
                    truncated = true;
                    break;
                }
            }
        }
    }
    let mut files = selected
        .into_iter()
        .map(|path| File {
            classification: roles[&path],
            path,
            group: None,
            degree: 0,
            rank: 0.0,
        })
        .collect::<Vec<_>>();
    let ids = files
        .iter()
        .enumerate()
        .map(|(i, f)| (f.path.as_str(), i))
        .collect::<BTreeMap<_, _>>();
    let (ends, relations): (Vec<_>, Vec<_>) = candidates
        .into_iter()
        .map(|edge| {
            (
                (ids[edge.source.as_str()], ids[edge.target.as_str()]),
                edge.relation,
            )
        })
        .unzip();
    let pages = occurrences(store, &relations, 2, 128 * 1024, control)?;
    let mut grouped = BTreeMap::new();
    for (i, ((source, target), relation)) in ends.into_iter().zip(relations).enumerate() {
        let kind = relation.kind();
        let link = grouped
            .entry((source, target, kind.as_str()))
            .or_insert_with(|| Link {
                source,
                target,
                kind,
                count: 0,
                occurrences: Vec::new(),
                truncated: false,
            });
        link.count += 1;
        let Some(page) = pages.as_ref().and_then(|pages| pages.get(i)) else {
            link.truncated = true;
            truncated = true;
            continue;
        };
        link.truncated |= page.truncated;
        for occurrence in &page.rows {
            if occurrence.file().as_str() == files[source].path && link.occurrences.len() < 4 {
                link.occurrences.push(occurrence.span());
            } else {
                link.truncated = true;
            }
        }
        truncated |= link.truncated;
    }
    let links = grouped.into_values().collect::<Vec<_>>();
    measure(&mut files, &links);
    control
        .check(IndexWorkStage::RepositoryTraversal)
        .map_err(DbError::from)?;
    Ok(Network {
        files,
        links,
        truncated,
    })
}

/// Weakly connected groups and directed `PageRank` on distinct file pairs.
/// At most 96 files and 192 edges. Repeated occurrences carry no extra votes.
fn measure(files: &mut [File], links: &[Link]) {
    if files.is_empty() {
        return;
    }
    let n = files.len();
    let mut neighbors = vec![BTreeSet::new(); n];
    let mut outgoing = vec![BTreeSet::new(); n];
    for link in links {
        neighbors[link.source].insert(link.target);
        neighbors[link.target].insert(link.source);
        outgoing[link.source].insert(link.target);
    }
    for i in 0..n {
        files[i].degree = neighbors[i].len();
        if files[i].degree == 0 || files[i].group.is_some() {
            continue;
        }
        let mut stack = vec![i];
        files[i].group = Some(i);
        while let Some(node) = stack.pop() {
            for &next in &neighbors[node] {
                if files[next].group.is_none() {
                    files[next].group = Some(i);
                    stack.push(next);
                }
            }
        }
    }
    let size = n as f64;
    let mut ranks = vec![1.0 / size; n];
    let mut next = vec![0.0; n];
    for _ in 0..64 {
        let dangling = outgoing
            .iter()
            .zip(&ranks)
            .filter_map(|(to, r)| to.is_empty().then_some(*r))
            .sum::<f64>();
        next.fill((0.15 + 0.85 * dangling) / size);
        for (to, rank) in outgoing.iter().zip(&ranks) {
            for &target in to {
                next[target] += 0.85 * rank / to.len() as f64;
            }
        }
        std::mem::swap(&mut ranks, &mut next);
        if ranks.iter().zip(&next).all(|(a, b)| (a - b).abs() < 1e-8) {
            break;
        }
    }
    for (file, rank) in files.iter_mut().zip(ranks) {
        file.rank = rank;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shared target, a cycle, parallel edges and an isolated file.
    #[test]
    fn metrics_count_neighbors_once_and_conserve_rank() {
        let mut files = (0..4)
            .map(|id| File {
                path: id.to_string(),
                classification: ContentClassification::Source,
                group: None,
                degree: 0,
                rank: 0.0,
            })
            .collect::<Vec<_>>();
        let link = |source, target, kind| Link {
            source,
            target,
            kind: GraphRelationKind::Legacy(kind),
            count: 1,
            occurrences: vec![],
            truncated: false,
        };
        measure(
            &mut files,
            &[
                link(0, 1, RelationKind::Calls),
                link(0, 1, RelationKind::Imports),
                link(1, 0, RelationKind::Calls),
                link(2, 1, RelationKind::Calls),
            ],
        );
        assert_eq!(
            files.iter().map(|file| file.degree).collect::<Vec<_>>(),
            [1, 2, 1, 0]
        );
        assert_eq!(files[0].group, files[2].group);
        assert!(files[3].group.is_none());
        assert!(files[1].rank > files[0].rank && files[0].rank > files[2].rank);
        assert!((files.iter().map(|file| file.rank).sum::<f64>() - 1.0).abs() < 1e-8);
    }
}
