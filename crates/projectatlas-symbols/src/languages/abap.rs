//! Grammar-owned ABAP class, interface, and method source selectors.

use std::collections::BTreeMap;

use projectatlas_core::symbols::{ParserKind, RelationKind, SymbolGraph, SymbolKind};
use tree_sitter::Node;

use crate::{
    MAX_TREE_SITTER_AST_DEPTH, SourceByteSpan, SourceCallBinding, SourceCallFact,
    SourceDependencyFact, SourceSemanticFacts, compact_symbol_identity, empty_graph,
    mark_graph_fallback, normalize_source_selector_columns, parse_source_program,
    push_relation_preserving_target, push_symbol_with_metadata, tree_sitter_language,
    tree_source_selector,
};

/// Extract declared ABAP scopes using original UTF-8 bytes.
pub(crate) fn extract_graph<E>(
    path: &str,
    language: Option<&str>,
    source: &str,
    check: &mut impl FnMut() -> Result<(), E>,
    semantics: Option<&mut SourceSemanticFacts>,
) -> Result<SymbolGraph, E> {
    let Some(grammar) = tree_sitter_language("abap") else {
        return Ok(empty_graph(path, language, ParserKind::Fallback));
    };
    let Some(tree) = parse_source_program(&grammar, source, None, check)? else {
        return Ok(empty_graph(path, language, ParserKind::Fallback));
    };
    let mut graph = empty_graph(path, language, ParserKind::TreeSitter);
    let root = tree.root_node();
    let mut references = ReferenceEvidence {
        semantics,
        ..ReferenceEvidence::default()
    };
    let complete = visit(root, 0, None, source, &mut graph, &mut references, check)?;
    if root.has_error() || !complete || graph.symbols.is_empty() {
        mark_graph_fallback(&mut graph);
    } else {
        references.bind_same_class_calls(&graph, check)?;
    }
    normalize_source_selector_columns(&mut graph, source, check)?;
    Ok(graph)
}

/// Exact enclosing declared scope for source-owned methods and dependencies.
#[derive(Clone, Copy)]
struct Scope<'source> {
    /// Original ABAP class or interface name.
    name: &'source str,
    /// The class declaration ordinal, present inside its definition.
    class_definition: Option<usize>,
}

/// Exact declarations and implementation ordinals of one source-local ABAP class.
#[derive(Default)]
struct ClassEvidence {
    /// Number of full class definitions with this case-folded name.
    definitions: usize,
    /// Number of class implementation blocks with this case-folded name.
    implementations: usize,
    /// Whether a static method declaration is unique after folding its name.
    static_methods: BTreeMap<String, bool>,
    /// Unique plain method body ordinal, or a duplicate or unsupported body.
    bodies: BTreeMap<String, Option<usize>>,
}

/// Scope evidence collected from the same exact source as the occurrences.
#[derive(Default)]
struct ReferenceEvidence<'a> {
    /// Shared source-ordinal and byte-range facts when the caller requests them.
    semantics: Option<&'a mut SourceSemanticFacts>,
    /// Case-folded class names within the selected file.
    classes: BTreeMap<String, ClassEvidence>,
    /// A source insertion in a method body makes local lexical binding incomplete.
    opaque_expansion: bool,
}

impl ReferenceEvidence<'_> {
    /// Accept only one full same-class definition, one implementation block and a unique body.
    fn bind_same_class_calls<E>(
        &mut self,
        graph: &SymbolGraph,
        check: &mut impl FnMut() -> Result<(), E>,
    ) -> Result<(), E> {
        let Some(facts) = self.semantics.as_deref_mut() else {
            return Ok(());
        };
        if self.opaque_expansion {
            return Ok(());
        }
        for call in &mut facts.calls {
            check()?;
            if let Some(owner) = call.owner.and_then(|ordinal| graph.symbols.get(ordinal))
                && let Some(relation) = graph.relations.get(call.relation)
                && let Some((receiver, method)) = relation.target_name.split_once("=>")
                && owner
                    .parent
                    .as_deref()
                    .is_some_and(|class| class.eq_ignore_ascii_case(receiver))
                && let Some(class) = self.classes.get(&receiver.to_ascii_lowercase())
                && class.definitions == 1
                && class.implementations == 1
            {
                let method = method.to_ascii_lowercase();
                if class.static_methods.get(&method) == Some(&true)
                    && let Some(Some(target)) = class.bodies.get(&method)
                {
                    call.binding = SourceCallBinding::LocalDeclaration(*target);
                }
            }
        }
        Ok(())
    }
}

