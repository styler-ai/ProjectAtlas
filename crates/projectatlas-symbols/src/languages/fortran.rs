//! Grammar-owned Fortran declarations and exact source selectors.

use std::{collections::HashMap, path::Path};

use projectatlas_core::language::normalized_language_extension;
use projectatlas_core::symbols::{
    MODULE_RELATION_SOURCE, ParserKind, RelationKind, SymbolGraph, SymbolKind,
};
use tree_sitter::Node;

use super::fortran_source::FortranSource;
use crate::{
    MAX_SNIPPET_CHARS, MAX_TREE_SITTER_AST_DEPTH, SourceByteSpan, SourceCallBinding,
    SourceCallFact, SourceImportFact, SourceSemanticFacts, compact_symbol_identity, empty_graph,
    mark_graph_fallback, normalize_source_selector_columns, parse_source_program,
    push_relation_preserving_target, push_symbol_with_metadata,
};

/// Extract declarations and named source references with original byte spans.
pub(crate) fn extract_graph<E>(
    path: &str,
    language: Option<&str>,
    source: &str,
    check: &mut impl FnMut() -> Result<(), E>,
    semantics: Option<&mut SourceSemanticFacts>,
) -> Result<SymbolGraph, E> {
    let extension = normalized_language_extension(Path::new(path));
    let parser_source = if matches!(extension.as_deref(), Some(".f" | ".for" | ".ftn")) {
        let Some(fixed) = FortranSource::fixed(source, check)? else {
            return Ok(empty_graph(path, language, ParserKind::Fallback));
        };
        fixed
    } else {
        FortranSource::free(source)
    };
    let Some(tree) = parse_source_program(
        &tree_sitter_fortran::LANGUAGE.into(),
        parser_source.parser_text(),
        None,
        check,
    )?
    else {
        return Ok(empty_graph(path, language, ParserKind::Fallback));
    };
    let root = tree.root_node();
    let mut graph = empty_graph(path, language, ParserKind::TreeSitter);
    let mut references = FortranReferenceFacts {
        semantics,
        ..FortranReferenceFacts::default()
    };
    let complete = visit_node(
        root,
        0,
        FortranScope::default(),
        &parser_source,
        &mut graph,
        check,
        &mut references,
    )?;
    if root.has_error() || !complete {
        mark_graph_fallback(&mut graph);
    } else {
        references.bind_direct_calls(&graph, check)?;
        if references.may_hide_calls {
            graph.parser = ParserKind::Fallback;
        }
    }
    normalize_source_selector_columns(&mut graph, source, check)?;
    Ok(graph)
}

/// Find the defining header for a named Fortran program unit or declaration.
fn declaration(node: Node<'_>) -> Option<(SymbolKind, Node<'_>, Node<'_>)> {
    let (kind, header_kind, name_kind) = match node.kind() {
        "module" => (SymbolKind::Module, "module_statement", "name"),
        "program" => (SymbolKind::Module, "program_statement", "name"),
        "function" => (SymbolKind::Function, "function_statement", "name"),
        "subroutine" => (SymbolKind::Function, "subroutine_statement", "name"),
        "derived_type_definition" => (SymbolKind::Struct, "derived_type_statement", "type_name"),
        "interface" => (SymbolKind::Interface, "interface_statement", "name"),
        _ => return None,
    };
    let header = node
        .named_children(&mut node.walk())
        .find(|child| child.kind() == header_kind)?;
    let name = header
        .named_children(&mut header.walk())
        .find(|child| child.kind() == name_kind)?;
    (!header.has_error()).then_some((kind, header, name))
}

/// Exact local declaration that owns nested Fortran source evidence.
#[derive(Clone, Copy)]
struct FortranDeclaration<'a> {
    /// Original spelling of the declaration.
    name: &'a str,
    /// Declaration ordinal retained in the same graph as its references.
    ordinal: usize,
    /// Identity of the owning AST node within this parse.
    node_id: usize,
    /// Host of an explicit recursive subroutine whose name visibility is proven.
    recursive_host: Option<usize>,
}

