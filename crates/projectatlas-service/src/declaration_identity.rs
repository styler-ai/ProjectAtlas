//! Reconcile complete persisted declarations with canonical graph selectors.

use projectatlas_core::graph::{
    GraphContractError, GraphIdentityText, GraphLimitKind, SymbolSelector,
};
use projectatlas_core::symbols::CodeSymbol;
use projectatlas_core::{IndexWorkControl, IndexWorkStage};
use projectatlas_db::{
    AtlasStore, DbError, MAX_SYMBOL_BATCH_DECODED_BYTES, MAX_SYMBOL_BATCH_ROWS,
    SymbolBatchReadBudget, SymbolBatchReadLimit,
};
use projectatlas_symbols::declaration_identity::{
    graph_symbol_signature, qualified_declaration_parents_checked,
};

use crate::{ServiceError, ServiceResult};

impl From<GraphContractError> for ServiceError {
    fn from(error: GraphContractError) -> Self {
        DbError::from(error).into()
    }
}

/// Canonical parent identities in the same parser order as the admitted rows.
pub(super) struct DeclarationParents {
    /// Each row's canonical parent, including authenticated parentless declarations.
    parents: Vec<Option<GraphIdentityText>>,
    /// Upper bound charged to qualification, including its temporary working sets.
    pub(super) peak_bytes: u64,
}

impl DeclarationParents {
    /// Read and qualify one complete owning file for direct navigation.
    pub(super) fn read_file(
        store: &AtlasStore,
        path: &str,
    ) -> ServiceResult<Option<(Vec<CodeSymbol>, Self)>> {
        let read = store.load_symbols_for_paths_bounded(
            &[path.to_owned()],
            SymbolBatchReadBudget::new(1, MAX_SYMBOL_BATCH_ROWS, MAX_SYMBOL_BATCH_DECODED_BYTES)?,
            None,
        )?;
        if let Some(limit) = read.reached_limit {
            return Err(ServiceError::ResourceLimit {
                limit: match limit {
                    SymbolBatchReadLimit::Paths | SymbolBatchReadLimit::Rows => {
                        GraphLimitKind::Rows
                    }
                    SymbolBatchReadLimit::DecodedBytes => GraphLimitKind::IntermediateBytes,
                },
            });
        }
        let parents = Self::load(
            store,
            path,
            &read.rows,
            true,
            MAX_SYMBOL_BATCH_DECODED_BYTES.saturating_sub(read.work.decoded_bytes),
            None,
        )?;
        Ok(parents.map(|parents| (read.rows, parents)))
    }

    /// Qualify one complete persisted file within the caller's remaining byte budget.
    pub(super) fn load(
        store: &AtlasStore,
        path: &str,
        rows: &[CodeSymbol],
        whole_batch: bool,
        byte_budget: u64,
        control: Option<&IndexWorkControl>,
    ) -> ServiceResult<Option<Self>> {
        let Some(metadata) = store.load_source_parse_metadata(path)? else {
            return Ok(None);
        };
        // Bounded display rows filter an internal, parentless coverage marker
        // emitted only by DOCX and PDF. Never excuse a possible truncation.
        let document_marker_omitted = whole_batch
            && matches!(metadata.language.as_deref(), Some("docx" | "pdf"))
            && metadata.symbol_count == rows.len().saturating_add(1);
        if metadata.symbol_count != rows.len() && !document_marker_omitted {
            return Ok(None);
        }
        let mut peak_bytes = 0_u64;
        let mut reserve = |amount| {
            if let Some(control) = control {
                control
                    .check(IndexWorkStage::RepositoryTraversal)
                    .map_err(DbError::from)?;
            }
            peak_bytes = peak_bytes.saturating_add(amount);
            if peak_bytes > byte_budget {
                return Err(ServiceError::ResourceLimit {
                    limit: GraphLimitKind::IntermediateBytes,
                });
            }
            Ok(())
        };
        let parents = qualified_declaration_parents_checked(
            metadata.language.as_deref(),
            rows,
            &mut reserve,
        )?;
        Ok(Some(Self {
            parents,
            peak_bytes,
        }))
    }

    /// Borrow the canonical parent at an authenticated parser ordinal.
    pub(super) fn parent(&self, ordinal: usize) -> Option<&str> {
        self.parents[ordinal]
            .as_ref()
            .map(GraphIdentityText::as_str)
    }

    /// Actual retained parent-vector and string bytes.
    pub(super) fn retained_bytes(&self) -> u64 {
        (self.parents.capacity() * std::mem::size_of::<Option<GraphIdentityText>>()) as u64
            + self
                .parents
                .iter()
                .flatten()
                .map(|parent| parent.as_str().len() as u64)
                .sum::<u64>()
    }

    /// Check all canonical selector fields against the persisted owning declaration.
    pub(super) fn matches(
        &self,
        ordinal: usize,
        row: &CodeSymbol,
        selector: &SymbolSelector,
    ) -> bool {
        row.name == selector.name.as_str()
            && row.kind == selector.kind
            && self.parent(ordinal) == selector.parent.as_ref().map(GraphIdentityText::as_str)
            && graph_symbol_signature(row) == selector.signature.as_str()
    }
}