/// Retain positive declaration nodes and keep malformed or imported source partial.
fn visit<'source, E>(
    node: Node<'_>,
    depth: usize,
    mut owner: Option<Scope<'source>>,
    source: &'source str,
    graph: &mut SymbolGraph,
    references: &mut ReferenceEvidence<'_>,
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
            let ordinal = graph.symbols.len();
            if let Some((kind, detail)) = declaration
                && !record_declaration(
                    node,
                    name,
                    kind,
                    detail,
                    owner.map(|scope| scope.name),
                    source,
                    graph,
                )
            {
                return Ok(false);
            }
            if references.semantics.is_some() && owner.is_none() {
                match node.kind() {
                    "class_definition" => {
                        references
                            .classes
                            .entry(name.to_ascii_lowercase())
                            .or_default()
                            .definitions += 1;
                    }
                    "class_implementation" => {
                        references
                            .classes
                            .entry(name.to_ascii_lowercase())
                            .or_default()
                            .implementations += 1;
                    }
                    _ => {}
                }
            }
            owner = Some(Scope {
                name,
                class_definition: (node.kind() == "class_definition").then_some(ordinal),
            });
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
            let ordinal = graph.symbols.len();
            let complete = record_declaration(
                node,
                name,
                SymbolKind::Method,
                detail,
                Some(owner.name),
                source,
                graph,
            ) && !node.has_error();
            if complete {
                let implementation = node.kind() == "method_implementation";
                let plain_body = implementation && has_plain_method_header(node, source);
                if let Some(class) = references.classes.get_mut(&owner.name.to_ascii_lowercase()) {
                    if detail == "abap-class-method-declaration" && owner.class_definition.is_some()
                    {
                        class
                            .static_methods
                            .entry(name.to_ascii_lowercase())
                            .and_modify(|unique| *unique = false)
                            .or_insert(true);
                    }
                    if implementation
                        && node
                            .parent()
                            .is_some_and(|parent| parent.kind() == "class_implementation")
                    {
                        class
                            .bodies
                            .entry(name.to_ascii_lowercase())
                            .and_modify(|body| *body = None)
                            .or_insert(plain_body.then_some(ordinal));
                    }
                }
                if plain_body
                    && !record_method_calls(node, ordinal, source, graph, references, check)?
                {
                    return Ok(false);
                }
            }
            return Ok(complete);
        }
        "statement" => {
            if node
                .parent()
                .is_some_and(|parent| parent.kind() == "class_definition")
                && let Some(ordinal) = owner.and_then(|scope| scope.class_definition)
                && let Some(target) = interface_dependency(node, source)
                && !record_reference(
                    ordinal,
                    target.byte_range(),
                    target,
                    RelationKind::DependsOn,
                    source,
                    graph,
                    references.semantics.as_deref_mut(),
                )
            {
                return Ok(false);
            }
        }
        _ => {}
    }
    for child in node.named_children(&mut node.walk()) {
        if !visit(child, depth + 1, owner, source, graph, references, check)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Read a plain INTERFACES declaration without inferring generated or chained interfaces.
fn interface_dependency<'tree>(node: Node<'tree>, source: &str) -> Option<Node<'tree>> {
    if node.has_error() {
        return None;
    }
    let mut cursor = node.walk();
    let mut tokens = node
        .named_children(&mut cursor)
        .filter(|child| !child.is_extra());
    let keyword = tokens.next()?;
    let target = tokens.next()?;
    (node_text(keyword, source).eq_ignore_ascii_case("interfaces")
        && target.kind() == "identifier"
        && tokens.next().is_none())
    .then_some(target)
}