/// Distinguish real definitions from prototypes while visiting reference syntax.
#[derive(Clone, Copy, Default)]
struct FortranScope<'a> {
    /// Closest enclosing declaration actually retained in the graph.
    declaration: Option<FortranDeclaration<'a>>,
    /// Interface procedures describe signatures until a separate definition is seen.
    in_interface: bool,
}

/// References whose exact bindings can be checked after all declarations are visited.
#[derive(Default)]
struct FortranReferenceFacts<'a> {
    /// Shared occurrence and binding output, when requested by the caller.
    semantics: Option<&'a mut SourceSemanticFacts>,
    /// A contained subroutine ordinal by host and name. Functions, generic interfaces, and collisions block it.
    contained: HashMap<(usize, String), Option<usize>>,
    /// Occurrence ordinals for plain calls directly in their owning program unit.
    direct_calls: Vec<usize>,
    /// Same-name calls within a recursive subroutine, paired with its lexical host.
    recursive_calls: Vec<(usize, usize)>,
    /// Syntax that can hide procedure references from the explicit call graph.
    may_hide_calls: bool,
}

impl FortranReferenceFacts<'_> {
    /// Record direct children of an actual host's CONTAINS section.
    fn record_contained_procedure(
        &mut self,
        node: Node<'_>,
        host: Option<FortranDeclaration<'_>>,
        declaration: FortranDeclaration<'_>,
    ) {
        if self.semantics.is_none() || !matches!(node.kind(), "function" | "subroutine") {
            return;
        }
        let Some(host) = host else { return };
        let Some(section) = node
            .parent()
            .filter(|parent| parent.kind() == "internal_procedures")
        else {
            return;
        };
        if section
            .parent()
            .is_some_and(|parent| parent.id() == host.node_id)
        {
            self.contained
                .entry((host.ordinal, declaration.name.to_ascii_lowercase()))
                .and_modify(|candidate| *candidate = None)
                .or_insert_with(|| (node.kind() == "subroutine").then_some(declaration.ordinal));
        }
    }

    /// Bind direct calls to unique, same-host contained subroutines from a complete parse.
    fn bind_direct_calls<E>(
        &mut self,
        graph: &SymbolGraph,
        check: &mut impl FnMut() -> Result<(), E>,
    ) -> Result<(), E> {
        let Some(semantics) = &mut self.semantics else {
            return Ok(());
        };
        for &ordinal in &self.direct_calls {
            check()?;
            if let Some(call) = semantics.calls.get_mut(ordinal)
                && let Some(host) = call.owner
                && let Some(relation) = graph.relations.get(call.relation)
                && let Some(Some(target)) = self
                    .contained
                    .get(&(host, relation.target_name.to_ascii_lowercase()))
            {
                call.binding = SourceCallBinding::LocalDeclaration(*target);
            }
        }
        for &(ordinal, host) in &self.recursive_calls {
            check()?;
            if let Some(call) = semantics.calls.get_mut(ordinal)
                && let Some(owner) = call.owner
                && let Some(relation) = graph.relations.get(call.relation)
                && self
                    .contained
                    .get(&(host, relation.target_name.to_ascii_lowercase()))
                    == Some(&Some(owner))
            {
                call.binding = SourceCallBinding::LocalDeclaration(owner);
            }
        }
        Ok(())
    }
}

