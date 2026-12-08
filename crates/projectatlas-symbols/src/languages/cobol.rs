//! Bounded COBOL outline extraction from original source records.

use std::collections::{BTreeMap, BTreeSet};

use projectatlas_core::symbols::{
    ParserKind, RelationKind, SymbolGraph, SymbolKind, SymbolSourceSelector,
};

use crate::{
    SourceByteSpan, SourceCallBinding, SourceCallFact, SourceDependencyFact, SourceSemanticFacts,
    empty_graph, mark_graph_fallback, push_relation_preserving_target, push_symbol_with_metadata,
};

/// Bound the total text admitted to the outline.
const MAX_SOURCE_BYTES: usize = 1024 * 1024;
/// Bound the bytes read at each cooperative record checkpoint.
const MAX_RECORD_BYTES: usize = 4096;
/// The first program byte after the sequence and indicator columns.
const FIXED_PROGRAM_START: usize = 7;
/// The exclusive end of fixed-form program text before the reference area.
const FIXED_PROGRAM_END: usize = 72;
/// The exclusive end of fixed-form Area A.
const FIXED_AREA_A_END: usize = 11;

/// Physical record rules selected by the source.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SourceFormat {
    /// Standard 7–72 fixed records.
    Fixed,
    /// Free records explicitly selected by a source directive.
    Free,
}

/// Context required to attribute procedure and data declarations.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Division {
    /// No procedure or data division is active.
    Unknown,
    /// Identification header before the program name.
    Identification,
    /// Program data division.
    Data,
    /// Program procedure division.
    Procedure,
    /// Data declarations from a standalone copybook.
    Copybook,
}

/// One source token positioned in its original physical record.
#[derive(Clone, Copy)]
struct Token<'source> {
    /// Word, punctuation, or quoted literal with its original spelling.
    text: &'source str,
    /// Start byte relative to the complete record.
    start: usize,
    /// Exclusive end byte relative to the complete record.
    end: usize,
}

impl<'source> Token<'source> {
    /// Compare a COBOL token with a keyword without changing its spelling.
    fn is(self, expected: &str) -> bool {
        self.text.eq_ignore_ascii_case(expected)
    }

    /// Admit the supported alphabetic COBOL name profile.
    fn is_name(self) -> bool {
        let bytes = self.text.as_bytes();
        bytes.len() <= 63
            && bytes.first().is_some_and(u8::is_ascii_alphanumeric)
            && bytes.last().is_some_and(u8::is_ascii_alphanumeric)
            && bytes
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
            && bytes.iter().any(u8::is_ascii_alphabetic)
    }

    /// Admit standard section and paragraph names, including numeric labels.
    fn is_procedure_name(self) -> bool {
        let bytes = self.text.as_bytes();
        bytes.len() <= 31
            && bytes.first().is_some_and(u8::is_ascii_alphanumeric)
            && bytes.last().is_some_and(u8::is_ascii_alphanumeric)
            && bytes
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_'))
    }

    /// Return the contents of a plain literal with no doubled quote escapes.
    fn literal(self) -> Option<&'source str> {
        let quote = self.text.chars().next()?;
        if !matches!(quote, '\'' | '"') {
            return None;
        }
        let contents = self.text.strip_prefix(quote)?.strip_suffix(quote)?;
        (!contents.is_empty() && !contents.contains(quote)).then_some(contents)
    }
}

/// Physical source location before projecting away fixed-form columns.
struct Record<'source> {
    /// Record text without its line terminator.
    original: &'source str,
    /// One-based physical line.
    line: usize,
    /// Absolute byte where the record starts.
    byte_start: usize,
}

impl<'source> Record<'source> {
    /// Return the program text and its offset within the record.
    fn program_text(&self, format: SourceFormat) -> Result<(usize, &'source str), ()> {
        let line = self.original;
        if line.contains(['\t', '\0']) || line.len() > MAX_RECORD_BYTES {
            return Err(());
        }
        if format == SourceFormat::Free {
            return Ok((0, line));
        }
        if line.trim_ascii().is_empty() {
            return Ok((0, ""));
        }
        let bytes = line.as_bytes();
        match bytes.get(FIXED_PROGRAM_START - 1) {
            Some(b'*' | b'/') => Ok((0, "")),
            Some(b' ') if bytes[..FIXED_PROGRAM_START - 1].iter().all(u8::is_ascii) => {
                let end = bytes.len().min(FIXED_PROGRAM_END);
                line.get(FIXED_PROGRAM_START..end)
                    .map(|code| (FIXED_PROGRAM_START, code))
                    .ok_or(())
            }
            _ => Err(()),
        }
    }
}

/// Read words, punctuation and quoted literals without scanning string contents as code.
fn tokens(offset: usize, code: &str) -> Option<Vec<Token<'_>>> {
    let mut result = Vec::new();
    let mut chars = code.char_indices().peekable();
    while let Some((start, first)) = chars.next() {
        if first.is_ascii_whitespace() {
            continue;
        }
        if first == '*' && chars.peek().is_some_and(|(_, next)| *next == '>') {
            break;
        }
        if matches!(first, '\'' | '"') {
            loop {
                let (_, character) = chars.next()?;
                if character != first {
                    continue;
                }
                if chars.peek().is_some_and(|(_, next)| *next == first) {
                    chars.next();
                } else {
                    break;
                }
            }
        } else if first.is_ascii_alphanumeric() || matches!(first, '-' | '_') {
            while chars
                .peek()
                .is_some_and(|(_, next)| next.is_ascii_alphanumeric() || matches!(*next, '-' | '_'))
            {
                chars.next();
            }
        } else if !first.is_ascii() {
            return None;
        }
        let end = chars.peek().map_or(code.len(), |(next, _)| *next);
        result.push(Token {
            text: &code[start..end],
            start: offset + start,
            end: offset + end,
        });
    }
    Some(result)
}

