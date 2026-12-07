//! Grammar-owned ABAP class, interface, and method source selectors.

use projectatlas_core::symbols::{ParserKind, SymbolGraph, SymbolKind};
use tree_sitter::Node;

use crate::{
    MAX_TREE_SITTER_AST_DEPTH, compact_symbol_identity, empty_graph, mark_graph_fallback,
    normalize_source_selector_columns, parse_source_program, push_symbol_with_metadata,
    tree_sitter_language, tree_source_selector,
};

/// Extract declared ABAP scopes using original UTF-8 bytes.
pub(crate) fn extract_graph<E>(
    path: &str,
    language: Option<&str>,
    source: &str,
    check: &mut impl FnMut() -> Result<(), E>,
) -> Result<SymbolGraph, E> {
    let Some(grammar) = tree_sitter_language("abap") else {
        return Ok(empty_graph(path, language, ParserKind::Fallback));
    };
    let Some(tree) = parse_source_program(&grammar, source, None, check)? else {
        return Ok(empty_graph(path, language, ParserKind::Fallback));
    };
    let mut graph = empty_graph(path, language, ParserKind::TreeSitter);
    let root = tree.root_node();
    let complete = visit(root, 0, None, source, &mut graph, check)?;
    if root.has_error() || !complete || graph.symbols.is_empty() {
        mark_graph_fallback(&mut graph);
    }
    normalize_source_selector_columns(&mut graph, source, check)?;
    Ok(graph)
}