/// Keep positive source evidence and mark unsupported or bounded regions partial.
fn visit_node<'source, E>(
    node: Node<'_>,
    depth: usize,
    mut scope: FortranScope<'source>,
    source: &FortranSource<'source>,
    graph: &mut SymbolGraph,
    check: &mut impl FnMut() -> Result<(), E>,
    references: &mut FortranReferenceFacts<'_>,
) -> Result<bool, E> {
    check()?;
    if depth >= MAX_TREE_SITTER_AST_DEPTH
        || node.kind().starts_with("preproc_")
        || matches!(
            node.kind(),
            "submodule" | "block_data" | "include_statement"
        )
    {
        return Ok(false);
    }
    if !scope.in_interface
        && let Some((kind, header, name)) = declaration(node)
    {
        let Some(name) = source.original_text(name) else {
            return Ok(false);
        };
        let Some(signature) = source.original_text(header) else {
            return Ok(false);
        };
        if kind == SymbolKind::Interface
            && references.semantics.is_some()
            && let Some(host) = scope.declaration
        {
            references
                .contained
                .insert((host.ordinal, name.to_ascii_lowercase()), None);
        }
        let end = node.end_position();
        if !push_symbol_with_metadata(
            graph,
            name,
            kind,
            header.start_position().row + 1,
            end.row + usize::from(end.column != 0),
            scope
                .declaration
                .and_then(|owner| compact_symbol_identity(owner.name)),
            Some(node.kind()),
            signature,
            false,
            None,
        ) {
            return Ok(false);
        }
        if let Some(symbol) = graph.symbols.last_mut() {
            symbol.source_selector = Some(source.selector(header, node));
        }
        let declaration = FortranDeclaration {
            name,
            ordinal: graph.symbols.len() - 1,
            node_id: node.id(),
            recursive_host: if references.semantics.is_some() {
                recursive_host(node, header, name, scope.declaration, source, check)?
            } else {
                None
            },
        };
        references.record_contained_procedure(node, scope.declaration, declaration);
        scope.declaration = Some(declaration);
    }
    scope.in_interface |= node.kind() == "interface";
    let mut complete = !(scope.in_interface && node.kind() == "subroutine_call")
        && record_reference(node, scope.declaration, source, graph, references);
    for child in node.named_children(&mut node.walk()) {
        complete &= visit_node(child, depth + 1, scope, source, graph, check, references)?;
    }
    Ok(complete)
}

/// Admit explicit recursion only where an ordinary CALL cannot select a different name binding.
fn recursive_host<E>(
    node: Node<'_>,
    header: Node<'_>,
    name: &str,
    host: Option<FortranDeclaration<'_>>,
    source: &FortranSource<'_>,
    check: &mut impl FnMut() -> Result<(), E>,
) -> Result<Option<usize>, E> {
    let Some(host) = host else { return Ok(None) };
    if node.kind() != "subroutine"
        || !header.named_children(&mut header.walk()).any(|child| {
            child.kind() == "procedure_qualifier"
                && source
                    .original_text(child)
                    .is_some_and(|text| text.eq_ignore_ascii_case("recursive"))
        })
    {
        return Ok(None);
    }
    let mut unit = node;
    loop {
        check()?;
        for declaration in unit.named_children(&mut unit.walk()) {
            check()?;
            let can_compete = match declaration.kind() {
                "use_statement" => use_may_supply_name(declaration, name, source),
                "interface" => declaration
                    .named_children(&mut declaration.walk())
                    .find(|child| child.kind() == "interface_statement")
                    .and_then(|statement| statement.named_children(&mut statement.walk()).next())
                    .is_none_or(|child| child.kind() == "name" && same_name(child, name, source)),
                "import_statement" => true,
                "variable_declaration"
                | "variable_modification"
                | "procedure_statement"
                | "external_statement"
                | "intrinsic_statement"
                | "entry_statement" => source.original_text(declaration).is_none_or(|text| {
                    text.split(|character: char| {
                        !(character.is_ascii_alphanumeric() || character == '_')
                    })
                    .any(|identifier| identifier.eq_ignore_ascii_case(name))
                }),
                _ => false,
            };
            if can_compete {
                return Ok(None);
            }
        }
        match unit.parent() {
            Some(parent) if parent.kind() == "translation_unit" => return Ok(Some(host.ordinal)),
            Some(parent) if parent.kind() == "internal_procedures" => {
                let Some(outer) = parent.parent().filter(|outer| {
                    matches!(
                        outer.kind(),
                        "module" | "program" | "function" | "subroutine"
                    )
                }) else {
                    return Ok(None);
                };
                unit = outer;
            }
            _ => return Ok(None),
        }
    }
}

/// Selective imports can compete only under their local spelling. Broad imports are opaque.
fn use_may_supply_name(node: Node<'_>, name: &str, source: &FortranSource<'_>) -> bool {
    let Some(items) = node
        .named_children(&mut node.walk())
        .find(|child| child.kind() == "included_items")
    else {
        return true;
    };
    items
        .named_children(&mut items.walk())
        .any(|item| match item.kind() {
            "identifier" => same_name(item, name, source),
            "use_alias" => item
                .named_children(&mut item.walk())
                .find(|child| child.kind() == "local_name")
                .is_none_or(|alias| same_name(alias, name, source)),
            "operator" | "assignment" => false,
            _ => true,
        })
}