/// A recognized container and its row in the COBOL outline.
#[derive(Clone, Copy)]
struct DeclarationScope<'source> {
    /// Exact spelling and location of the container's name.
    name: Token<'source>,
    /// Parser ordinal of the container's declaration.
    ordinal: usize,
}

/// Track source-local declaration scopes while reading records in order.
struct Outline<'source> {
    /// Current physical record rules.
    format: SourceFormat,
    /// Current data or procedure context.
    division: Division,
    /// Last admitted program declaration.
    program: Option<Token<'source>>,
    /// Program symbol ordinal before entering a section or paragraph.
    program_owner: Option<usize>,
    /// Current declaration that can supply reference ownership.
    reference_owner: Option<usize>,
    /// Last admitted section in the selected division.
    section: Option<DeclarationScope<'source>>,
    /// Increasing level numbers with an owning declaration only where proven.
    data_parents: Vec<(u8, Option<DeclarationScope<'source>>)>,
    /// True once program text has appeared and leading directives are closed.
    started: bool,
    /// True at a record boundary following a terminating period.
    at_sentence_boundary: bool,
    /// The current record is inside the separate declaratives region.
    in_declaratives: bool,
}

impl<'source> Outline<'source> {
    /// Start in the default fixed format and select copybook data when appropriate.
    fn new(copybook: bool) -> Self {
        Self {
            format: SourceFormat::Fixed,
            division: if copybook {
                Division::Copybook
            } else {
                Division::Unknown
            },
            program: None,
            program_owner: None,
            reference_owner: None,
            section: None,
            data_parents: Vec::new(),
            started: false,
            at_sentence_boundary: true,
            in_declaratives: false,
        }
    }

    /// Accept an explicit leading source-format selection.
    fn directive(&mut self, line: &str) -> Option<bool> {
        let directive = line.trim_ascii().strip_prefix(">>")?;
        let mut words = directive.split_ascii_whitespace();
        if self.started
            || !words
                .next()
                .is_some_and(|word| word.eq_ignore_ascii_case("SOURCE"))
        {
            return Some(false);
        }
        let mut target = words.next();
        if target.is_some_and(|word| word.eq_ignore_ascii_case("FORMAT")) {
            target = words.next();
        }
        if target.is_some_and(|word| word.eq_ignore_ascii_case("IS")) {
            target = words.next();
        }
        match target.filter(|_| words.next().is_none()) {
            Some(word) if word.eq_ignore_ascii_case("FREE") => self.format = SourceFormat::Free,
            Some(word) if word.eq_ignore_ascii_case("FIXED") => self.format = SourceFormat::Fixed,
            _ => return Some(false),
        }
        Some(true)
    }