/// Retain positive declaration nodes and keep malformed or imported source partial.
fn visit<'source, E>(
    node: Node<'_>,
    depth: usize,
    mut owner: Option<&'source str>,
    source: &'source str,
    graph: &mut SymbolGraph,
    check: &mut impl FnMut() -> Result<(), E>,
) -> Result<bool, E> {
    check()?;
    if depth >= MAX_TREE_SITTER_AST_DEPTH
        || node.is_error()
        || node.is_missing()
        || is_opaque_source_boundary(node, source)
    {
        return Ok(false);
    }
    match node.kind() {
        "class_definition" | "interface_definition" | "class_implementation" => {
            let Some(name) = declared_name(node, source) else {
                return Ok(false);
            };
            let declaration = match node.kind() {
                "class_definition" => Some((SymbolKind::Class, "abap-class")),
                "interface_definition" => Some((SymbolKind::Interface, "abap-interface")),
                // The implementation supplies ownership for its methods. The
                // DEFINITION remains the class declaration when both are present.
                _ => None,
            };
            if let Some((kind, detail)) = declaration
                && !record_declaration(node, name, kind, detail, owner, source, graph)
            {
                return Ok(false);
            }
            owner = Some(name);
        }
        "method_entry" | "method_implementation" => {
            let (Some(owner), Some(name)) = (owner, declared_name(node, source)) else {
                return Ok(false);
            };
            let detail = if node.kind() == "method_implementation" {
                "abap-method-implementation"
            } else if node
                .parent()
                .and_then(|declaration| declaration.child_by_field_name("kind"))
                .and_then(|kind| kind.utf8_text(source.as_bytes()).ok())
                .is_some_and(|kind| kind.eq_ignore_ascii_case("class-methods"))
            {
                "abap-class-method-declaration"
            } else {
                "abap-method-declaration"
            };
            return Ok(record_declaration(
                node,
                name,
                SymbolKind::Method,
                detail,
                Some(owner),
                source,
                graph,
            ) && !node.has_error());
        }
        _ => {}
    }
    for child in node.named_children(&mut node.walk()) {
        if !visit(child, depth + 1, owner, source, graph, check)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Stop before statements that can insert declarations or define unexpanded bodies.
fn is_opaque_source_boundary(node: Node<'_>, source: &str) -> bool {
    node.kind() == "statement"
        && node
            .utf8_text(source.as_bytes())
            .ok()
            .and_then(|text| text.split_ascii_whitespace().next())
            .is_some_and(|keyword| {
                keyword.eq_ignore_ascii_case("include") || keyword.eq_ignore_ascii_case("define")
            })
}

/// Read a real name field from the original source without parser recovery placeholders.
fn declared_name<'source>(node: Node<'_>, source: &'source str) -> Option<&'source str> {
    let mut cursor = node.walk();
    let mut fields = node.children_by_field_name("name", &mut cursor);
    let first = fields.next()?;
    if first.is_missing() || first.has_error() {
        return None;
    }
    let mut end = first.end_byte();
    for field in fields {
        if field.is_missing() || field.has_error() {
            return None;
        }
        end = field.end_byte();
    }
    source
        .get(first.start_byte()..end)
        .filter(|text| !text.is_empty())
}

/// Store one declaration with the original extent of its parser node.
fn record_declaration(
    node: Node<'_>,
    name: &str,
    kind: SymbolKind,
    detail: &str,
    owner: Option<&str>,
    source: &str,
    graph: &mut SymbolGraph,
) -> bool {
    let Some(signature) = node
        .utf8_text(source.as_bytes())
        .ok()
        .and_then(|text| text.lines().next())
    else {
        return false;
    };
    let end = node.end_position();
    if !push_symbol_with_metadata(
        graph,
        name,
        kind,
        node.start_position().row + 1,
        end.row + usize::from(end.column != 0),
        owner.and_then(compact_symbol_identity),
        Some(detail),
        signature,
        false,
        None,
    ) {
        return false;
    }
    if let Some(symbol) = graph.symbols.last_mut() {
        symbol.source_selector = Some(tree_source_selector(node, node));
    }
    true
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use super::*;

    #[test]
    fn abap_outline_retains_exact_chained_methods_and_qualified_implementation() {
        let source = "* CLASS ignored DEFINITION.\r\n\
                      INTERFACE zif_worker PUBLIC.\r\n\
                        METHODS: run, finish IMPORTING count TYPE i.\r\n\
                      ENDINTERFACE.\r\n\
                      CLASS zcl_worker DEFINITION.\r\n\
                        PUBLIC SECTION.\r\n\
                        INTERFACES zif_worker.\r\n\
                        CLASS-METHODS make.\r\n\
                      ENDCLASS.\r\n\
                      CLASS zcl_worker IMPLEMENTATION.\r\n\
                        METHOD zif_worker~run.\r\n\
                          CALL METHOD (unknown).\r\n\
                        ENDMETHOD.\r\n\
                      ENDCLASS.\r\n";
        let graph = extract_graph("zcl_worker.ABAP", Some("abap"), source, &mut || {
            Ok::<(), Infallible>(())
        })
        .unwrap_or_else(|never| match never {});
        assert_eq!(graph.parser, ParserKind::TreeSitter);
        assert_eq!(graph.symbols.len(), 6);
        assert_eq!(graph.symbols[0].name, "zif_worker");
        for (index, name) in [(1, "run"), (2, "finish")] {
            assert_eq!(graph.symbols[index].name, name);
            assert_eq!(graph.symbols[index].parent.as_deref(), Some("zif_worker"));
        }
        assert_eq!(graph.symbols[3].kind, SymbolKind::Class);
        assert_eq!(
            graph.symbols[4].detail.as_deref(),
            Some("abap-class-method-declaration")
        );
        let implementation = &graph.symbols[5];
        assert_eq!(implementation.name, "zif_worker~run");
        assert_eq!(implementation.parent.as_deref(), Some("zcl_worker"));
        let selector = implementation
            .source_selector
            .unwrap_or_else(|| panic!("expected ABAP byte selector"));
        assert!(
            source[selector.byte_start..selector.byte_end].starts_with("METHOD zif_worker~run.")
        );
        assert!(source[selector.byte_start..selector.byte_end].ends_with("ENDMETHOD."));
        assert!(graph.relations.is_empty());
    }

    #[test]
    fn abap_opaque_source_boundary_keeps_only_the_previous_outline() {
        let source = "INTERFACE zif_kept. ENDINTERFACE.\nDEFINE generated.\nCLASS zcl_hidden DEFINITION. ENDCLASS.\nEND-OF-DEFINITION.\n";
        let graph = extract_graph("report.abap", Some("abap"), source, &mut || {
            Ok::<(), Infallible>(())
        })
        .unwrap_or_else(|never| match never {});
        assert_eq!(graph.parser, ParserKind::Fallback);
        assert_eq!(graph.symbols.len(), 1);
        assert_eq!(graph.symbols[0].name, "zif_kept");
    }
}