/// A missing spelling cannot establish that the binding is unrelated.
fn same_name(node: Node<'_>, name: &str, source: &FortranSource<'_>) -> bool {
    source
        .original_text(node)
        .is_none_or(|text| text.eq_ignore_ascii_case(name))
}

/// Ordinary IF and DO preserve the procedure's lexical scope; other constructs need proof.
fn in_recursive_execution_scope(call: Node<'_>, owner: usize) -> bool {
    let mut parent = call.parent();
    while let Some(node) = parent {
        if node.id() == owner {
            return true;
        }
        match node.kind() {
            "if_statement" | "elseif_clause" | "else_clause" => {}
            "do_loop"
                if node.named_children(&mut node.walk()).any(|header| {
                    header.kind() == "do_statement"
                        && !header
                            .named_children(&mut header.walk())
                            .any(|child| child.kind() == "concurrent_statement")
                }) => {}
            _ => return false,
        }
        parent = node.parent();
    }
    false
}

/// Retain real `USE` and `CALL` occurrences and identify direct lexical call candidates.
fn record_reference(
    node: Node<'_>,
    owner: Option<FortranDeclaration<'_>>,
    source: &FortranSource<'_>,
    graph: &mut SymbolGraph,
    references: &mut FortranReferenceFacts<'_>,
) -> bool {
    let (kind, target) = match node.kind() {
        "subroutine_call" => (RelationKind::Calls, node.child_by_field_name("subroutine")),
        "call_expression" | "user_defined_operator" => {
            // Parenthesized references can name a function, array, or constructor.
            // Defined operators can also invoke procedures. Neither invalidates
            // the declarations or explicit CALL bindings we can still prove.
            references.may_hide_calls = true;
            return true;
        }
        "assignment" | "operator" | "defined_io_procedure" | "final_statement" => {
            // These declarations admit implicit calls that can look like an
            // intrinsic operation or scope exit in a different file.
            references.may_hide_calls = true;
            return true;
        }
        "use_statement" => (
            RelationKind::Imports,
            node.named_children(&mut node.walk())
                .find(|child| child.kind() == "module_name"),
        ),
        _ => return true,
    };
    if node.has_error() {
        return false;
    }
    let Some(target_node) = target else {
        return false;
    };
    let Some(target) = source.original_text(target_node) else {
        return false;
    };
    let Some(context) = source.original_text(node) else {
        return false;
    };
    let context = context.chars().take(MAX_SNIPPET_CHARS).collect::<String>();
    let relation = graph.relations.len();
    push_relation_preserving_target(
        graph,
        owner.map_or(MODULE_RELATION_SOURCE, |scope| scope.name),
        target,
        kind,
        node.start_position().row + 1,
        &context,
    );
    if relation == graph.relations.len() {
        return false;
    }
    if let Some(facts) = &mut references.semantics {
        let selector = source.selector(node, node);
        let span = SourceByteSpan {
            start: selector.byte_start,
            end: selector.byte_end,
        };
        if kind == RelationKind::Calls {
            if target_node.kind() == "identifier"
                && let Some(owner) = owner
            {
                if node
                    .parent()
                    .is_some_and(|parent| parent.id() == owner.node_id)
                {
                    references.direct_calls.push(facts.calls.len());
                }
                if let Some(host) = owner.recursive_host
                    && target.eq_ignore_ascii_case(owner.name)
                    && in_recursive_execution_scope(node, owner.node_id)
                {
                    references.recursive_calls.push((facts.calls.len(), host));
                }
            }
            facts.calls.push(SourceCallFact {
                relation,
                span,
                source_span: None,
                owner: owner.map(|scope| scope.ordinal),
                binding: SourceCallBinding::Unresolved,
            });
        } else {
            facts.imports.push(SourceImportFact {
                relation,
                span,
                source_span: None,
                module: repository_module_name(node, target),
                references: Vec::new(),
                rust: None,
                rust_toolchain: None,
            });
        }
    }
    true
}