    /// Update the active scopes and return an admitted declaration, if present.
    fn declaration(
        &mut self,
        tokens: &[Token<'source>],
        symbol_ordinal: usize,
    ) -> Option<(
        Token<'source>,
        SymbolKind,
        &'static str,
        Option<Token<'source>>,
    )> {
        let [first, rest @ ..] = tokens else {
            return None;
        };
        let area_a = self.format == SourceFormat::Free || first.start < FIXED_AREA_A_END;
        let at_header = area_a && self.at_sentence_boundary;
        self.at_sentence_boundary = tokens.last().is_some_and(|last| last.is("."));
        if at_header
            && first.is("PROGRAM-ID")
            && let Some(name) = program_name(rest, self.division == Division::Identification)
        {
            self.program = Some(name);
            self.program_owner = Some(symbol_ordinal);
            self.reset_division(Division::Unknown);
            self.at_sentence_boundary = true;
            return Some((name, SymbolKind::Module, "cobol-program", None));
        }
        match rest {
            [division, period]
                if at_header
                    && (first.is("IDENTIFICATION") || first.is("ID"))
                    && division.is("DIVISION")
                    && period.is(".") =>
            {
                self.reset_division(Division::Identification);
                None
            }
            [program, name, end]
                if first.is("END")
                    && program.is("PROGRAM")
                    && end.is(".")
                    && self.program.is_some_and(|current| current.is(name.text)) =>
            {
                self.program = None;
                self.program_owner = None;
                self.reset_division(Division::Unknown);
                None
            }
            [division, ..] if at_header && division.is("DIVISION") && self.program.is_some() => {
                let state = if first.is("PROCEDURE") {
                    Division::Procedure
                } else if first.is("DATA") {
                    Division::Data
                } else {
                    Division::Unknown
                };
                self.reset_division(state);
                None
            }
            _ if at_header
                && self.program.is_some()
                && matches!(self.division, Division::Data | Division::Procedure)
                && first.is_procedure_name()
                && is_section_header(rest) =>
            {
                self.section = Some(DeclarationScope {
                    name: *first,
                    ordinal: symbol_ordinal,
                });
                self.reference_owner = Some(symbol_ordinal);
                self.data_parents.clear();
                Some((*first, SymbolKind::Module, "cobol-section", self.program))
            }
            _ if matches!(self.division, Division::Data | Division::Copybook) => {
                self.data_declaration(*first, rest, symbol_ordinal)
            }
            [period]
                if at_header
                    && self.division == Division::Procedure
                    && period.is(".")
                    && first.is_procedure_name()
                    && !is_statement_word(*first) =>
            {
                self.reference_owner = Some(symbol_ordinal);
                Some((
                    *first,
                    SymbolKind::Function,
                    "cobol-paragraph",
                    self.section.map(|scope| scope.name).or(self.program),
                ))
            }
            _ => None,
        }
    }

    /// Discard the previous division's section and data owners.
    fn reset_division(&mut self, division: Division) {
        self.division = division;
        self.section = None;
        self.reference_owner = self.program_owner;
        self.data_parents.clear();
    }

    /// Keep declarative sections out of the ordinary procedure scope.
    fn skip_declaratives(&mut self, tokens: &[Token<'source>]) -> bool {
        match tokens {
            [start, period]
                if self.division == Division::Procedure
                    && start.is("DECLARATIVES")
                    && period.is(".") =>
            {
                self.in_declaratives = true;
                true
            }
            [end, declaratives, period]
                if self.in_declaratives
                    && end.is("END")
                    && declaratives.is("DECLARATIVES")
                    && period.is(".") =>
            {
                self.in_declaratives = false;
                self.reset_division(Division::Procedure);
                self.at_sentence_boundary = true;
                true
            }
            _ => self.in_declaratives,
        }
    }

    /// Track full and opaque data levels before assigning a local parent.
    fn data_declaration(
        &mut self,
        level: Token<'source>,
        tokens: &[Token<'source>],
        symbol_ordinal: usize,
    ) -> Option<(
        Token<'source>,
        SymbolKind,
        &'static str,
        Option<Token<'source>>,
    )> {
        let number = level.text.parse::<u8>().ok()?;
        if level.text.len() != 2 || !matches!(number, 1..=49 | 77) {
            return None;
        }
        if matches!(number, 1 | 77) {
            self.data_parents.clear();
        } else {
            self.data_parents.retain(|(parent, _)| *parent < number);
        }
        let Some((name, group)) = data_item(tokens, number) else {
            // An unrecognized level header can still own all deeper entries.
            self.data_parents.push((number, None));
            return None;
        };
        let parent = match self.data_parents.last() {
            Some((_, None)) => return None,
            Some((_, Some(parent))) => Some(parent.name),
            None => self.section.map(|scope| scope.name).or(self.program),
        };
        if group {
            self.data_parents.push((
                number,
                Some(DeclarationScope {
                    name,
                    ordinal: symbol_ordinal,
                }),
            ));
        } else if number == 77 {
            self.data_parents.push((0, None));
        }
        let (kind, detail) = if group {
            (SymbolKind::Struct, "cobol-data-group")
        } else {
            (SymbolKind::Value, "cobol-data-item")
        };
        Some((name, kind, detail, parent))
    }

    /// Extend known containers through an admitted physical record in their scope.
    fn extend_declaration_scopes(&self, graph: &mut SymbolGraph, line: usize) {
        let section = self.section.map(|scope| scope.ordinal);
        let paragraph = self
            .reference_owner
            .filter(|&owner| Some(owner) != self.program_owner && Some(owner) != section);
        let scopes = self
            .program_owner
            .into_iter()
            .chain(section)
            .chain(paragraph)
            .chain(
                self.data_parents
                    .iter()
                    .filter_map(|(_, scope)| scope.map(|scope| scope.ordinal)),
            );
        for ordinal in scopes {
            graph.symbols[ordinal].line_end = line;
        }
    }
}

/// Parse an alphabetic program name, with IBM's optional periods in an ID division.
fn program_name<'source>(
    tokens: &[Token<'source>],
    ibm_punctuation: bool,
) -> Option<Token<'source>> {
    let (body, has_header_period) = match tokens {
        [first, rest @ ..] if first.is(".") => (rest, true),
        _ => (tokens, false),
    };
    let (name, has_name_period) = match body {
        [name, period] if period.is(".") => (*name, true),
        [name] => (*name, false),
        _ => return None,
    };
    (name.is_name() && (ibm_punctuation || (has_header_period && has_name_period))).then_some(name)
}

/// Read a section header with an optional numeric segment.
fn is_section_header(tokens: &[Token<'_>]) -> bool {
    match tokens {
        [section, period] => section.is("SECTION") && period.is("."),
        [section, segment, period] => {
            section.is("SECTION")
                && segment.text.bytes().all(|byte| byte.is_ascii_digit())
                && segment.text.parse::<u8>().is_ok_and(|number| number <= 99)
                && period.is(".")
        }
        _ => false,
    }
}

/// Unique local procedure identities and literal PERFORM occurrences by program.
#[derive(Default)]
struct ProcedureBindings {
    /// An exact declaration ordinal or a name collision in one program.
    targets: BTreeMap<(usize, String), Option<usize>>,
    /// The owning program identity and ordinal of each plain PERFORM occurrence.
    calls: Vec<(usize, usize)>,
    /// Programs where expansion or declarative scope can hide other candidates.
    opaque_programs: BTreeSet<usize>,
}

impl ProcedureBindings {
    /// Bind only same-program unique declarations after the entire profile is read.
    fn bind<E>(
        self,
        graph: &SymbolGraph,
        semantics: &mut SourceSemanticFacts,
        check: &mut impl FnMut() -> Result<(), E>,
    ) -> Result<(), E> {
        for (program, ordinal) in self.calls {
            check()?;
            if self.opaque_programs.contains(&program) {
                continue;
            }
            if let Some(call) = semantics.calls.get_mut(ordinal)
                && let Some(relation) = graph.relations.get(call.relation)
                && let Some(Some(target)) = self
                    .targets
                    .get(&(program, relation.target_name.to_ascii_lowercase()))
            {
                call.binding = SourceCallBinding::LocalDeclaration(*target);
            }
        }
        Ok(())
    }
}

/// Record exact static operands while leaving runtime search and dispatch unresolved.
fn record_reference(
    outline: &Outline<'_>,
    record: &Record<'_>,
    tokens: &[Token<'_>],
    graph: &mut SymbolGraph,
    semantics: Option<&mut SourceSemanticFacts>,
    bindings: &mut ProcedureBindings,
) -> bool {
    let (kind, token, target) = match tokens {
        [verb, operand, next, ..]
            if verb.is("CALL")
                && outline.division == Division::Procedure
                && [
                    ".",
                    "USING",
                    "RETURNING",
                    "ON",
                    "NOT",
                    "EXCEPTION",
                    "END-CALL",
                ]
                .iter()
                .any(|clause| next.is(clause)) =>
        {
            let Some(name) = operand.literal() else {
                return true;
            };
            (RelationKind::Calls, *operand, name)
        }
        [verb, operand, period]
            if verb.is("PERFORM")
                && outline.division == Division::Procedure
                && operand.is_procedure_name()
                && period.is(".")
                && !is_statement_word(*operand) =>
        {
            (RelationKind::Calls, *operand, operand.text)
        }
        [verb, operand, period] if verb.is("COPY") && period.is(".") => {
            let Some(name) = operand
                .literal()
                .or_else(|| operand.is_name().then_some(operand.text))
            else {
                return true;
            };
            (RelationKind::DependsOn, *operand, name)
        }
        _ => return true,
    };
    let relation = graph.relations.len();
    let owner = outline.reference_owner;
    let source_name = owner
        .and_then(|ordinal| graph.symbols.get(ordinal))
        .map_or_else(|| graph.path.clone(), |symbol| symbol.name.clone());
    push_relation_preserving_target(graph, &source_name, target, kind, record.line, token.text);
    if graph.relations.len() == relation {
        return false;
    }
    if let Some(facts) = semantics {
        let span = SourceByteSpan {
            start: record.byte_start + token.start,
            end: record.byte_start + token.end,
        };
        match kind {
            RelationKind::Calls => {
                if tokens[0].is("PERFORM")
                    && let Some(program) = outline.program_owner
                {
                    bindings.calls.push((program, facts.calls.len()));
                }
                facts.calls.push(SourceCallFact {
                    source_span: None,
                    relation,
                    span,
                    owner,
                    binding: SourceCallBinding::Unresolved,
                });
            }
            RelationKind::DependsOn => facts.dependencies.push(SourceDependencyFact {
                relation,
                span,
                source_span: None,
                owner,
                target: None,
            }),
            _ => {}
        }
    }
    true
}

/// Recognize a simple named data group or a complete picture declaration.
fn data_item<'source>(tokens: &[Token<'source>], level: u8) -> Option<(Token<'source>, bool)> {
    let [name, clauses @ ..] = tokens else {
        return None;
    };
    if !name.is_name() || name.is("FILLER") {
        return None;
    }
    let group = match clauses {
        [period] if period.is(".") && level != 77 => true,
        [picture, shape, suffix @ ..]
            if (picture.is("PIC") || picture.is("PICTURE"))
                && !shape.is(".")
                && suffix.last().is_some_and(|last| last.is(".")) =>
        {
            false
        }
        _ => return None,
    };
    Some((*name, group))
}

/// Exclude single-word verbs and scope terminators from paragraph recognition.
fn is_statement_word(token: Token<'_>) -> bool {
    const VERBS: [&str; 10] = [
        "COMMIT", "CONTINUE", "EJECT", "EXIT", "GOBACK", "ROLLBACK", "SKIP1", "SKIP2", "SKIP3",
        "SUPPRESS",
    ];
    token
        .text
        .get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("END-"))
        || VERBS.iter().any(|verb| token.is(verb))
}

/// Recover a bounded outline and exact literal reference operands.
pub(crate) fn extract_graph<E>(
    path: &str,
    language: Option<&str>,
    source: &str,
    check: &mut impl FnMut() -> Result<(), E>,
    mut semantics: Option<&mut SourceSemanticFacts>,
) -> Result<SymbolGraph, E> {
    let mut graph = empty_graph(path, language, ParserKind::Structural);
    if source.len() > MAX_SOURCE_BYTES {
        mark_graph_fallback(&mut graph);
        return Ok(graph);
    }
    let copybook = path
        .rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("cpy"));
    let mut outline = Outline::new(copybook);
    let mut bindings = ProcedureBindings::default();
    let mut next_record = 0;
    for (number, raw) in source.split_inclusive('\n').enumerate() {
        check()?;
        let record = Record {
            original: raw.trim_end_matches(['\r', '\n']),
            line: number + 1,
            byte_start: next_record,
        };
        next_record += raw.len();
        let Ok((offset, program)) = record.program_text(outline.format) else {
            mark_graph_fallback(&mut graph);
            break;
        };
        if let Some(supported) = outline.directive(program) {
            if supported {
                continue;
            }
            mark_graph_fallback(&mut graph);
            break;
        }
        let Some(tokens) = tokens(offset, program) else {
            mark_graph_fallback(&mut graph);
            break;
        };
        if tokens
            .iter()
            .any(|token| token.is("EXEC") || token.is("REPLACE"))
            || tokens.first().is_some_and(|first| {
                first.is("COPY") && tokens.iter().any(|token| token.is("REPLACING"))
            })
        {
            mark_graph_fallback(&mut graph);
            break;
        }
        if outline.skip_declaratives(&tokens) {
            if let Some(program) = outline.program_owner {
                bindings.opaque_programs.insert(program);
                graph.symbols[program].line_end = record.line;
            }
            continue;
        }
        if !record_reference(
            &outline,
            &record,
            &tokens,
            &mut graph,
            semantics.as_deref_mut(),
            &mut bindings,
        ) {
            mark_graph_fallback(&mut graph);
            break;
        }
        if tokens.first().is_some_and(|first| first.is("COPY")) {
            if let Some(program) = outline.program_owner {
                bindings.opaque_programs.insert(program);
            }
            if matches!(outline.division, Division::Data | Division::Copybook) {
                // Expansion could introduce a new parent at any data level.
                outline.data_parents.clear();
                outline.data_parents.push((0, None));
            } else {
                mark_graph_fallback(&mut graph);
                break;
            }
        }
        outline.started |= !tokens.is_empty();
        let previous_program = outline.program_owner;
        let declaration = outline.declaration(&tokens, graph.symbols.len());
        if matches!(&tokens[..], [end, program, ..] if end.is("END") && program.is("PROGRAM")) {
            if let (Some(program), None) = (previous_program, outline.program_owner) {
                graph.symbols[program].line_end = record.line;
            } else {
                mark_graph_fallback(&mut graph);
                break;
            }
            continue;
        }
        if previous_program.is_some() && outline.program_owner != previous_program {
            mark_graph_fallback(&mut graph);
            break;
        }
        let Some((name, kind, detail, parent)) = declaration else {
            outline.extend_declaration_scopes(&mut graph, record.line);
            continue;
        };
        if semantics.is_some()
            && outline.division == Division::Procedure
            && matches!(kind, SymbolKind::Module | SymbolKind::Function)
            && let Some(program) = outline.program_owner
        {
            let key = (program, name.text.to_ascii_lowercase());
            bindings
                .targets
                .entry(key)
                .and_modify(|candidate| *candidate = None)
                .or_insert(Some(graph.symbols.len()));
        }
        if !push_symbol_with_metadata(
            &mut graph,
            name.text,
            kind,
            record.line,
            record.line,
            parent.map(|token| token.text.to_owned()),
            Some(detail),
            program.trim_ascii(),
            false,
            None,
        ) {
            mark_graph_fallback(&mut graph);
            break;
        }
        if let Some(symbol) = graph.symbols.last_mut() {
            symbol.source_selector = Some(SymbolSourceSelector {
                byte_start: record.byte_start + name.start,
                byte_end: record.byte_start + name.end,
                column_start: record.original[..name.start].chars().count(),
                column_end: record.original[..name.end].chars().count(),
            });
        }
        outline.extend_declaration_scopes(&mut graph, record.line);
    }
    if outline.in_declaratives {
        mark_graph_fallback(&mut graph);
    }
    if graph.parser == ParserKind::Structural
        && let Some(facts) = semantics
    {
        bindings.bind(&graph, facts, check)?;
    }
    Ok(graph)
}

