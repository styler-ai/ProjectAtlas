//! Purpose: Share canonical declaration scope identities with graph consumers.

use projectatlas_core::graph::{
    GraphContractError, GraphIdentityText, MAX_GRAPH_IDENTITY_BYTES, QUALIFIED_SYMBOL_SCOPE_PREFIX,
};
use projectatlas_core::symbols::{CodeSymbol, SymbolGraph, SymbolKind};
use std::collections::BTreeMap;

/// Separator added by qualification between a parent scope and its declaration.
pub const QUALIFIED_SYMBOL_SEPARATOR: &str = "::";

/// Qualify graph-only parent identity from the parser's existing containment rows.
///
/// Sorting and active-scope lookup are `O(n log n)`. Identity work is
/// `O(n * MAX_GRAPH_IDENTITY_BYTES)`: every retained parent is bounded, and an
/// overflowing candidate is hashed without materializing more than one bounded
/// parent plus one admitted component.
///
/// # Errors
/// Returns the graph contract error for an invalid or reserved source identity.
pub fn qualified_symbol_parents(
    graph: &SymbolGraph,
) -> Result<Vec<Option<GraphIdentityText>>, GraphContractError> {
    qualified_symbol_parents_checked(graph, &mut |_| Ok(()))
}

/// Qualify parents while admitting vector and scope ownership before growth.
///
/// # Errors
/// Returns source contract errors or the caller's resource/cancellation failure.
/// A refusal never returns a partially qualified parent vector.
pub fn qualified_symbol_parents_checked<E: From<GraphContractError>>(
    graph: &SymbolGraph,
    reserve: &mut impl FnMut(u64) -> Result<(), E>,
) -> Result<Vec<Option<GraphIdentityText>>, E> {
    qualified_declaration_parents_checked(graph.language.as_deref(), &graph.symbols, reserve)
}

/// Qualify parents from the complete declarations of one file in parser ordinal order.
///
/// The returned parents retain the input positions. Callers must supply every
/// declaration that participated in publication, including same-line ancestors.
///
/// # Errors
/// Returns an invalid identity or the caller's resource or cancellation error.
pub fn qualified_declaration_parents_checked<E: From<GraphContractError>>(
    language: Option<&str>,
    declarations: &[CodeSymbol],
    reserve: &mut impl FnMut(u64) -> Result<(), E>,
) -> Result<Vec<Option<GraphIdentityText>>, E> {
    reserve((declarations.len() as u64).saturating_mul(
        (2 * std::mem::size_of::<Option<GraphIdentityText>>() + std::mem::size_of::<usize>())
            as u64,
    ))?;
    qualified_symbol_parents_selected_checked(
        language,
        declarations,
        (0..declarations.len()).collect(),
        reserve,
    )
}

/// Derive only admitted raw ordinals, without retaining rejected scope ancestors.
pub(crate) fn qualified_symbol_parents_selected(
    graph: &SymbolGraph,
    order: Vec<usize>,
) -> Result<Vec<Option<GraphIdentityText>>, GraphContractError> {
    qualified_symbol_parents_selected_checked(
        graph.language.as_deref(),
        &graph.symbols,
        order,
        &mut |_| Ok(()),
    )
}

/// Build one bounded scope candidate before admitting its retained owners.
fn qualified_symbol_parents_selected_checked<E: From<GraphContractError>>(
    language: Option<&str>,
    declarations: &[CodeSymbol],
    mut order: Vec<usize>,
    reserve: &mut impl FnMut(u64) -> Result<(), E>,
) -> Result<Vec<Option<GraphIdentityText>>, E> {
    let is_php = language.is_some_and(|language| language.eq_ignore_ascii_case("php"));
    order.sort_by_key(|&index| (declarations[index].line_start, index));
    let mut active_by_name = BTreeMap::<&str, Vec<usize>>::new();
    let mut qualified_names = vec![None::<GraphIdentityText>; declarations.len()];
    let mut parents = vec![None; declarations.len()];
    for index in order {
        let symbol = &declarations[index];
        let name = source_symbol_identity(symbol.name.clone())?;
        let mut parent = symbol
            .parent
            .clone()
            .map(source_symbol_identity)
            .transpose()?;
        if let Some(immediate_parent) = parent.as_ref()
            && let Some(candidates) = active_by_name.get_mut(immediate_parent.as_str())
        {
            while candidates.last().is_some_and(|&candidate_index| {
                let candidate = &declarations[candidate_index];
                // Namespace headers may precede their body; concrete PHP scopes
                // have exact ends even when the next declaration shares a line.
                if is_php
                    && candidate.kind != SymbolKind::Module
                    && let Some((outer, inner)) =
                        candidate.source_selector.zip(symbol.source_selector)
                {
                    outer.byte_end < inner.byte_end
                } else {
                    candidate.line_end < symbol.line_end
                }
            }) {
                candidates.pop();
            }
            if let Some(qualified_parent) = candidates
                .last()
                .and_then(|&candidate_index| qualified_names[candidate_index].clone())
            {
                parent = Some(qualified_parent);
            }
        }
        let qualified = match parent.as_ref() {
            Some(parent) => qualified_symbol_identity(parent, &name)?,
            None => name,
        };
        reserve(
            128_u64
                .saturating_add((4 * std::mem::size_of::<usize>()) as u64)
                .saturating_add((qualified.as_str().len() as u64).saturating_mul(2))
                .saturating_add(
                    parent
                        .as_ref()
                        .map_or(0, |parent| parent.as_str().len() as u64)
                        .saturating_mul(2),
                ),
        )?;
        qualified_names[index] = Some(qualified);
        parents[index] = parent;
        active_by_name
            .entry(symbol.name.as_str())
            .or_default()
            .push(index);
    }
    Ok(parents)
}

