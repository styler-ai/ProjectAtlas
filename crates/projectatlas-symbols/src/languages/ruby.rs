//! Grammar-owned Ruby declarations and textual call evidence.

use projectatlas_core::symbols::{MODULE_RELATION_SOURCE, RelationKind, SymbolGraph, SymbolKind};
use tree_sitter::Node;

use crate::{
    ImportReference, ImportSyntax, MAX_SNIPPET_CHARS, SourceByteSpan, SourceImportFact,
    SourceSemanticFacts, node_name, push_relation_preserving_target,
};

/// Built-in Ruby request whose base is the containing source file.
const REQUIRE_RELATIVE: &str = "require_relative";
/// Calls whose first selector can replace the load method.
const METHOD_MUTATORS: &[&str] = &["alias_method", "define_method", "define_singleton_method"];
/// Calls whose name list can replace, hide, or remove the load method.
const VARIADIC_METHOD_MUTATORS: &[&str] = &[
    "attr",
    "attr_reader",
    "attr_accessor",
    "private",
    "protected",
    "private_class_method",
    "remove_method",
    "undef_method",
];
/// Calls that can replace or hide the source-local Kernel constant.
const CONSTANT_MUTATORS: &[&str] = &["const_set", "remove_const", "private_constant"];
/// Calls that evaluate Ruby in a runtime-selected scope.
const SCOPE_EVALUATORS: &[&str] = &[
    "eval",
    "class_eval",
    "module_eval",
    "instance_eval",
    "class_exec",
    "module_exec",
    "instance_exec",
];
/// Calls that invoke or acquire a method named by an argument.
const REFLECTIVE_CALLS: &[&str] = &[
    "send",
    "public_send",
    "__send__",
    "method",
    "public_method",
    "instance_method",
    "public_instance_method",
];

/// Interpret named Ruby declaration nodes independently of other grammars.
pub(crate) fn declaration_kind(kind: &str) -> Option<SymbolKind> {
    match kind {
        "module" => Some(SymbolKind::Module),
        "class" => Some(SymbolKind::Class),
        "method" | "singleton_method" => Some(SymbolKind::Method),
        _ => None,
    }
}

/// Exclude incomplete declarations and receiver scopes that cannot be represented.
pub(crate) fn is_unprovable_scope(node: Node<'_>) -> bool {
    match node.kind() {
        "singleton_method" => node.has_error() || !has_provable_receiver(node, "object"),
        "singleton_class" => node.has_error() || !has_provable_receiver(node, "value"),
        "module" | "class" => {
            node.has_error()
                || !node.child_by_field_name("name").is_some_and(|name| {
                    !name.has_error()
                        && is_constant_path(name)
                        && (name.kind() != "constant" || !in_singleton_namespace(node))
                })
        }
        "method" => {
            node.has_error() || method_container(node).is_some_and(is_runtime_method_container)
        }
        _ => false,
    }
}

/// Blocks preserve the lexical namespace, including the singleton class's own constants.
fn in_singleton_namespace(node: Node<'_>) -> bool {
    std::iter::successors(node.parent(), Node::parent)
        .find(|scope| matches!(scope.kind(), "singleton_class" | "class" | "module"))
        .is_some_and(|scope| scope.kind() == "singleton_class")
}