#[cfg(test)]
mod tests {
    use projectatlas_core::graph::GraphIdentityText;
    use std::convert::Infallible;

    use super::super::test_checks::{TestResult, check, check_eq};
    use super::*;

    fn outline(path: &str, source: &str) -> SymbolGraph {
        crate::extract_symbol_graph_checked(path, Some("cobol"), source, &mut || {
            Ok::<(), Infallible>(())
        })
        .expect("extract COBOL outline")
    }

    #[test]
    fn fixed_program_ignores_comments_reference_area_and_statements() -> TestResult {
        let reference_area = format!("{:<72}{}", "001500     EXIT.", "DECOY.");
        let source = [
            "000100 IDENTIFICATION DIVISION.",
            "000200 PROGRAM-ID. FIXED-EXAMPLE.",
            "000300 DATA DIVISION.",
            "000400 WORKING-STORAGE SECTION.",
            "000500 COPY \"customer.cpy\".",
            "000600 PROCEDURE DIVISION.",
            "000700 MAIN-PARAGRAPH.",
            "000800     PERFORM FORMAT-CUSTOMER",
            "000900     CALL 'UNKNOWN-AT-RUNTIME'",
            "001000     GOBACK.",
            "001100 FORMATTING SECTION.",
            "001200 FORMAT-CUSTOMER.",
            "001300     MOVE \"Ada\" TO CUSTOMER-NAME.",
            "001400*    CALL 'COMMENT-TEXT'",
            &reference_area,
        ]
        .join("\r\n");
        let graph = outline("fixed.cbl", &source);
        let symbols: Vec<(&str, Option<&str>)> = graph
            .symbols
            .iter()
            .map(|symbol| (symbol.name.as_str(), symbol.parent.as_deref()))
            .collect();
        check_eq!(graph.parser, ParserKind::Structural)?;
        check_eq!(
            symbols,
            [
                ("FIXED-EXAMPLE", None),
                ("WORKING-STORAGE", Some("FIXED-EXAMPLE")),
                ("MAIN-PARAGRAPH", Some("FIXED-EXAMPLE")),
                ("FORMATTING", Some("FIXED-EXAMPLE")),
                ("FORMAT-CUSTOMER", Some("FORMATTING")),
            ]
        )?;
        for symbol in graph.symbols {
            let span = symbol.source_selector.ok_or("precise declaration range")?;
            check_eq!(&source[span.byte_start..span.byte_end], symbol.name)?;
            check_eq!(span.column_end - span.column_start, symbol.name.len())?;
        }
        Ok(())
    }