/// Admit the case-folded repository module when the source does not select an intrinsic.
fn repository_module_name(node: Node<'_>, target: &str) -> Option<String> {
    let nature = node
        .children(&mut node.walk())
        .find_map(|child| match child.kind() {
            "intrinsic" => Some(true),
            "non_intrinsic" => Some(false),
            _ => None,
        });
    let name = target.to_ascii_lowercase();
    let known_intrinsic = matches!(
        name.as_str(),
        "iso_fortran_env"
            | "iso_c_binding"
            | "ieee_arithmetic"
            | "ieee_exceptions"
            | "ieee_features"
    );
    (!nature.unwrap_or(known_intrinsic)).then_some(name)
}

#[cfg(test)]
mod tests {
    use projectatlas_core::symbols::{ParserKind, SymbolKind};

    use crate::extract_symbol_graph;

    #[test]
    fn free_form_fortran_declarations_keep_ownership_and_exact_original_spans() {
        let source = "! dérivé\nmodule Calculation\n  type :: Dataset\n    integer :: size\n  end type Dataset\n  interface compute\n    subroutine external(value)\n      integer :: value\n    end subroutine external\n  end interface compute\ncontains\n  subroutine report(data)\n    type(Dataset) :: data\n  end subroutine report\nend module Calculation\n";
        let graph = extract_symbol_graph("src/calculation.F90", Some("fortran"), source);
        assert_eq!(graph.parser, ParserKind::TreeSitter);
        assert_eq!(
            graph
                .symbols
                .iter()
                .map(|symbol| (symbol.name.as_str(), symbol.kind, symbol.parent.as_deref()))
                .collect::<Vec<_>>(),
            [
                ("Calculation", SymbolKind::Module, None),
                ("Dataset", SymbolKind::Struct, Some("Calculation")),
                ("compute", SymbolKind::Interface, Some("Calculation")),
                ("report", SymbolKind::Function, Some("Calculation")),
            ]
        );
        let procedure = &graph.symbols[3];
        assert_eq!((procedure.line_start, procedure.line_end), (12, 14));
        assert!(procedure.source_selector.is_some_and(|span| {
            span.column_start == 2
                && source[span.byte_start..span.byte_end].starts_with("subroutine report(data)")
                && source[span.byte_start..span.byte_end]
                    .trim_end()
                    .ends_with("end subroutine report")
        }));
    }

    #[test]
    fn fixed_form_fortran_continuations_keep_original_ranges_and_line_endings() {
        let source = "      PROGRAM SAMPLE\r\n      CALL EMIT(1, ! explanation\r\nC commentaire café\r\n     1   2)\r\n      END PROGRAM SAMPLE\r\n";
        let graph = extract_symbol_graph("legacy/Sample.FTN", Some("fortran"), source);
        assert_eq!(graph.parser, ParserKind::TreeSitter);
        assert_eq!(graph.symbols.len(), 1);
        let program = &graph.symbols[0];
        assert_eq!(program.name, "SAMPLE");
        assert_eq!((program.line_start, program.line_end), (1, 5));
        assert!(program.source_selector.is_some_and(|span| {
            span.column_start == 6 && source[span.byte_start..span.byte_end] == source[6..]
        }));
    }

    #[test]
    fn fortran_use_and_call_retain_exact_occurrences_without_guessing_a_binding() {
        let source = "program Analysis\n  use Output, only: display\ncontains\n  subroutine run()\n    value = cache(1)\n    call display(1)\n    call object%display()\n  end subroutine run\nend program Analysis\n";
        let mut facts = crate::SourceSemanticFacts::default();
        let graph = super::extract_graph(
            "analysis.f90",
            Some("fortran"),
            source,
            &mut || Ok::<(), std::convert::Infallible>(()),
            Some(&mut facts),
        )
        .unwrap_or_else(|never| match never {});
        assert_eq!(graph.parser, ParserKind::Fallback);
        assert!(
            graph
                .relations
                .iter()
                .all(|relation| relation.parser == ParserKind::TreeSitter)
        );
        assert_eq!(facts.imports().len(), 1);
        let import = &facts.imports()[0];
        assert_eq!(
            &source[import.span.start..import.span.end],
            "use Output, only: display"
        );
        assert_eq!(graph.relations[import.relation].target_name, "Output");
        assert_eq!(import.module.as_deref(), Some("output"));
        assert_eq!(facts.calls().len(), 2);
        for (call, (target, occurrence)) in facts.calls().iter().zip([
            ("display", "call display(1)"),
            ("object%display", "call object%display()"),
        ]) {
            assert_eq!(graph.relations[call.relation].target_name, target);
            assert_eq!(&source[call.span.start..call.span.end], occurrence);
            assert_eq!(call.owner, Some(1));
            assert_eq!(call.binding, crate::SourceCallBinding::Unresolved);
        }
    }

