//! Rust binding for the pinned Tree-sitter ABAP grammar.

use tree_sitter_language::LanguageFn;

unsafe extern "C" {
    fn tree_sitter_abap() -> *const ();
}

/// Native ABAP grammar compiled from the vendored Tree-sitter ABI sources.
///
/// The consumer registers the grammar with Tree-sitter, which checks the ABI.
pub const LANGUAGE: LanguageFn =
    // SAFETY: The bundled generated C export returns the static TSLanguage descriptor.
    unsafe { LanguageFn::from_raw(tree_sitter_abap) };