    #[test]
    fn ibm_program_identification_accepts_omitted_periods_only_in_identification_division()
    -> TestResult {
        for identification in [
            "PROGRAM-ID. PAYROLL",
            "PROGRAM-ID PAYROLL.",
            "PROGRAM-ID PAYROLL",
        ] {
            let source = format!(
                "       ID DIVISION.\n       {identification}\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n       01 EMPLOYEE-NAME PIC X(20).\n"
            );
            let graph = outline("payroll.cbl", &source);
            let names: Vec<_> = graph
                .symbols
                .iter()
                .map(|symbol| symbol.name.as_str())
                .collect();
            check_eq!(names, ["PAYROLL", "WORKING-STORAGE", "EMPLOYEE-NAME"])?;
            let identifier = graph.symbols[0].source_selector.ok_or("program identity")?;
            check_eq!(
                &source[identifier.byte_start..identifier.byte_end],
                "PAYROLL"
            )?;
        }
        for source in [
            "       PROGRAM-ID PAYROLL\n       PROCEDURE DIVISION.\n",
            "       ID DIVISION.\n       PROGRAM-ID. PAYROLL UNKNOWN\n       PROCEDURE DIVISION.\n",
            "       ID DIVISION.\n           PROGRAM-ID. PAYROLL\n       PROCEDURE DIVISION.\n",
        ] {
            check!(
                outline("invalid.cbl", source).symbols.is_empty(),
                "{source}"
            )?;
        }
        Ok(())
    }