    #[test]
    fn fortran_interface_use_is_retained_without_a_prototype_definition() {
        let source = "module exports\n  interface compute\n    subroutine callback(value)\n      use iso_c_binding, only: c_int\n      integer(c_int) :: value\n    end subroutine callback\n  end interface compute\nend module exports\n";
        let mut facts = crate::SourceSemanticFacts::default();
        let graph = super::extract_graph(
            "exports.f90",
            Some("fortran"),
            source,
            &mut || Ok::<(), std::convert::Infallible>(()),
            Some(&mut facts),
        )
        .unwrap_or_else(|never| match never {});
        assert_eq!(graph.parser, ParserKind::TreeSitter);
        assert_eq!(graph.symbols.len(), 2);
        assert_eq!(graph.symbols[1].name, "compute");
        assert_eq!(facts.imports().len(), 1);
        let import = &facts.imports()[0];
        assert_eq!(graph.relations[import.relation].source_name, "compute");
        assert_eq!(
            &source[import.span.start..import.span.end],
            "use iso_c_binding, only: c_int"
        );
    }

    #[test]
    fn fortran_intrinsic_modules_cannot_resolve_to_equal_named_repository_modules() {
        let source = "program Analysis\n  use, INTRINSIC :: External_Output\n  use, NON_INTRINSIC :: ISO_C_BINDING\n  use IEEE_ARITHMETIC\nend program Analysis\n";
        let mut facts = crate::SourceSemanticFacts::default();
        let graph = super::extract_graph(
            "analysis.f90",
            Some("fortran"),
            source,
            &mut || Ok::<(), std::convert::Infallible>(()),
            Some(&mut facts),
        )
        .unwrap_or_else(|never| match never {});
        assert_eq!(graph.parser, ParserKind::TreeSitter);
        assert_eq!(
            facts
                .imports()
                .iter()
                .map(|fact| fact.module.as_deref())
                .collect::<Vec<_>>(),
            [None, Some("iso_c_binding"), None]
        );
    }

    #[test]
    fn fortran_only_binds_direct_calls_to_unique_contained_subroutines() {
        let host = "program Driver\n  call ExEcUtE()\n  if (.false.) call Execute()\n  contains\n  subroutine execute()\n  end subroutine execute\n";
        let same_name_other_host =
            "end program Driver\nsubroutine Execute()\nend subroutine Execute\n";
        let duplicate = "  subroutine EXECUTE()\n  end subroutine EXECUTE\n";
        for (prefix, extra, parser, direct) in [
            (
                "",
                "",
                ParserKind::TreeSitter,
                crate::SourceCallBinding::LocalDeclaration(1),
            ),
            (
                "",
                duplicate,
                ParserKind::TreeSitter,
                crate::SourceCallBinding::Unresolved,
            ),
            (
                "include 'unknown.inc'\n",
                "",
                ParserKind::Fallback,
                crate::SourceCallBinding::Unresolved,
            ),
        ] {
            let source = format!("{prefix}{host}{extra}{same_name_other_host}");
            let mut facts = crate::SourceSemanticFacts::default();
            let graph = super::extract_graph(
                "driver.f90",
                Some("fortran"),
                &source,
                &mut || Ok::<(), std::convert::Infallible>(()),
                Some(&mut facts),
            )
            .unwrap_or_else(|never| match never {});
            assert_eq!(graph.parser, parser, "{source}");
            assert_eq!(facts.calls().len(), 2, "{source}");
            assert_eq!(facts.calls()[0].binding, direct, "{source}");
            assert_eq!(
                facts.calls()[1].binding,
                crate::SourceCallBinding::Unresolved,
                "{source}"
            );
        }
    }

