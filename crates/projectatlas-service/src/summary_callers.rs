//! Display caller lists from bounded canonical incoming call adjacency.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use projectatlas_core::graph::{
    EntitySelector, GraphIdentityText, GraphLimits, GraphRelationKind, RepositoryNodePath,
};
use projectatlas_core::symbols::{CodeSymbol, RelationKind};
use projectatlas_db::{AtlasStore, RepositoryGraphDirection};
use projectatlas_symbols::declaration_identity::graph_symbol_signature;

use crate::declaration_identity::DeclarationParents;

use crate::{CALLERS_PER_SYMBOL_LIMIT, ServiceError, ServiceResult, symbol_summary_key};

/// Canonical callers plus an explicit omission signal for bounded/ambiguous correspondence.
pub(super) fn load_summary_callers(
    store: &AtlasStore,
    path: &str,
    symbols: &[CodeSymbol],
) -> ServiceResult<(HashMap<String, Vec<String>>, bool)> {
    crate::with_index_read_snapshot(store, || {
        load_summary_callers_in_snapshot(store, path, symbols)
    })
}

/// Keep metadata correspondence and incoming edges in one complete read generation.
fn load_summary_callers_in_snapshot(
    store: &AtlasStore,
    path: &str,
    symbols: &[CodeSymbol],
) -> ServiceResult<(HashMap<String, Vec<String>>, bool)> {
    let mut callers = HashMap::new();
    let Some(project) = store.project_instance_id()? else {
        return Ok((callers, false));
    };
    if store.repository_graph_generation()?.is_none() || symbols.is_empty() {
        return Ok((callers, false));
    }
    let path = RepositoryNodePath::new(Path::new(path)).map_err(projectatlas_db::DbError::from)?;
    let page = store.repository_graph_entities_by_path(project, &path, GraphLimits::MAX_ROWS)?;
    if page.truncated {
        return Ok((callers, true));
    }
    let (rows, parents) = match DeclarationParents::read_file(store, path.as_str()) {
        Ok(Some(file)) => file,
        Ok(None) | Err(ServiceError::ResourceLimit { .. }) => return Ok((callers, true)),
        Err(error) => return Err(error),
    };
    let mut wanted = HashSet::new();
    let mut repeated = HashSet::new();
    for key in symbols.iter().map(symbol_summary_key) {
        if !wanted.insert(key.clone()) {
            repeated.insert(key);
        }
    }
    wanted.retain(|key| !repeated.contains(key));
    let mut candidates = HashMap::<_, Option<&CodeSymbol>>::new();
    for (ordinal, row) in rows.iter().enumerate() {
        let identity = (
            row.name.as_str(),
            row.kind,
            parents.parent(ordinal),
            graph_symbol_signature(row),
        );
        candidates
            .entry(identity)
            .and_modify(|candidate| *candidate = None)
            .or_insert(Some(row));
    }
    let mut truncated = !repeated.is_empty();
    for entity in &page.rows {
        let EntitySelector::Symbol { symbol } = entity.selector() else {
            continue;
        };
        let identity = (
            symbol.name.as_str(),
            symbol.kind,
            symbol.parent.as_ref().map(GraphIdentityText::as_str),
            symbol.signature.as_str(),
        );
        let Some(Some(row)) = candidates.get(&identity) else {
            continue;
        };
        let key = symbol_summary_key(row);
        if !wanted.remove(&key) {
            continue;
        }
        let adjacency = store.repository_graph_resolved_adjacency_page(
            std::slice::from_ref(entity.key()),
            RepositoryGraphDirection::Inbound,
            GraphRelationKind::Legacy(RelationKind::Calls),
            None,
            CALLERS_PER_SYMBOL_LIMIT as u32,
            None,
        )?;
        truncated |= adjacency.truncated;
        let mut references = adjacency
            .rows
            .into_iter()
            .filter_map(|row| match row.detail.source.selector() {
                EntitySelector::Symbol { symbol } => Some(format!(
                    "{}::{}",
                    symbol.file.as_str(),
                    symbol.name.as_str()
                )),
                EntitySelector::File { path } => Some(format!(
                    "{}::{}",
                    path.as_str(),
                    projectatlas_core::symbols::MODULE_RELATION_SOURCE
                )),
                _ => None,
            })
            .collect::<Vec<_>>();
        references.sort();
        references.dedup();
        callers.insert(key, references);
    }
    truncated |= !wanted.is_empty();
    Ok((callers, truncated))
}