    #[test]
    fn explicit_free_form_and_copybook_keep_data_ownership() {
        let source = concat!(
            "       >>SOURCE FORMAT IS FREE\n",
            "identification division.\n",
            "program-id. Free-Example.\n",
            "data division.\n",
            "working-storage section.\n",
            "01 sendable-record.\n",
            "   05 message-text pic x(20).\n",
            "procedure division.\n",
            "main-paragraph.\n",
            "    move \"CALL 'LITERAL-TEXT'\" to message-text\n",
            "    perform send-message\n",
            "    goback.\n",
            "send-message.\n",
            "    display message-text *> CALL \"COMMENT-TEXT\"\n",
            "    go to\n",
            "main-paragraph.\n",
            "    exit.\n",
            "end program Free-Example.\n",
        );
        let graph = outline("free.cobol", source);
        assert_eq!(graph.parser, ParserKind::Structural);
        assert_eq!(graph.symbols.len(), 6);
        assert_eq!(graph.symbols[3].kind, SymbolKind::Value);
        assert_eq!(graph.symbols[3].parent.as_deref(), Some("sendable-record"));
        assert_eq!(graph.symbols[5].name, "send-message");
        let copybook = "       01 CUSTOMER-RECORD.\n          05 CUSTOMER-NAME PIC X(30).\n";
        let graph = outline("order.CPY", copybook);
        assert_eq!(graph.symbols[0].kind, SymbolKind::Struct);
        assert_eq!(graph.symbols[1].parent.as_deref(), Some("CUSTOMER-RECORD"));
        assert!(outline("order.cobol", copybook).symbols.is_empty());
    }

    #[test]
    fn copybook_fields_keep_full_ancestry_and_exact_name_selectors() -> TestResult {
        let source = concat!(
            "       01 CUSTOMER.\r\n",
            "          05 ADDRESS.\r\n",
            "             10 CITY PIC X(24).\r\n",
            "       01 VENDOR.\r\n",
            "          05 ADDRESS.\r\n",
            "             10 CITY PIC X(24).\r\n",
        );
        let graph = outline("records.cpy", source);
        let parents = crate::declaration_identity::qualified_symbol_parents(&graph)?;
        let fields = graph
            .symbols
            .iter()
            .zip(&parents)
            .filter(|(symbol, _)| symbol.name == "CITY")
            .collect::<Vec<_>>();
        check_eq!(fields.len(), 2)?;
        for ((field, parent), (scope, line)) in fields
            .into_iter()
            .zip([("CUSTOMER::ADDRESS", 3), ("VENDOR::ADDRESS", 6)])
        {
            check_eq!(field.parent.as_deref(), Some("ADDRESS"))?;
            check_eq!(parent.as_ref().map(GraphIdentityText::as_str), Some(scope))?;
            check_eq!((field.line_start, field.line_end), (line, line))?;
            let selector = field.source_selector.ok_or("exact COBOL field name")?;
            check_eq!(&source[selector.byte_start..selector.byte_end], "CITY")?;
            check_eq!(selector.column_end - selector.column_start, 4)?;
        }
        Ok(())
    }

    #[test]
    fn data_and_procedure_scopes_stop_at_the_owning_program_boundary() -> TestResult {
        let source = concat!(
            "       >>SOURCE FORMAT IS FREE\n",
            "IDENTIFICATION DIVISION.\n",
            "PROGRAM-ID. FIRST-PROGRAM.\n",
            "DATA DIVISION.\n",
            "WORKING-STORAGE SECTION.\n",
            "01 CONTACT.\n",
            "   05 CITY PIC X.\n",
            "PROCEDURE DIVISION.\n",
            "PRINTING SECTION.\n",
            "PRINT-CITY.\n",
            "   GOBACK.\n",
            "END PROGRAM FIRST-PROGRAM.\n",
            "IDENTIFICATION DIVISION.\n",
            "PROGRAM-ID. SECOND-PROGRAM.\n",
            "DATA DIVISION.\n",
            "WORKING-STORAGE SECTION.\n",
            "01 CONTACT.\n",
            "   05 CITY PIC X.\n",
            "PROCEDURE DIVISION.\n",
            "PRINTING SECTION.\n",
            "PRINT-CITY.\n",
            "   GOBACK.\n",
            "END PROGRAM SECOND-PROGRAM.\n",
        );
        let graph = outline("programs.cbl", source);
        check_eq!(graph.parser, ParserKind::Structural)?;
        let parents = crate::declaration_identity::qualified_symbol_parents(&graph)?;
        let identities = graph
            .symbols
            .iter()
            .zip(&parents)
            .map(|(symbol, parent)| {
                (
                    symbol.name.as_str(),
                    parent.as_ref().map(GraphIdentityText::as_str),
                    symbol.line_end,
                )
            })
            .collect::<Vec<_>>();
        check_eq!(
            identities,
            [
                ("FIRST-PROGRAM", None, 12),
                ("WORKING-STORAGE", Some("FIRST-PROGRAM"), 7),
                ("CONTACT", Some("FIRST-PROGRAM::WORKING-STORAGE"), 7),
                ("CITY", Some("FIRST-PROGRAM::WORKING-STORAGE::CONTACT"), 7),
                ("PRINTING", Some("FIRST-PROGRAM"), 11),
                ("PRINT-CITY", Some("FIRST-PROGRAM::PRINTING"), 11),
                ("SECOND-PROGRAM", None, 23),
                ("WORKING-STORAGE", Some("SECOND-PROGRAM"), 18),
                ("CONTACT", Some("SECOND-PROGRAM::WORKING-STORAGE"), 18),
                ("CITY", Some("SECOND-PROGRAM::WORKING-STORAGE::CONTACT"), 18),
                ("PRINTING", Some("SECOND-PROGRAM"), 22),
                ("PRINT-CITY", Some("SECOND-PROGRAM::PRINTING"), 22),
            ]
        )?;
        Ok(())
    }

