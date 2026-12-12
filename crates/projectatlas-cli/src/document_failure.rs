//! Preserve the admitted document path and extraction error through command adapters.

use crate::{AgentErrorKind, CliError};
use projectatlas_core::{IndexWorkFailure, IndexWorkResource, IndexWorkStage};
use projectatlas_symbols::{DocumentExtractionError, DocumentLimit};
use serde::Serialize;
use std::fmt;

/// One failed extraction at an admitted repository-relative path.
#[derive(Debug)]
pub(crate) struct DocumentFailure {
    /// Path within the selected source repository.
    path: String,
    /// Stage that initiated this extraction.
    stage: IndexWorkStage,
    /// Original parser or shared operation error.
    source: DocumentExtractionError,
}

impl DocumentFailure {
    /// Attach the file already selected by the indexing or navigation caller.
    pub(crate) fn new(path: &str, stage: IndexWorkStage, source: DocumentExtractionError) -> Self {
        Self {
            path: path.to_owned(),
            stage,
            source,
        }
    }

    /// Report a document's input ceiling before reading or decoding its bytes.
    pub(crate) fn input_limit(path: &str, stage: IndexWorkStage, observed: u64) -> Self {
        Self::new(
            path,
            stage,
            DocumentExtractionError::ResourceLimit {
                limit: DocumentLimit::InputBytes,
                maximum: projectatlas_symbols::MAX_DOCUMENT_COMPRESSED_BYTES,
                observed: usize::try_from(observed).unwrap_or(usize::MAX),
            },
        )
    }

    /// Retain the exact limit or closed extraction reason for structured clients.
    pub(crate) fn detail(&self) -> DocumentFailureDetail {
        let (stage, reason) = match &self.source {
            DocumentExtractionError::Work(IndexWorkFailure::Cancelled { stage }) => {
                (*stage, DocumentFailureReason::Canceled)
            }
            DocumentExtractionError::Work(IndexWorkFailure::DeadlineExceeded { stage }) => {
                (*stage, DocumentFailureReason::DeadlineExceeded)
            }
            DocumentExtractionError::Work(IndexWorkFailure::ResourceLimitExceeded {
                stage,
                resource,
                limit,
                observed,
            }) => (
                *stage,
                DocumentFailureReason::ResourceLimit {
                    resource: resource.to_string(),
                    document_limit: None,
                    maximum: *limit,
                    observed: *observed,
                },
            ),
            DocumentExtractionError::ResourceLimit {
                limit,
                maximum,
                observed,
            } => (
                self.stage,
                DocumentFailureReason::ResourceLimit {
                    resource: index_resource(*limit).to_string(),
                    document_limit: Some(limit.to_string()),
                    maximum: *maximum as u64,
                    observed: *observed as u64,
                },
            ),
            DocumentExtractionError::UnsupportedFormat { .. } => {
                (self.stage, DocumentFailureReason::UnsupportedFormat)
            }
            DocumentExtractionError::MismatchedMagic { .. } => {
                (self.stage, DocumentFailureReason::MismatchedMagic)
            }
            DocumentExtractionError::EncryptedPdf => {
                (self.stage, DocumentFailureReason::EncryptedPdf)
            }
            DocumentExtractionError::UnsupportedPdfInput => {
                (self.stage, DocumentFailureReason::UnsupportedPdfInput)
            }
            DocumentExtractionError::Malformed { .. } => {
                (self.stage, DocumentFailureReason::Malformed)
            }
            DocumentExtractionError::InvalidDocxPackage { .. } => {
                (self.stage, DocumentFailureReason::InvalidDocxPackage)
            }
            DocumentExtractionError::UnsupportedDocxInput { .. } => {
                (self.stage, DocumentFailureReason::UnsupportedDocxInput)
            }
        };
        DocumentFailureDetail {
            path: self.path.clone(),
            stage: stage.to_string(),
            reason,
        }
    }
}

impl DocumentFailure {
    /// Preserve the reason and the useful end of the filename in a bounded task message.
    pub(crate) fn bounded_task_message(&self, maximum: usize) -> String {
        const SEPARATOR: &str = " in ";
        let reason = self.reason_message();
        let mut message: String = reason.escape_debug().take(maximum / 2).collect();
        let remaining = maximum.saturating_sub(message.chars().count() + SEPARATOR.len());
        if remaining > 0 {
            message.push_str(SEPARATOR);
            let path: String = self.path.escape_debug().collect();
            let path_length = path.chars().count();
            let truncated = path_length > remaining;
            if truncated {
                message.push('…');
            }
            let kept = remaining - usize::from(truncated);
            message.extend(path.chars().skip(path_length.saturating_sub(kept)));
        }
        message
    }

    /// Keep the existing work-resource wording while exposing the precise parser resource.
    fn reason_message(&self) -> String {
        match &self.source {
            DocumentExtractionError::ResourceLimit {
                limit,
                observed,
                maximum,
            } => format!(
                "{} ({limit})",
                IndexWorkFailure::resource_limit(
                    self.stage,
                    index_resource(*limit),
                    *maximum as u64,
                    *observed as u64,
                ),
            ),
            source => source.to_string(),
        }
    }
}