/// Admit ordinary METHOD name. headers without AMDP or qualified method clauses.
fn has_plain_method_header(node: Node<'_>, source: &str) -> bool {
    let mut cursor = node.walk();
    let mut parts = node.children(&mut cursor).filter(|child| !child.is_extra());
    let (Some(keyword), Some(name), Some(period)) = (parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    node_text(keyword, source).eq_ignore_ascii_case("method")
        && name.kind() == "identifier"
        && period.kind() == "."
}

/// Read exact standalone call operands in a plain ABAP method body.
fn record_method_calls<E>(
    node: Node<'_>,
    ordinal: usize,
    source: &str,
    graph: &mut SymbolGraph,
    references: &mut ReferenceEvidence<'_>,
    check: &mut impl FnMut() -> Result<(), E>,
) -> Result<bool, E> {
    let mut cursor = node.walk();
    for statement in node
        .named_children(&mut cursor)
        .filter(|child| child.kind() == "statement")
    {
        check()?;
        if is_opaque_source_boundary(statement, source) {
            references.opaque_expansion = true;
            break;
        }
        if is_embedded_sql(statement, source) {
            break;
        }
        if let Some((receiver, target)) = static_call_nodes(statement, source)
            && !record_reference(
                ordinal,
                receiver.start_byte()..target.end_byte(),
                target,
                RelationKind::Calls,
                source,
                graph,
                references.semantics.as_deref_mut(),
            )
        {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Keep embedded SQL bodies out of the ABAP statement extractor.
fn is_embedded_sql(node: Node<'_>, source: &str) -> bool {
    let mut cursor = node.walk();
    let mut tokens = node
        .named_children(&mut cursor)
        .filter(|child| !child.is_extra());
    tokens
        .next()
        .is_some_and(|word| node_text(word, source).eq_ignore_ascii_case("exec"))
        && tokens
            .next()
            .is_some_and(|word| node_text(word, source).eq_ignore_ascii_case("sql"))
}

/// Match a clean whole Class=>Method(…) statement or the bare legacy CALL METHOD form.
fn static_call_nodes<'tree>(node: Node<'tree>, source: &str) -> Option<(Node<'tree>, Node<'tree>)> {
    if node.has_error() {
        return None;
    }
    let mut cursor = node.walk();
    let mut tokens = node
        .named_children(&mut cursor)
        .filter(|child| !child.is_extra());
    let first = tokens.next()?;
    let legacy = node_text(first, source).eq_ignore_ascii_case("call");
    let receiver = if legacy {
        let method_keyword = tokens.next()?;
        if !node_text(method_keyword, source).eq_ignore_ascii_case("method") {
            return None;
        }
        tokens.next()?
    } else {
        first
    };
    let operator = tokens.next()?;
    let target = tokens.next()?;
    if receiver.kind() != "identifier"
        || operator.kind() != "operator"
        || node_text(operator, source) != "=>"
        || target.kind() != "identifier"
        || !source[receiver.end_byte()..operator.start_byte()]
            .trim_ascii()
            .is_empty()
        || !source[operator.end_byte()..target.start_byte()]
            .trim_ascii()
            .is_empty()
        || (!legacy && tokens.next()?.kind() != "parenthesized_group")
        || tokens.next().is_some()
    {
        return None;
    }
    Some((receiver, target))
}

/// Publish an unresolved operand with its exact original span and declaration index.
fn record_reference(
    owner: usize,
    bytes: std::ops::Range<usize>,
    target: Node<'_>,
    kind: RelationKind,
    source: &str,
    graph: &mut SymbolGraph,
    semantics: Option<&mut SourceSemanticFacts>,
) -> bool {
    let relation = graph.relations.len();
    let Some(symbol) = graph.symbols.get(owner) else {
        return false;
    };
    let name = symbol.name.clone();
    let original = &source[bytes.clone()];
    let target_name = original.split_ascii_whitespace().collect::<String>();
    push_relation_preserving_target(
        graph,
        &name,
        &target_name,
        kind,
        target.start_position().row + 1,
        original,
    );
    if graph.relations.len() == relation {
        return false;
    }
    if let Some(facts) = semantics {
        let span = SourceByteSpan {
            start: bytes.start,
            end: bytes.end,
        };
        match kind {
            RelationKind::Calls => facts.calls.push(SourceCallFact {
                relation,
                span,
                source_span: None,
                owner: Some(owner),
                binding: SourceCallBinding::Unresolved,
            }),
            RelationKind::DependsOn => facts.dependencies.push(SourceDependencyFact {
                relation,
                span,
                source_span: None,
                owner: Some(owner),
                target: None,
            }),
            _ => {}
        }
    }
    true
}

/// Read a token already admitted by the selected grammar.
fn node_text<'source>(node: Node<'_>, source: &'source str) -> &'source str {
    &source[node.byte_range()]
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

    use super::super::test_checks::{TestResult, check, check_eq};
    use super::*;

    #[test]
    fn abap_outline_retains_exact_chained_methods_and_qualified_implementation() -> TestResult {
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
        let graph = extract_graph(
            "zcl_worker.ABAP",
            Some("abap"),
            source,
            &mut || Ok::<(), Infallible>(()),
            None,
        )
        .unwrap_or_else(|never| match never {});
        check_eq!(graph.parser, ParserKind::TreeSitter)?;
        check_eq!(graph.symbols.len(), 6)?;
        check_eq!(graph.symbols[0].name, "zif_worker")?;
        for (index, name) in [(1, "run"), (2, "finish")] {
            check_eq!(graph.symbols[index].name, name)?;
            check_eq!(graph.symbols[index].parent.as_deref(), Some("zif_worker"))?;
        }
        check_eq!(graph.symbols[3].kind, SymbolKind::Class)?;
        check_eq!(
            graph.symbols[4].detail.as_deref(),
            Some("abap-class-method-declaration")
        )?;
        let implementation = &graph.symbols[5];
        check_eq!(implementation.name, "zif_worker~run")?;
        check_eq!(implementation.parent.as_deref(), Some("zcl_worker"))?;
        let selector = implementation
            .source_selector
            .ok_or("expected ABAP byte selector")?;
        check!(
            source[selector.byte_start..selector.byte_end].starts_with("METHOD zif_worker~run.")
        )?;
        check!(source[selector.byte_start..selector.byte_end].ends_with("ENDMETHOD."))?;
        check_eq!(graph.relations.len(), 1)?;
        check_eq!(graph.relations[0].kind, RelationKind::DependsOn)?;
        check_eq!(graph.relations[0].target_name, "zif_worker")?;
        Ok(())
    }

    #[test]
    fn abap_opaque_source_boundary_keeps_only_the_previous_outline() {
        let source = "INTERFACE zif_kept. ENDINTERFACE.\nDEFINE generated.\nCLASS zcl_hidden DEFINITION. ENDCLASS.\nEND-OF-DEFINITION.\n";
        let graph = extract_graph(
            "report.abap",
            Some("abap"),
            source,
            &mut || Ok::<(), Infallible>(()),
            None,
        )
        .unwrap_or_else(|never| match never {});
        assert_eq!(graph.parser, ParserKind::Fallback);
        assert_eq!(graph.symbols.len(), 1);
        assert_eq!(graph.symbols[0].name, "zif_kept");
    }

    #[test]
    fn abap_standalone_calls_and_interfaces_leave_unproved_targets_unresolved() -> TestResult {
        let source = concat!(
            "INTERFACE zif_worker. ENDINTERFACE.\r\n",
            "CLASS zcl_worker DEFINITION.\r\n",
            "  PUBLIC SECTION.\r\n",
            "  INTERFACES zif_worker.\r\n",
            "  CLASS-METHODS run.\r\n",
            "ENDCLASS.\r\n",
            "CLASS zcl_worker IMPLEMENTATION.\r\n",
            "  METHOD run.\r\n",
            "    zcl_worker => make( ).\r\n",
            "    CALL METHOD zcl_other=>legacy.\r\n",
            "    lv_code = zcl_other=>code.\r\n",
            "    lo_reference->dynamic( ).\r\n",
            "    WRITE 'zcl_hidden=>no( ).'.\r\n",
            "    \" zcl_comment=>no( ).\r\n",
            "    CALL METHOD (lv_class)=>(lv_method).\r\n",
            "    EXEC SQL.\r\n",
            "      zcl_embedded=>no( ).\r\n",
            "    ENDEXEC.\r\n",
            "    zcl_later=>withheld( ).\r\n",
            "  ENDMETHOD.\r\n",
            "ENDCLASS.\r\n",
        );
        let mut facts = SourceSemanticFacts::default();
        let graph = extract_graph(
            "worker.abap",
            Some("abap"),
            source,
            &mut || Ok::<(), Infallible>(()),
            Some(&mut facts),
        )
        .unwrap_or_else(|never| match never {});
        check_eq!(facts.dependencies().len(), 1)?;
        let dependency = &facts.dependencies()[0];
        let relation = &graph.relations[dependency.relation];
        check_eq!(relation.kind, RelationKind::DependsOn)?;
        check_eq!(relation.target_name, "zif_worker")?;
        check_eq!(
            &source[dependency.span.start..dependency.span.end],
            "zif_worker"
        )?;
        check_eq!(
            graph.symbols[dependency.owner.ok_or("class owner")?].name,
            "zcl_worker"
        )?;

        check_eq!(facts.calls().len(), 2)?;
        for (call, (operand, target)) in facts.calls().iter().zip([
            ("zcl_worker => make", "zcl_worker=>make"),
            ("zcl_other=>legacy", "zcl_other=>legacy"),
        ]) {
            check_eq!(graph.relations[call.relation].target_name, target)?;
            check_eq!(&source[call.span.start..call.span.end], operand)?;
            check_eq!(graph.symbols[call.owner.ok_or("method owner")?].name, "run")?;
            check_eq!(call.binding, SourceCallBinding::Unresolved)?;
        }
        Ok(())
    }

    #[test]
    fn static_method_binds_only_to_one_proved_body_in_the_enclosing_class() -> TestResult {
        let source = concat!(
            "CLASS zcl_worker DEFINITION.\n",
            "  PUBLIC SECTION.\n",
            "  CLASS-METHODS: run, make.\n",
            "ENDCLASS.\n",
            "CLASS zcl_worker IMPLEMENTATION.\n",
            "  METHOD run.\n",
            "    ZCL_WORKER=>MAKE( ).\n",
            "    zcl_other=>make( ).\n",
            "  ENDMETHOD.\n",
            "  METHOD make. ENDMETHOD.\n",
            "ENDCLASS.\n",
            "CLASS zcl_other DEFINITION.\n",
            "  PUBLIC SECTION.\n",
            "  CLASS-METHODS make.\n",
            "ENDCLASS.\n",
            "CLASS zcl_other IMPLEMENTATION.\n",
            "  METHOD make. ENDMETHOD.\n",
            "ENDCLASS.\n",
        );
        let parse = |text: &str| {
            let mut facts = SourceSemanticFacts::default();
            let graph = extract_graph(
                "worker.abap",
                Some("abap"),
                text,
                &mut || Ok::<(), Infallible>(()),
                Some(&mut facts),
            )
            .unwrap_or_else(|never| match never {});
            (graph, facts)
        };
        let (graph, facts) = parse(source);
        check_eq!(facts.calls().len(), 2)?;
        let SourceCallBinding::LocalDeclaration(target) = facts.calls()[0].binding else {
            return Err("expected the unique implementation ordinal".into());
        };
        check_eq!(graph.symbols[target].parent.as_deref(), Some("zcl_worker"))?;
        check_eq!(graph.symbols[target].name, "make")?;
        check_eq!(
            graph.symbols[target].detail.as_deref(),
            Some("abap-method-implementation")
        )?;
        check_eq!(facts.calls()[1].binding, SourceCallBinding::Unresolved)?;

        for ambiguous in [
            source.replace("run, make.", "run, make, MAKE."),
            source.replace("METHOD make. ENDMETHOD.", "METHOD missing. ENDMETHOD."),
            source.replace(
                "METHOD make. ENDMETHOD.",
                "METHOD make. ENDMETHOD. METHOD MAKE. ENDMETHOD.",
            ),
        ] {
            let (_, facts) = parse(&ambiguous);
            check_eq!(facts.calls()[0].binding, SourceCallBinding::Unresolved)?;
        }
        Ok(())
    }
}