/// Borrow the declaration signature used by the published graph identity.
#[must_use]
pub fn graph_symbol_signature(symbol: &CodeSymbol) -> &str {
    let signature = symbol.signature.trim();
    if signature.is_empty() {
        &symbol.name
    } else {
        signature
    }
}

/// Validate borrowed parser identity text using the publication admission policy.
///
/// # Errors
/// Returns the graph contract error for invalid text or the reserved scope prefix.
pub fn validate_source_symbol_identity(value: &str) -> Result<(), GraphContractError> {
    GraphIdentityText::validate(value)?;
    validate_source_scope_namespace(value)
}

/// Reject the private derived-scope namespace without changing source spelling.
fn validate_source_scope_namespace(value: &str) -> Result<(), GraphContractError> {
    if value.starts_with(QUALIFIED_SYMBOL_SCOPE_PREFIX) {
        return Err(GraphContractError::InvalidIdentityText {
            reason: "source symbol identity uses the reserved derived-scope namespace",
        });
    }
    Ok(())
}

/// Admit one parser-owned symbol identity outside the derived-scope namespace.
///
/// # Errors
/// Returns the graph contract error for invalid text or the reserved scope prefix.
pub fn source_symbol_identity(value: String) -> Result<GraphIdentityText, GraphContractError> {
    let identity = GraphIdentityText::new(value)?;
    validate_source_scope_namespace(identity.as_str())?;
    Ok(identity)
}

/// Derive one exact or compact qualified scope from validated components.
///
/// # Errors
/// Returns the graph contract error when the compact identity cannot retain its name.
pub fn qualified_symbol_identity(
    parent: &GraphIdentityText,
    name: &GraphIdentityText,
) -> Result<GraphIdentityText, GraphContractError> {
    const DIGEST_DOMAIN: &str = "projectatlas.graph.qualified-symbol-scope.v1";
    let qualified_len =
        parent.as_str().len() + QUALIFIED_SYMBOL_SEPARATOR.len() + name.as_str().len();
    if qualified_len <= MAX_GRAPH_IDENTITY_BYTES {
        let mut qualified = String::with_capacity(qualified_len);
        qualified.push_str(parent.as_str());
        qualified.push_str(QUALIFIED_SYMBOL_SEPARATOR);
        qualified.push_str(name.as_str());
        return GraphIdentityText::new(qualified);
    }

    let compact_len = QUALIFIED_SYMBOL_SCOPE_PREFIX.len()
        + 64
        + QUALIFIED_SYMBOL_SEPARATOR.len()
        + name.as_str().len();
    if compact_len > MAX_GRAPH_IDENTITY_BYTES {
        return Err(GraphContractError::InvalidIdentityText {
            reason: "derived scope cannot retain its nearest admitted symbol name",
        });
    }
    let mut hasher = blake3::Hasher::new_derive_key(DIGEST_DOMAIN);
    hasher.update(parent.as_str().as_bytes());
    hasher.update(QUALIFIED_SYMBOL_SEPARATOR.as_bytes());
    hasher.update(name.as_str().as_bytes());
    let digest = hasher.finalize().to_hex();
    let mut compact = String::with_capacity(compact_len);
    compact.push_str(QUALIFIED_SYMBOL_SCOPE_PREFIX);
    compact.push_str(digest.as_str());
    compact.push_str(QUALIFIED_SYMBOL_SEPARATOR);
    compact.push_str(name.as_str());
    GraphIdentityText::new(compact)
}
