//! Bounded fixed-form adaptation for the free-form Fortran grammar.

use std::borrow::Cow;
use std::ops::Range;

use projectatlas_core::symbols::SymbolSourceSelector;
use tree_sitter::Node;

/// Width of the fixed-format statement label field.
const LABEL_COLUMNS: usize = 5;
/// Zero-based byte index where the statement begins.
const STATEMENT_COLUMN: usize = 6;
/// Exclusive end of the standard statement field.
const STATEMENT_END: usize = 72;
/// Exclusive end of the standard record including the sequence field.
const RECORD_END: usize = 80;

/// The exact source and its parser view, with inserted continuation byte positions.
pub(super) struct FortranSource<'a> {
    /// Current source bytes used for all reported anchors and signatures.
    original: &'a str,
    /// Original free form or an adapted fixed-form buffer for the parser.
    parser_text: Cow<'a, str>,
    /// Sorted parser offsets of synthetic ampersands.
    continuation_bytes: Vec<usize>,
}

impl<'a> FortranSource<'a> {
    /// Retain the original bytes as the parser input when no adaptation is needed.
    pub(super) fn free(source: &'a str) -> Self {
        Self {
            original: source,
            parser_text: Cow::Borrowed(source),
            continuation_bytes: Vec::new(),
        }
    }

    /// Adapt standard records while remaining conservative about dialect extensions.
    pub(super) fn fixed<E>(
        source: &'a str,
        check: &mut impl FnMut() -> Result<(), E>,
    ) -> Result<Option<Self>, E> {
        let mut records = source.as_bytes().to_vec();
        let mut previous_statement = None;
        let mut original_insertions = Vec::new();
        let mut offset = 0;
        for physical_record in source.split_inclusive('\n') {
            check()?;
            let start = offset;
            offset += physical_record.len();
            let record = physical_record.trim_end_matches(['\r', '\n']).as_bytes();
            if record.iter().all(|byte| *byte == b' ') {
                continue;
            }
            if matches!(record.first(), Some(b'c' | b'C' | b'*' | b'!')) {
                if record.get(1) == Some(&b'$') {
                    return Ok(None);
                }
                records[start] = b'!';
                continue;
            }
            if !record.is_ascii() || record.contains(&b'\t') || record.len() > RECORD_END {
                return Ok(None);
            }
            let Some(label) = record.get(..LABEL_COLUMNS) else {
                return Ok(None);
            };
            if !label
                .iter()
                .all(|byte| *byte == b' ' || byte.is_ascii_digit())
            {
                return Ok(None);
            }
            let Some(statement) = record.get(STATEMENT_COLUMN..record.len().min(STATEMENT_END))
            else {
                return Ok(None);
            };
            if let Some(sequence) = record.get(STATEMENT_END..) {
                if !sequence
                    .iter()
                    .all(|byte| *byte == b' ' || byte.is_ascii_digit())
                {
                    return Ok(None);
                }
                records[start + STATEMENT_END..start + record.len()].fill(b' ');
            }
            let Some(end) = statement_end_before_comment(statement) else {
                return Ok(None);
            };
            if end == 0 {
                continue;
            }
            let continuation = record[LABEL_COLUMNS];
            if matches!(continuation, b' ' | b'0') {
                records[start + LABEL_COLUMNS] = b' ';
            } else {
                if !label.iter().all(|byte| *byte == b' ') {
                    return Ok(None);
                }
                let Some(previous) = previous_statement else {
                    return Ok(None);
                };
                if !matches!(records[previous - 1], b',' | b'(' | b'=' | b'+' | b'-') {
                    return Ok(None);
                }
                original_insertions.push(previous);
                records[start + LABEL_COLUMNS] = b'&';
            }
            previous_statement = Some(start + STATEMENT_COLUMN + end);
        }

        let mut parser_bytes = Vec::with_capacity(records.len() + original_insertions.len());
        let mut continuation_bytes = Vec::with_capacity(original_insertions.len());
        let mut copied = 0;
        for position in original_insertions {
            check()?;
            parser_bytes.extend_from_slice(&records[copied..position]);
            continuation_bytes.push(parser_bytes.len());
            parser_bytes.push(b'&');
            copied = position;
        }
        parser_bytes.extend_from_slice(&records[copied..]);
        Ok(String::from_utf8(parser_bytes).ok().map(|text| Self {
            original: source,
            parser_text: Cow::Owned(text),
            continuation_bytes,
        }))
    }

    /// Borrow the derived text for the Tree-sitter parse.
    pub(super) fn parser_text(&self) -> &str {
        self.parser_text.as_ref()
    }

    /// Slice a parser node using the corresponding original byte range.
    pub(super) fn original_text(&self, node: Node<'_>) -> Option<&'a str> {
        self.original.get(self.original_range(node.byte_range()))
    }

    /// Apply both conversions before publishing a selector against original bytes.
    pub(super) fn selector(&self, start: Node<'_>, end: Node<'_>) -> SymbolSourceSelector {
        let from = start.start_byte();
        let to = end.end_byte();
        let original = self.original_range(from..to);
        SymbolSourceSelector {
            byte_start: original.start,
            byte_end: original.end,
            column_start: original.start
                - self.original_offset(from - start.start_position().column),
            column_end: original.end - self.original_offset(to - end.end_position().column),
        }
    }

    /// Translate a half-open range, omitting synthesized marker bytes at either endpoint.
    fn original_range(&self, range: Range<usize>) -> Range<usize> {
        self.original_offset(range.start)..self.original_offset(range.end)
    }

    /// Each synthetic ampersand before an endpoint accounts for one added byte.
    fn original_offset(&self, position: usize) -> usize {
        position
            - self
                .continuation_bytes
                .partition_point(|added| *added < position)
    }
}

/// Find the last source byte of a statement, ignoring blanks and inline comments.
fn statement_end_before_comment(statement: &[u8]) -> Option<usize> {
    let mut quoting = None;
    for (index, &byte) in statement.iter().enumerate() {
        match (quoting, byte) {
            (None, b'!') => return Some(statement[..index].trim_ascii_end().len()),
            (None, b'\'' | b'"') => quoting = Some(byte),
            (Some(quote), _) if byte == quote => quoting = None,
            _ => {}
        }
    }
    quoting
        .is_none()
        .then_some(statement.trim_ascii_end().len())
}