    #[test]
    fn unsupported_source_never_recovers_declarations_from_an_unknown_region() {
        let valid = "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. VALID-PREFIX.\n       PROCEDURE DIVISION.\n";
        for boundary in [
            "       >>IF FLAG DEFINED\n",
            "       >>\n",
            "       EXEC SQL\n",
            "       COPY NAME REPLACING\n",
            "      -CONTINUED\n",
            "           DISPLAY 'incomplete\n",
            "       END PROGRAM WRONG-PROGRAM.\n",
            "       PROGRAM-ID. UNADMITTED-NESTED-PROGRAM.\n",
        ] {
            let source = format!("{valid}{boundary}       FORGED-PARAGRAPH.\n");
            let graph = outline("demo.cbl", &source);
            assert_eq!(graph.parser, ParserKind::Fallback, "{boundary}");
            assert_eq!(graph.symbols.len(), 1, "{boundary}");
            assert_eq!(graph.symbols[0].name, "VALID-PREFIX");
            assert_eq!(graph.symbols[0].line_end, 3, "{boundary}");
        }
    }

    #[test]
    fn opaque_data_levels_and_copy_expansion_never_invent_a_parent() {
        let source = concat!(
            "       IDENTIFICATION DIVISION.\n",
            "       PROGRAM-ID. LOCATE-DATA.\n",
            "       DATA DIVISION.\n",
            "       WORKING-STORAGE SECTION.\n",
            "       01 ROOT-RECORD.\n",
            "          05 SUBGROUP OCCURS 2 TIMES.\n",
            "             10 HIDDEN-LEAF PIC X.\n",
            "          05 PROVEN-SIBLING PIC X.\n",
            "       COPY \"shape.cpy\".\n",
            "             10 UNKNOWN-OWNER PIC X.\n",
            "       01 SAFE-GROUP.\n",
            "          05 SAFE-LEAF PIC X.\n",
            "       PROCEDURE DIVISION.\n",
            "           GOBACK.\n",
        );
        let graph = outline("scope.cbl", source);
        assert_eq!(
            graph.symbols[2..]
                .iter()
                .map(|symbol| (symbol.name.as_str(), symbol.parent.as_deref()))
                .collect::<Vec<_>>(),
            [
                ("ROOT-RECORD", Some("WORKING-STORAGE")),
                ("PROVEN-SIBLING", Some("ROOT-RECORD")),
                ("SAFE-GROUP", Some("WORKING-STORAGE")),
                ("SAFE-LEAF", Some("SAFE-GROUP")),
            ]
        );
        assert_eq!(graph.symbols[2].line_end, 8);
        assert_eq!(graph.symbols[4].line_end, 12);
    }

    #[test]
    fn literal_call_and_copy_operands_keep_exact_unresolved_evidence() -> TestResult {
        let source = concat!(
            "       IDENTIFICATION DIVISION.\r\n",
            "       PROGRAM-ID. FIND-REFERENCES.\r\n",
            "       DATA DIVISION.\r\n",
            "       WORKING-STORAGE SECTION.\r\n",
            "       01 PROGRAM-NAME PIC X(16).\r\n",
            "       COPY \"customer.cpy\".\r\n",
            "       PROCEDURE DIVISION.\r\n",
            "       MAIN-PARAGRAPH.\r\n",
            "           CALL 'CUSTOMER' USING PROGRAM-NAME.\r\n",
            "           CALL PROGRAM-NAME.\r\n",
            "           DISPLAY \"CALL 'LITERAL-TEXT'\".\r\n",
            "      *    CALL 'COMMENT-TEXT'.\r\n",
            "           GOBACK.\r\n",
        );
        let mut facts = SourceSemanticFacts::default();
        let graph = extract_graph(
            "relations.cbl",
            Some("cobol"),
            source,
            &mut || Ok::<(), Infallible>(()),
            Some(&mut facts),
        )
        .unwrap_or_else(|never| match never {});
        check_eq!(graph.relations.len(), 2)?;
        check_eq!(facts.dependencies().len(), 1)?;
        check_eq!(facts.calls().len(), 1)?;

        let dependency = &facts.dependencies()[0];
        let relation = &graph.relations[dependency.relation];
        check_eq!(relation.kind, RelationKind::DependsOn)?;
        check_eq!(relation.target_name, "customer.cpy")?;
        check_eq!(
            &source[dependency.span.start..dependency.span.end],
            "\"customer.cpy\""
        )?;
        check_eq!(
            graph.symbols[dependency.owner.ok_or("section owner")?].name,
            "WORKING-STORAGE"
        )?;

        let call = &facts.calls()[0];
        let relation = &graph.relations[call.relation];
        check_eq!(relation.kind, RelationKind::Calls)?;
        check_eq!(relation.target_name, "CUSTOMER")?;
        check_eq!(&source[call.span.start..call.span.end], "'CUSTOMER'")?;
        check_eq!(
            graph.symbols[call.owner.ok_or("paragraph owner")?].name,
            "MAIN-PARAGRAPH"
        )?;
        check_eq!(call.binding, SourceCallBinding::Unresolved)?;
        Ok(())
    }