    #[test]
    fn fortran_keeps_calls_through_named_generic_interfaces_unresolved() {
        let source = "program driver\n  implicit none\n  interface visit\n    procedure visit, visit_real\n  end interface\n  call visit(1.5)\ncontains\n  subroutine visit(value)\n    integer, intent(in) :: value\n  end subroutine visit\n  subroutine visit_real(value)\n    real, intent(in) :: value\n  end subroutine visit_real\nend program driver\n";
        let mut facts = crate::SourceSemanticFacts::default();
        let graph = super::extract_graph(
            "driver.f90",
            Some("fortran"),
            source,
            &mut || Ok::<(), std::convert::Infallible>(()),
            Some(&mut facts),
        )
        .unwrap_or_else(|never| match never {});
        assert_eq!(graph.parser, ParserKind::TreeSitter);
        assert_eq!(facts.calls().len(), 1);
        let call = &facts.calls()[0];
        assert_eq!(call.binding, crate::SourceCallBinding::Unresolved);
    }

    #[test]
    fn fortran_binds_direct_recursive_subroutine_calls_inside_ordinary_do() {
        let source = "module walker\n  use constants, only: initial_depth\ncontains\n  recursive subroutine traverse(depth)\n    integer, intent(in) :: depth\n    integer :: index\n    do index = 1, depth\n      call traverse(depth - index)\n    end do\n  end subroutine traverse\nend module walker\n";
        let mut facts = crate::SourceSemanticFacts::default();
        let graph = super::extract_graph(
            "walker.f90",
            Some("fortran"),
            source,
            &mut || Ok::<(), std::convert::Infallible>(()),
            Some(&mut facts),
        )
        .unwrap_or_else(|never| match never {});
        assert_eq!(graph.parser, ParserKind::TreeSitter);
        assert_eq!(facts.calls().len(), 1);
        let call = &facts.calls()[0];
        assert_eq!(call.owner, Some(1));
        assert_eq!(call.binding, crate::SourceCallBinding::LocalDeclaration(1));
    }

    #[test]
    fn fortran_recursive_call_binding_respects_import_and_execution_scopes() {
        use crate::SourceCallBinding::{LocalDeclaration, Unresolved};

        let ordinary = "    if (.true.) call traverse()\n";
        let named_interface =
            "  interface traverse\n    module procedure traverse, other\n  end interface\n";
        for (specification, executable, expected) in [
            (
                "  use constants, only: previous => traverse\n",
                ordinary,
                LocalDeclaration(1),
            ),
            (
                "  use constants, only: traverse => previous\n",
                ordinary,
                Unresolved,
            ),
            ("  use constants\n", ordinary, Unresolved),
            (named_interface, ordinary, Unresolved),
            (
                "",
                "    block\n      use constants, only: traverse => other\n      call traverse()\n    end block\n",
                Unresolved,
            ),
            (
                "",
                "    do concurrent (i=1:10)\n      call traverse()\n    end do\n",
                Unresolved,
            ),
            ("", "    call handle%traverse()\n", Unresolved),
            (
                "",
                "    include 'unknown.inc'\n    call traverse()\n",
                Unresolved,
            ),
        ] {
            let source = format!(
                "module walker\n{specification}contains\n  recursive subroutine traverse()\n{executable}  end subroutine traverse\n  subroutine other(value)\n    real, intent(in) :: value\n  end subroutine other\nend module walker\n"
            );
            let mut facts = crate::SourceSemanticFacts::default();
            super::extract_graph(
                "walker.f90",
                Some("fortran"),
                &source,
                &mut || Ok::<(), std::convert::Infallible>(()),
                Some(&mut facts),
            )
            .unwrap_or_else(|never| match never {});
            assert_eq!(facts.calls().len(), 1, "{source}");
            let call = &facts.calls()[0];
            assert_eq!(call.binding, expected, "{source}");
        }
    }