impl fmt::Display for DocumentFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "document extraction failed for {}: {}",
            self.path.escape_debug(),
            self.reason_message(),
        )
    }
}

impl std::error::Error for DocumentFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.source {
            DocumentExtractionError::Work(source) => Some(source),
            source => Some(source),
        }
    }
}

/// Keep the existing work-resource vocabulary alongside the exact parser resource.
fn index_resource(limit: DocumentLimit) -> IndexWorkResource {
    match limit {
        DocumentLimit::FactCount => IndexWorkResource::SymbolRows,
        DocumentLimit::ExecutionFuel => IndexWorkResource::ParserFuel,
        DocumentLimit::ParserWorkBytes => IndexWorkResource::ParserWorkBytes,
        DocumentLimit::OutputBytes => IndexWorkResource::OutputBytes,
        DocumentLimit::EntryCount | DocumentLimit::NestingDepth => IndexWorkResource::Entries,
        DocumentLimit::InputBytes
        | DocumentLimit::CompressedBytes
        | DocumentLimit::ExpandedBytes
        | DocumentLimit::MemoryBytes => IndexWorkResource::SourceBytes,
    }
}

/// File-specific error metadata shared by synchronous commands, init and task status.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct DocumentFailureDetail {
    /// Exact repository-relative path.
    path: String,
    /// Stage that observed the failure.
    stage: String,
    /// Closed parser or operation failure type.
    #[serde(flatten)]
    reason: DocumentFailureReason,
}

/// Stable failure kinds at the document adapter boundary.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
enum DocumentFailureReason {
    /// Shared operation cancellation.
    Canceled,
    /// Operation deadline or elapsed-time limit from the document parser.
    DeadlineExceeded,
    /// A finite parser or operation resource limit.
    ResourceLimit {
        /// Resource used by the existing work diagnostics.
        resource: String,
        /// Original parser resource when this is a document limit.
        #[serde(skip_serializing_if = "Option::is_none")]
        document_limit: Option<String>,
        /// Configured inclusive bound.
        maximum: u64,
        /// Observed resource work.
        observed: u64,
    },
    /// No supported document parser owns the input format.
    UnsupportedFormat,
    /// Input bytes and declared format disagree.
    MismatchedMagic,
    /// The parser refused an encrypted PDF.
    EncryptedPdf,
    /// The PDF uses unsupported text semantics.
    UnsupportedPdfInput,
    /// An admitted format failed structural validation.
    Malformed,
    /// DOCX packaging failed validation.
    InvalidDocxPackage,
    /// The DOCX input uses unsupported features.
    UnsupportedDocxInput,
}

/// The document failure envelope shared by CLI and MCP.
#[derive(Serialize)]
pub(crate) struct DocumentFailureResponse {
    /// Error message and typed document diagnostic.
    error: DocumentFailureResponsePayload,
}

/// Preserve the established error kind while adding document details.
#[derive(Serialize)]
struct DocumentFailureResponsePayload {
    /// The existing generic error kind.
    kind: AgentErrorKind,
    /// Human-readable diagnostic.
    message: String,
    /// Path and reason for structured consumers.
    document_failure: DocumentFailureDetail,
}

/// Return shared structured failure metadata for a document error.
pub(crate) fn response(error: &CliError) -> Option<DocumentFailureResponse> {
    let CliError::Document(failure) = error else {
        return None;
    };
    Some(DocumentFailureResponse {
        error: DocumentFailureResponsePayload {
            kind: AgentErrorKind::Error,
            message: failure.to_string(),
            document_failure: failure.detail(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error as _;

    #[test]
    fn bounded_task_message_keeps_reason_and_filename() {
        let path = format!("{}quarterly table.pdf", "long-component/".repeat(75));
        let failure = DocumentFailure::new(
            &path,
            IndexWorkStage::TextIndex,
            DocumentExtractionError::ResourceLimit {
                limit: DocumentLimit::ExecutionFuel,
                observed: 101,
                maximum: 100,
            },
        );
        let message = failure.bounded_task_message(512);
        assert!(message.chars().count() <= 512);
        assert!(message.contains("parser_fuel") && message.contains("execution_fuel"));
        assert!(message.ends_with("quarterly table.pdf"));
        assert_eq!(failure.detail().path, path);
    }

    #[test]
    fn document_cancellation_retains_the_original_index_work_error() {
        let interception = IndexWorkFailure::Cancelled {
            stage: IndexWorkStage::TextIndex,
        };
        let cli = CliError::from(Box::new(DocumentFailure::new(
            "docs/table.pdf",
            IndexWorkStage::TextIndex,
            DocumentExtractionError::Work(interception),
        )));
        let failure = cli.source().and_then(std::error::Error::source);
        assert_eq!(
            failure.and_then(|source| source.downcast_ref::<IndexWorkFailure>()),
            Some(&interception),
        );
    }
}