/// A qualified type name has its own constant namespace, independent of the lexical container.
fn qualified_type_name(node: Node<'_>) -> Option<Node<'_>> {
    if !matches!(node.kind(), "module" | "class") {
        return None;
    }
    node.child_by_field_name("name")
        .filter(|name| name.kind() == "scope_resolution")
}

/// A multi-component namespace needs constant resolution before publishing containment.
pub(crate) fn has_unresolved_declaration_namespace(node: Node<'_>) -> bool {
    qualified_type_name(node).is_some_and(|name| name.child_by_field_name("scope").is_some())
}

/// Prove an explicit constant receiver or an ordinary lexical `self`.
fn has_provable_receiver(node: Node<'_>, field: &str) -> bool {
    let container = method_container(node);
    if container.is_some_and(is_block_scope) {
        return false;
    }
    node.child_by_field_name(field).is_some_and(|receiver| {
        if receiver.kind() == "self" {
            !container.is_some_and(|scope| {
                scope.kind() == "singleton_class" || is_runtime_method_container(scope)
            })
        } else {
            is_constant_path(receiver)
        }
    })
}

/// Ruby constant paths can have an explicit root or another constant as a scope.
fn is_constant_path(mut node: Node<'_>) -> bool {
    for _ in 0..crate::MAX_TREE_SITTER_AST_DEPTH {
        match node.kind() {
            "constant" => return true,
            "scope_resolution" => {
                let Some(scope) = node.child_by_field_name("scope") else {
                    return true;
                };
                node = scope;
            }
            _ => return false,
        }
    }
    false
}

/// Name the lexical declaration that contains a Ruby expression.
pub(crate) fn enclosing_name(mut node: Option<Node<'_>>, content: &str) -> Option<String> {
    while let Some(scope) = node {
        if scope.kind() == "singleton_class"
            && let Some(receiver) = scope.child_by_field_name("value")
            && receiver.kind() != "self"
        {
            return receiver
                .utf8_text(content.as_bytes())
                .ok()
                .map(str::to_owned);
        }
        if declaration_kind(scope.kind()).is_some()
            && let Some(name) = node_name(scope, content)
        {
            return Some(name);
        }
        node = scope.parent();
    }
    None
}

/// Singleton methods on a named constant belong to the explicit receiver.
pub(crate) fn declaration_parent(node: Node<'_>, content: &str) -> Option<String> {
    if qualified_type_name(node).is_some() {
        return None;
    }
    if node.kind() == "singleton_method"
        && let Some(receiver) = node.child_by_field_name("object")
        && receiver.kind() != "self"
    {
        return receiver
            .utf8_text(content.as_bytes())
            .ok()
            .map(str::to_owned);
    }
    enclosing_name(node.parent(), content)
}

/// Recognize singleton methods and methods owned by the nearest singleton class.
pub(crate) fn is_singleton_method(node: Node<'_>) -> bool {
    node.kind() == "singleton_method"
        || (node.kind() == "method"
            && method_container(node).is_some_and(|scope| scope.kind() == "singleton_class"))
}

/// Block invocation can change the receiver without changing lexical nesting.
fn is_block_scope(node: Node<'_>) -> bool {
    matches!(node.kind(), "block" | "do_block" | "lambda")
}

/// Methods and blocks may execute with a runtime-selected receiver.
fn is_runtime_method_container(node: Node<'_>) -> bool {
    matches!(node.kind(), "method" | "singleton_method") || is_block_scope(node)
}

/// Stop at the nearest class, module, or scope that can change `self`.
fn method_container(node: Node<'_>) -> Option<Node<'_>> {
    let mut parent = node.parent();
    while let Some(scope) = parent {
        if matches!(scope.kind(), "singleton_class" | "class" | "module")
            || is_runtime_method_container(scope)
        {
            return Some(scope);
        }
        parent = scope.parent();
    }
    None
}

/// Preserve the actual receiver and method without assigning runtime identity.
pub(crate) fn call_target(node: Node<'_>, content: &str) -> Option<String> {
    if node.has_error() {
        return None;
    }
    let name = node.child_by_field_name("method")?;
    let start = node
        .child_by_field_name("receiver")
        .map_or(name.start_byte(), |receiver| receiver.start_byte());
    let text = content.get(start..name.end_byte())?;
    (text.len() <= MAX_SNIPPET_CHARS).then(|| text.to_owned())
}

/// Determine whether this file provides unmodified static load syntax.
pub(crate) fn allows_relative_imports<E>(
    root: Node<'_>,
    source: &str,
    check: &mut impl FnMut() -> Result<(), E>,
) -> Result<bool, E> {
    if root.has_error() || !source.contains(REQUIRE_RELATIVE) {
        return Ok(false);
    }
    let mut cursor = root.walk();
    loop {
        check()?;
        if cursor.depth() as usize >= crate::MAX_TREE_SITTER_AST_DEPTH
            || can_change_load_binding(cursor.node(), source)
        {
            return Ok(false);
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return Ok(true);
            }
        }
    }
}

/// Reject exact import proof if the source can change the builtin binding.
fn can_change_load_binding(node: Node<'_>, source: &str) -> bool {
    match node.kind() {
        "method" | "singleton_method" => node
            .child_by_field_name("name")
            .is_some_and(|name| name.utf8_text(source.as_bytes()).ok() == Some(REQUIRE_RELATIVE)),
        "class" | "module" => node.child_by_field_name("name").is_some_and(|name| {
            name.utf8_text(source.as_bytes())
                .is_ok_and(|text| text.rsplit("::").next() == Some("Kernel"))
        }),
        "assignment" | "operator_assignment" => {
            node.child_by_field_name("left").is_some_and(|left| {
                left.utf8_text(source.as_bytes()).is_ok_and(|text| {
                    text.split(|character: char| !character.is_alphanumeric() && character != '_')
                        .any(|identifier| identifier == "Kernel")
                })
            })
        }
        "alias" => node
            .child_by_field_name("alias")
            .is_some_and(|name| binding_name_may_match(name, source, REQUIRE_RELATIVE)),
        "undef" => node
            .named_children(&mut node.walk())
            .any(|name| binding_name_may_match(name, source, REQUIRE_RELATIVE)),
        "call" => call_may_change_binding(node, source),
        _ => false,
    }
}

/// Check a mutation's static selector when Ruby supplies a complete name.
fn binding_name_may_match(node: Node<'_>, source: &str, expected: &str) -> bool {
    let Ok(raw) = node.utf8_text(source.as_bytes()) else {
        return true;
    };
    match node.kind() {
        "identifier" | "constant" => raw == expected,
        "simple_symbol" => raw.strip_prefix(':') == Some(expected),
        "string" | "delimited_symbol" => {
            let raw = raw.strip_prefix(':').unwrap_or(raw);
            let Some(quote) = raw.chars().next() else {
                return true;
            };
            if !matches!(quote, '\'' | '"') || raw.contains(['\\', '#']) {
                return true;
            }
            raw.strip_prefix(quote)
                .and_then(|inner| inner.strip_suffix(quote))
                == Some(expected)
        }
        _ => true,
    }
}

/// A runtime value used as a method or constant name may name the load binding.
fn argument_may_name_binding(node: Node<'_>, source: &str, expected: &str) -> bool {
    !matches!(node.kind(), "simple_symbol" | "string" | "delimited_symbol")
        || binding_name_may_match(node, source, expected)
}

/// Recognize source-local operations that can replace the builtin call target.
fn call_may_change_binding(node: Node<'_>, source: &str) -> bool {
    let Some(method) = node
        .child_by_field_name("method")
        .and_then(|name| name.utf8_text(source.as_bytes()).ok())
    else {
        return false;
    };
    if SCOPE_EVALUATORS.contains(&method) {
        return true;
    }
    let variadic_method = VARIADIC_METHOD_MUTATORS.contains(&method);
    let expected = if METHOD_MUTATORS.contains(&method) || variadic_method {
        Some(REQUIRE_RELATIVE)
    } else if CONSTANT_MUTATORS.contains(&method) {
        Some("Kernel")
    } else if REFLECTIVE_CALLS.contains(&method) {
        None
    } else {
        return false;
    };
    let Some(arguments) = node.child_by_field_name("arguments") else {
        // These calls without selectors only set the visibility of future declarations.
        return !matches!(method, "private" | "protected");
    };
    let mut cursor = arguments.walk();
    let mut selectors = arguments
        .named_children(&mut cursor)
        .filter(|argument| argument.kind() != "comment")
        .peekable();
    match expected {
        Some(name) if method == "attr" => {
            let first = selectors.next();
            // Ruby's legacy second argument toggles a writer alongside the reader.
            if selectors
                .peek()
                .is_some_and(|argument| matches!(argument.kind(), "true" | "false"))
            {
                selectors.next();
                if selectors.peek().is_some() {
                    return true;
                }
            }
            first
                .into_iter()
                .chain(selectors)
                .any(|selector| argument_may_name_binding(selector, source, name))
        }
        Some(name) if variadic_method || method == "private_constant" => {
            selectors.any(|selector| argument_may_name_binding(selector, source, name))
        }
        Some(name) => selectors
            .next()
            .is_none_or(|selector| argument_may_name_binding(selector, source, name)),
        None => selectors.next().is_none_or(|selector| {
            METHOD_MUTATORS
                .iter()
                .chain(VARIADIC_METHOD_MUTATORS)
                .chain(CONSTANT_MUTATORS)
                .chain(SCOPE_EVALUATORS)
                .chain(REFLECTIVE_CALLS)
                .any(|candidate| argument_may_name_binding(selector, source, candidate))
        }),
    }
}

/// Admit a literal `require_relative` path with its complete grammar-owned argument.
pub(crate) fn require_relative_target<'source>(
    node: Node<'_>,
    source: &'source str,
) -> Option<&'source str> {
    if node.kind() != "call" || node.has_error() || node.child_by_field_name("block").is_some() {
        return None;
    }
    let method = node.child_by_field_name("method")?;
    if method.utf8_text(source.as_bytes()).ok()? != REQUIRE_RELATIVE {
        return None;
    }
    let top_level = node
        .parent()
        .is_some_and(|parent| parent.kind() == "program");
    let receiver = node
        .child_by_field_name("receiver")
        .map(|receiver| receiver.utf8_text(source.as_bytes()));
    let standard_receiver = matches!(receiver, Some(Ok("::Kernel")))
        || (top_level && matches!(receiver, None | Some(Ok("Kernel"))));
    if !standard_receiver {
        return None;
    }
    let arguments = node.child_by_field_name("arguments")?;
    let mut cursor = arguments.walk();
    let mut args = arguments
        .named_children(&mut cursor)
        .filter(|child| child.kind() != "comment");
    let argument = args.next()?;
    if args.next().is_some() || argument.kind() != "string" {
        return None;
    }
    let mut cursor = argument.walk();
    if argument
        .named_children(&mut cursor)
        .any(|child| child.kind() != "string_content")
    {
        return None;
    }
    let raw = argument.utf8_text(source.as_bytes()).ok()?;
    let quote = raw.chars().next()?;
    if !matches!(quote, '\'' | '"') {
        return None;
    }
    let target = raw.strip_prefix(quote)?.strip_suffix(quote)?;
    let basename = target.rsplit('/').next()?;
    (!target.is_empty()
        && target.len() <= MAX_SNIPPET_CHARS
        && !matches!(basename, "" | "." | "..")
        && !target.starts_with(['/', '~'])
        && !target.contains(['\\', ':'])
        && target.split('/').all(|part| part.trim() == part)
        && !target.chars().any(char::is_control))
    .then_some(target)
}

/// Publish a source-relative import fact without inventing a Ruby local binding.
pub(crate) fn push_relative_import(
    node: Node<'_>,
    source: &str,
    target: &str,
    graph: &mut SymbolGraph,
    facts: Option<&mut SourceSemanticFacts>,
) {
    let relation = graph.relations.len();
    let context = node
        .utf8_text(source.as_bytes())
        .unwrap_or_default()
        .chars()
        .take(MAX_SNIPPET_CHARS)
        .collect::<String>();
    push_relation_preserving_target(
        graph,
        MODULE_RELATION_SOURCE,
        target,
        RelationKind::Imports,
        node.start_position().row + 1,
        &context,
    );
    if graph.relations.len() > relation
        && let Some(facts) = facts
    {
        facts.imports.push(SourceImportFact {
            relation,
            source_span: None,
            span: SourceByteSpan {
                start: node.start_byte(),
                end: node.end_byte(),
            },
            module: Some(target.to_string()),
            references: vec![ImportReference::new(ImportSyntax::Ruby, target, None, "")],
            rust: None,
            rust_toolchain: None,
        });
    }
}