    #[test]
    fn fortran_function_expressions_keep_declarations_and_mark_coverage_partial() {
        let free = "program reporter\n  print *, value()\ncontains\n  integer function value()\n    value = 2\n  end function value\nend program reporter\n";
        let fixed = "      PROGRAM REPORTER\n      PRINT *, VALUE()\n      CONTAINS\n      INTEGER FUNCTION VALUE()\n      VALUE = 2\n      END FUNCTION VALUE\n      END PROGRAM REPORTER\n";
        let defined_operator = "module values\n  interface operator(.plus.)\n    module procedure value\n  end interface\ncontains\n  integer function value(left, right)\n    integer, intent(in) :: left, right\n    value = left + right\n  end function value\n  subroutine report()\n    print *, 1 .plus. 2\n  end subroutine report\nend module values\n";
        for (path, source) in [
            ("reporter.f90", free),
            ("reporter.f", fixed),
            ("values.f90", defined_operator),
        ] {
            let graph = extract_symbol_graph(path, Some("fortran"), source);
            assert_eq!(graph.parser, ParserKind::Fallback, "{path}");
            assert!(graph.symbols.iter().any(|symbol| {
                symbol.name.eq_ignore_ascii_case("value") && symbol.parser == ParserKind::TreeSitter
            }));
            assert!(graph.relations.is_empty());
        }
    }

    #[test]
    fn fortran_implicit_dispatch_declarations_keep_coverage_partial() {
        for (binding, implementation) in [
            (
                "procedure :: apply\n      generic :: assignment(=) => apply",
                "subroutine apply(lhs, rhs)\n    class(item), intent(out) :: lhs\n    integer, intent(in) :: rhs\n  end subroutine apply",
            ),
            (
                "procedure :: apply\n      generic :: operator(+) => apply",
                "integer function apply(lhs, rhs)\n    class(item), intent(in) :: lhs\n    integer, intent(in) :: rhs\n    apply = rhs\n  end function apply",
            ),
            (
                "procedure :: apply\n      generic :: write(formatted) => apply",
                "subroutine apply(dtv, unit, iotype, v_list, iostat, iomsg)\n    class(item), intent(in) :: dtv\n    integer, intent(in) :: unit, v_list(:)\n    character(*), intent(in) :: iotype\n    integer, intent(out) :: iostat\n    character(*), intent(inout) :: iomsg\n  end subroutine apply",
            ),
            (
                "final :: apply",
                "subroutine apply(value)\n    type(item), intent(inout) :: value\n  end subroutine apply",
            ),
        ] {
            let source = format!(
                "module values\n  type :: item\n    integer :: number\n    contains\n      {binding}\n  end type item\ncontains\n  {implementation}\nend module values\n"
            );
            let graph = extract_symbol_graph("values.f90", Some("fortran"), &source);
            assert_eq!(graph.parser, ParserKind::Fallback, "{binding}");
            assert!(graph.symbols.iter().any(|symbol| {
                symbol.name == "apply" && symbol.parser == ParserKind::TreeSitter
            }));
            assert!(graph.relations.is_empty());
        }
    }

    #[test]
    fn suspected_dialects_and_preprocessor_regions_do_not_fabricate_declarations() {
        for fixed in [
            "      PROGRAM SAMPLE\n\tCALL EMIT()\n      END\n",
            "      PROGRAM SAMPLE\n      CALL EMIT('first\n     1second')\n      END\n",
            "      PROGRAM SAMPLE\nC$    CALL EMIT()\n      END\n",
        ] {
            let graph = extract_symbol_graph("legacy/Sample.FTN", Some("fortran"), fixed);
            assert_eq!(graph.parser, ParserKind::Fallback);
            assert!(graph.symbols.is_empty());
        }

        let conditional = "#if EXTERNAL\nmodule conditional\nend module conditional\n#endif\nmodule visible\nend module visible\n";
        let graph = extract_symbol_graph("src/conditional.F90", Some("fortran"), conditional);
        assert_eq!(graph.parser, ParserKind::Fallback);
        assert_eq!(
            graph
                .symbols
                .iter()
                .map(|symbol| symbol.name.as_str())
                .collect::<Vec<_>>(),
            ["visible"]
        );
        assert_eq!(graph.symbols[0].parser, ParserKind::Fallback);
    }
}
