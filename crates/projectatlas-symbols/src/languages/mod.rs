//! Language-specific symbol graph augmenters.

pub(super) mod abap;
mod c_family;
pub(super) mod cobol;
pub(super) mod fortran;
mod fortran_source;
mod gradle;
mod kotlin;
mod objective_c;
pub(super) mod ruby;
pub(super) mod sql;
mod zig;

use projectatlas_core::symbols::{RelationKind, SymbolGraph, SymbolKind};

use crate::{push_relation, push_symbol};

/// Add language-specific facts that are not exposed by the generic node pass.
pub(crate) fn augment_language_graph<E>(
    graph: &mut SymbolGraph,
    content: &str,
    check: &mut impl FnMut() -> Result<(), E>,
) -> Result<(), E> {
    check()?;
    match graph.language.as_deref() {
        Some("kotlin") => {
            kotlin::augment(graph, content, check)?;
            gradle::augment_kotlin(graph, content, check)?;
        }
        Some("objective-c") => objective_c::augment(graph, content, check)?,
        Some("zig") => zig::augment(graph, content, check)?,
        Some("c" | "cpp" | "h" | "hpp") => c_family::augment(graph, content),
        _ => {}
    }
    check()?;
    Ok(())
}

/// Add language-specific fallback facts for languages without a native parser.
pub(crate) fn augment_fallback_language_graph<E>(
    graph: &mut SymbolGraph,
    content: &str,
    check: &mut impl FnMut() -> Result<(), E>,
) -> Result<(), E> {
    check()?;
    match graph.language.as_deref() {
        Some("kotlin") => gradle::augment_kotlin(graph, content, check)?,
        Some("groovy") => gradle::augment_groovy(graph, content, check)?,
        _ => {}
    }
    check()?;
    Ok(())
}

/// Return whether a graph already has a symbol with this exact kind and name.
fn symbol_exists(graph: &SymbolGraph, kind: SymbolKind, name: &str) -> bool {
    graph
        .symbols
        .iter()
        .any(|symbol| symbol.kind == kind && symbol.name == name)
}

/// Attach a parent to a method-like symbol already emitted on the same line.
fn set_method_parent(graph: &mut SymbolGraph, line: usize, parent: &str) {
    if let Some(symbol) = graph.symbols.iter_mut().find(|symbol| {
        matches!(symbol.kind, SymbolKind::Function | SymbolKind::Method)
            && symbol.line_start == line
    }) {
        symbol.kind = SymbolKind::Method;
        symbol.parent = Some(parent.to_string());
    }
}

/// Convert or insert a method symbol for a known parent type.
fn upsert_method_parent(graph: &mut SymbolGraph, line: usize, name: &str, parent: &str) {
    if let Some(symbol) = graph.symbols.iter_mut().find(|symbol| {
        matches!(symbol.kind, SymbolKind::Function | SymbolKind::Method)
            && symbol.line_start == line
            && symbol.name == name
    }) {
        symbol.kind = SymbolKind::Method;
        symbol.parent = Some(parent.to_string());
        return;
    }
    if !symbol_exists(graph, SymbolKind::Method, name) {
        push_symbol(
            graph,
            name,
            SymbolKind::Method,
            line,
            line,
            Some(parent.to_string()),
            Some("language-augment-method"),
            name,
        );
    }
}

/// Add a contains relation between a parent symbol and a child symbol.
fn push_contains_relation(
    graph: &mut SymbolGraph,
    parent: &str,
    child: &str,
    line: usize,
    detail: &str,
) {
    push_relation(graph, parent, child, RelationKind::Contains, line, detail);
}

#[cfg(test)]
mod test_checks {
    use std::{error::Error, fmt};

    pub(super) type TestResult = Result<(), Box<dyn Error>>;

    pub(super) fn verify_condition(condition: bool, message: fmt::Arguments<'_>) -> TestResult {
        if condition {
            Ok(())
        } else {
            Err(message.to_string().into())
        }
    }

    pub(super) fn verify_equality<L, R>(
        left: &L,
        right: &R,
        message: fmt::Arguments<'_>,
    ) -> TestResult
    where
        L: PartialEq<R> + fmt::Debug + ?Sized,
        R: fmt::Debug + ?Sized,
    {
        if left == right {
            Ok(())
        } else {
            Err(format!("{message}: left {left:?}, right {right:?}").into())
        }
    }

    macro_rules! check {
        ($condition:expr $(,)?) => {
            $crate::languages::test_checks::verify_condition(
                $condition, format_args!("{}", stringify!($condition))
            )
        };
        ($condition:expr, $($message:tt)+) => {
            $crate::languages::test_checks::verify_condition($condition, format_args!($($message)+))
        };
    }

    macro_rules! check_eq {
        ($left:expr, $right:expr $(,)?) => {
            $crate::languages::test_checks::verify_equality(
                &$left, &$right, format_args!("{} == {}", stringify!($left), stringify!($right))
            )
        };
        ($left:expr, $right:expr, $($message:tt)+) => {
            $crate::languages::test_checks::verify_equality(&$left, &$right, format_args!($($message)+))
        };
    }

    pub(super) use {check, check_eq};
}