    #[test]
    fn plain_perform_uses_unique_source_local_procedure_names() -> TestResult {
        let source = concat!(
            "       IDENTIFICATION DIVISION.\n",
            "       PROGRAM-ID. FIND-PROCEDURE.\n",
            "       PROCEDURE DIVISION.\n",
            "       MAIN-PARAGRAPH.\n",
            "           PERFORM format_customer.\n",
            "           PERFORM 17.\n",
            "           GOBACK.\n",
            "       FORMAT-SECTION SECTION 10.\n",
            "       FORMAT_CUSTOMER.\n",
            "           DISPLAY \"formatted\".\n",
            "       17.\n",
            "           EXIT.\n",
        );
        let mut facts = SourceSemanticFacts::default();
        let graph = extract_graph(
            "perform.cbl",
            Some("cobol"),
            source,
            &mut || Ok::<(), Infallible>(()),
            Some(&mut facts),
        )
        .unwrap_or_else(|never| match never {});
        check_eq!(facts.calls().len(), 2)?;
        for (call, (operand, name)) in facts
            .calls()
            .iter()
            .zip([("format_customer", "FORMAT_CUSTOMER"), ("17", "17")])
        {
            let SourceCallBinding::LocalDeclaration(ordinal) = call.binding else {
                return Err("expected a proved local PERFORM target".into());
            };
            check_eq!(graph.symbols[ordinal].name, name)?;
            check_eq!(
                graph.symbols[ordinal].parent.as_deref(),
                Some("FORMAT-SECTION")
            )?;
            check_eq!(&source[call.span.start..call.span.end], operand)?;
            check_eq!(
                graph.symbols[call.owner.ok_or("caller owner")?].name,
                "MAIN-PARAGRAPH"
            )?;
        }
        Ok(())
    }

    #[test]
    fn declarative_scopes_stay_out_of_ordinary_perform_binding() {
        let source = concat!(
            "       IDENTIFICATION DIVISION.\n",
            "       PROGRAM-ID. LOCATE-HANDLER.\n",
            "       PROCEDURE DIVISION.\n",
            "       DECLARATIVES.\n",
            "       ERROR-HANDLER SECTION.\n",
            "           USE AFTER STANDARD ERROR PROCEDURE ON INPUT.\n",
            "       HANDLE-ERROR.\n",
            "           DISPLAY \"error\".\n",
            "       END DECLARATIVES.\n",
            "       MAIN-PARAGRAPH.\n",
            "           PERFORM FINISH-WORK.\n",
            "           GOBACK.\n",
            "       FINISH-WORK.\n",
            "           EXIT.\n",
        );
        let mut facts = SourceSemanticFacts::default();
        let graph = extract_graph(
            "declaratives.cbl",
            Some("cobol"),
            source,
            &mut || Ok::<(), Infallible>(()),
            Some(&mut facts),
        )
        .expect("extract non-declarative facts");
        assert_eq!(
            graph
                .symbols
                .iter()
                .map(|symbol| symbol.name.as_str())
                .collect::<Vec<_>>(),
            ["LOCATE-HANDLER", "MAIN-PARAGRAPH", "FINISH-WORK"],
        );
        assert_eq!(facts.calls().len(), 1);
        assert_eq!(facts.calls()[0].binding, SourceCallBinding::Unresolved);
    }

    #[test]
    fn duplicate_or_opaque_procedures_do_not_authorize_a_perform_binding() {
        let data = "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. FIND-PROCEDURE.\n";
        let program = concat!(
            "       PROCEDURE DIVISION.\n",
            "       MAIN-PARAGRAPH.\n",
            "           PERFORM CLEANUP.\n",
            "           PERFORM CLEANUP THRU END-WORK.\n",
            "           GOBACK.\n",
            "       FIRST-SECTION SECTION.\n",
            "       CLEANUP.\n",
            "           EXIT.\n",
            "       END-WORK.\n",
            "           EXIT.\n",
        );
        let duplicate = concat!(
            "       SECOND-SECTION SECTION.\n",
            "       CLEANUP.\n",
            "           EXIT.\n",
        );
        let copy = concat!(
            "       DATA DIVISION.\n",
            "       WORKING-STORAGE SECTION.\n",
            "       COPY \"customer.cpy\".\n",
        );
        for source in [
            format!("{data}{program}{duplicate}"),
            format!("{data}{copy}{program}"),
        ] {
            let mut facts = SourceSemanticFacts::default();
            extract_graph(
                "uncertain.cbl",
                Some("cobol"),
                &source,
                &mut || Ok::<(), Infallible>(()),
                Some(&mut facts),
            )
            .expect("extract conservative PERFORM facts");
            assert_eq!(facts.calls().len(), 1);
            assert_eq!(facts.calls()[0].binding, SourceCallBinding::Unresolved);
        }
    }
}
