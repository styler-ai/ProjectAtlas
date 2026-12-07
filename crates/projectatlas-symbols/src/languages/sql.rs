//! SQL object declarations with exact original name selectors.

use std::{collections::BTreeMap, iter::Peekable, path::Path, str::CharIndices};

use projectatlas_core::language::normalized_language_extension;
use projectatlas_core::symbols::{
    ParserKind, RelationKind, SymbolGraph, SymbolKind, SymbolSourceSelector,
};
use sqlparser::{
    ast::{
        AlterTableOperation, ColumnOption, ObjectName, ObjectNamePart, Spanned, Statement,
        TableConstraint,
    },
    dialect::{
        Dialect, GenericDialect, MsSqlDialect, MySqlDialect, OracleDialect, PostgreSqlDialect,
        SQLiteDialect,
    },
    parser::Parser,
    tokenizer::{Location, Token, TokenWithSpan, Tokenizer},
};

use crate::{
    SourceByteSpan, SourceDependencyFact, SourceSemanticFacts, check_parser_iteration, empty_graph,
    mark_graph_fallback, push_relation_preserving_target, push_symbol_with_metadata,
};

/// Bound the work between checkpoints in the SQL parser's synchronous entry point.
const MAX_SQL_PARSE_BYTES: usize = 256 * 1024;
/// Bound the located token stream admitted to the AST parser.
const MAX_SQL_TOKENS: usize = 32 * 1024;
/// Bound the number of statements parsed from one source file.
const MAX_SQL_STATEMENTS: usize = 4096;
/// Bound nested syntax before the AST is materialized.
const MAX_SQL_RECURSION: usize = 64;

/// Extract exact table and view names from complete SQL statements.
pub(crate) fn extract_graph<E>(
    path: &str,
    language: Option<&str>,
    source: &str,
    check: &mut impl FnMut() -> Result<(), E>,
    mut semantics: Option<&mut SourceSemanticFacts>,
) -> Result<Option<SymbolGraph>, E> {
    if source.len() > MAX_SQL_PARSE_BYTES {
        return Ok(None);
    }
    let extension = normalized_language_extension(Path::new(path));
    // The shared parser has no MariaDB version or comment execution contract.
    if extension.as_deref() == Some(".mariadb")
        && (source.contains("/*!") || source.contains("/*M!"))
    {
        return Ok(None);
    }
    let bare_begin_is_transaction = matches!(
        extension.as_deref(),
        Some(".postgresql" | ".psql" | ".sqlite" | ".mysql" | ".mariadb")
    );
    let dialect: &dyn Dialect = match extension.as_deref() {
        Some(".postgresql" | ".psql") => &PostgreSqlDialect {},
        Some(".sqlite") => &SQLiteDialect {},
        Some(".mysql" | ".mariadb") => &MySqlDialect {},
        Some(".mssql") => &MsSqlDialect {},
        Some(".ora" | ".oracle") => &OracleDialect {},
        Some(".sql" | ".ddl" | ".schema") => &GenericDialect {},
        _ => return Ok(None),
    };
    check()?;
    let tokens = Tokenizer::new(dialect, source).tokenize_with_location();
    check()?;
    let Ok(mut tokens) = tokens else {
        return Ok(None);
    };
    if tokens.len() > MAX_SQL_TOKENS {
        return Ok(None);
    }
    if extension.as_deref() == Some(".mssql") {
        delimit_sql_server_batches(source, &mut tokens, check)?;
    }
    // The MySQL tokenizer expands executable comments. Even a possible opener
    // is enough to keep ALTER dependencies at file scope instead of guessing ownership.
    let track_table_owners = extension.as_deref() != Some(".mysql") || !source.contains("/*!");
    let mut parser = Parser::new(dialect)
        .with_recursion_limit(MAX_SQL_RECURSION)
        .with_tokens_with_locations(tokens);
    let mut graph = empty_graph(path, language, ParserKind::Structural);
    let mut positions = SqlSourcePositions::new(source);
    let mut table_owners = BTreeMap::new();
    let mut sqlite_bindings = (extension.as_deref() == Some(".sqlite") && semantics.is_some())
        .then(SqliteTableBindings::default);
    let mut statement_count = 0;
    let complete = loop {
        check()?;
        if parser.consume_token(&Token::SemiColon) {
            continue;
        }
        if parser.peek_token().token == Token::EOF {
            break true;
        }
        if statement_count >= MAX_SQL_STATEMENTS {
            break false;
        }
        let statement = parser.parse_statement();
        check()?;
        let Ok(statement) = statement else {
            break false;
        };
        // A bare BEGIN can start a procedural block. Some dialect adapters parse it
        // as a simple transaction when the next token is a semicolon.
        if matches!(
            &statement,
            Statement::StartTransaction {
                begin: true,
                transaction: None,
                ..
            }
        ) && !bare_begin_is_transaction
        {
            break false;
        }
        // A complete statement ends at EOF or a delimiter consumed at the next iteration.
        // Do not invoke the parser again after an error or skip unverified tokens.
        if !matches!(parser.peek_token().token, Token::SemiColon | Token::EOF) {
            break false;
        }
        if !record_declared_object(&statement, source, &mut positions, &mut graph, check)? {
            break false;
        }
        let last_symbol = graph.symbols.len().checked_sub(1);
        if let Some(bindings) = sqlite_bindings.as_mut()
            && !bindings.observe(&statement, last_symbol)
        {
            sqlite_bindings = None;
        }
        if let Some(keys) = declared_foreign_keys(
            &statement,
            extension.as_deref(),
            last_symbol,
            track_table_owners,
            &mut table_owners,
            check,
        )? && !record_foreign_keys(
            keys,
            source,
            &mut positions,
            &mut graph,
            semantics.as_deref_mut(),
            sqlite_bindings.as_mut(),
            check,
        )? {
            break false;
        }
        statement_count += 1;
    };
    if complete && let (Some(bindings), Some(facts)) = (sqlite_bindings, semantics) {
        bindings.resolve(&mut facts.dependencies, check)?;
    }
    if !complete {
        if graph.symbols.is_empty() && graph.relations.is_empty() {
            return Ok(None);
        }
        mark_graph_fallback(&mut graph);
    }
    Ok(Some(graph))
}

/// Source-local table names and reference facts for a complete SQLite main-schema batch.
#[derive(Default)]
struct SqliteTableBindings {
    /// SQLite folds decoded identifier spelling using ASCII case rules.
    tables: BTreeMap<String, usize>,
    /// A dependency fact ordinal and its unqualified table name, allowing forward references.
    references: Vec<(usize, String)>,
}

impl SqliteTableBindings {
    /// Admit ordinary CREATE TABLE statements that introduce distinct objects in main.
    fn observe(&mut self, statement: &Statement, declaration: Option<usize>) -> bool {
        let (Statement::CreateTable(table), Some(declaration)) = (statement, declaration) else {
            return false;
        };
        if table.temporary
            || table.if_not_exists
            || table.or_replace
            || table.external
            || table.query.is_some()
            || table.like.is_some()
            || table.clone.is_some()
        {
            return false;
        }
        let name = match table.name.0.as_slice() {
            [ObjectNamePart::Identifier(name)] => name,
            [
                ObjectNamePart::Identifier(schema),
                ObjectNamePart::Identifier(name),
            ] if schema.value.eq_ignore_ascii_case("main") => name,
            _ => return false,
        };
        self.tables
            .insert(name.value.to_ascii_lowercase(), declaration)
            .is_none()
    }

    /// SQLite REFERENCES syntax selects one table name in the owner's schema.
    fn record_reference(&mut self, fact: usize, target: &ObjectName) {
        if let [ObjectNamePart::Identifier(name)] = target.0.as_slice() {
            self.references
                .push((fact, name.value.to_ascii_lowercase()));
        }
    }

    /// Resolve only after the parser accepted every statement in the batch.
    fn resolve<E>(
        self,
        dependencies: &mut [SourceDependencyFact],
        check: &mut impl FnMut() -> Result<(), E>,
    ) -> Result<(), E> {
        for (index, (fact, name)) in self.references.into_iter().enumerate() {
            check_parser_iteration(index, check)?;
            dependencies[fact].target = self.tables.get(&name).copied();
        }
        Ok(())
    }
}

/// Mark a standalone SQL Server client command as a delimiter without changing source spans.
fn delimit_sql_server_batches<E>(
    source: &str,
    tokens: &mut [TokenWithSpan],
    check: &mut impl FnMut() -> Result<(), E>,
) -> Result<(), E> {
    let mut lines = (1_u64..).zip(source.lines()).peekable();
    for (index, token) in tokens.iter_mut().enumerate() {
        check_parser_iteration(index, check)?;
        let Token::Word(word) = &token.token else {
            continue;
        };
        if word.quote_style.is_some() || !word.value.eq_ignore_ascii_case("go") {
            continue;
        }
        let line = token.span.start.line;
        while lines.peek().is_some_and(|(number, _)| *number < line) {
            lines.next();
        }
        if let Some(&(number, text)) = lines.peek()
            && number == line
        {
            let command = text.split_once("--").map_or(text, |(command, _)| command);
            if command.trim_ascii().eq_ignore_ascii_case("go") {
                token.token = Token::SemiColon;
            }
        }
    }
    Ok(())
}

/// The table and exact target names of source-declared foreign keys in one statement.
struct DeclaredForeignKeys<'a> {
    /// Exact AST name of the table declaring the references.
    table: &'a ObjectName,
    /// Same-file declaration ordinal when the SQL source establishes the association.
    owner: Option<usize>,
    /// Referenced table names with their original token locations.
    targets: Vec<&'a ObjectName>,
}

/// Keep lexical ownership across statements that leave table identity unambiguous.
fn declared_foreign_keys<'a, E>(
    statement: &'a Statement,
    extension: Option<&str>,
    last_symbol: Option<usize>,
    track_table_owners: bool,
    table_owners: &mut BTreeMap<ObjectName, Option<usize>>,
    check: &mut impl FnMut() -> Result<(), E>,
) -> Result<Option<DeclaredForeignKeys<'a>>, E> {
    let (table, owner, targets) = match statement {
        Statement::CreateTable(table) => {
            let sql_server_temporary = extension == Some(".mssql")
                && matches!(table.name.0.last(), Some(ObjectNamePart::Identifier(name)) if name.value.starts_with('#'));
            if track_table_owners
                && !table.if_not_exists
                && !table.temporary
                && !table.or_replace
                && !sql_server_temporary
            {
                table_owners
                    .entry(table.name.clone())
                    .and_modify(|prior| *prior = None)
                    .or_insert(last_symbol);
            } else {
                table_owners.clear();
            }
            let mut targets = Vec::new();
            for constraint in &table.constraints {
                check()?;
                if let TableConstraint::ForeignKey(key) = constraint {
                    targets.push(&key.foreign_table);
                }
            }
            if !matches!(extension, Some(".mysql" | ".mariadb")) {
                for column in &table.columns {
                    check()?;
                    for option in &column.options {
                        check()?;
                        if let ColumnOption::ForeignKey(key) = &option.option {
                            targets.push(&key.foreign_table);
                        }
                    }
                }
            }
            (&table.name, last_symbol, targets)
        }
        Statement::AlterTable(table) if extension != Some(".sqlite") => {
            let mut targets = Vec::new();
            for operation in &table.operations {
                check()?;
                if let AlterTableOperation::AddConstraint {
                    constraint: TableConstraint::ForeignKey(key),
                    ..
                } = operation
                {
                    targets.push(&key.foreign_table);
                }
            }
            let owner = if !targets.is_empty() && targets.len() == table.operations.len() {
                table_owners.get(&table.name).copied().flatten()
            } else {
                table_owners.clear();
                None
            };
            (&table.name, owner, targets)
        }
        Statement::CreateIndex(_) => return Ok(None),
        _ => {
            table_owners.clear();
            return Ok(None);
        }
    };
    Ok(
        (is_named_object(table) && !targets.is_empty()).then_some(DeclaredForeignKeys {
            table,
            owner,
            targets,
        }),
    )
}

/// Publish table dependencies only for AST-proven `REFERENCES` target names.
fn record_foreign_keys<E>(
    keys: DeclaredForeignKeys<'_>,
    source: &str,
    positions: &mut SqlSourcePositions<'_>,
    graph: &mut SymbolGraph,
    mut semantics: Option<&mut SourceSemanticFacts>,
    mut sqlite_bindings: Option<&mut SqliteTableBindings>,
    check: &mut impl FnMut() -> Result<(), E>,
) -> Result<bool, E> {
    let DeclaredForeignKeys {
        table,
        owner,
        mut targets,
    } = keys;
    targets.sort_unstable_by_key(|name| name.span().start);
    let table_name = table.to_string();
    for name in targets {
        check()?;
        if !is_named_object(name) {
            return Ok(false);
        }
        let span = name.span();
        let start = positions.byte_at(span.start, check)?;
        let end = positions.byte_at(span.end, check)?;
        let Some((start, end)) = start.zip(end).filter(|(start, end)| start < end) else {
            return Ok(false);
        };
        let Ok(line) = usize::try_from(span.start.line) else {
            return Ok(false);
        };
        let relation = graph.relations.len();
        push_relation_preserving_target(
            graph,
            &table_name,
            &name.to_string(),
            RelationKind::DependsOn,
            line,
            &source[start..end],
        );
        if graph.relations.len() == relation {
            return Ok(false);
        }
        if let Some(facts) = semantics.as_deref_mut() {
            if let Some(bindings) = sqlite_bindings.as_deref_mut() {
                bindings.record_reference(facts.dependencies.len(), name);
            }
            facts.dependencies.push(SourceDependencyFact {
                relation,
                span: SourceByteSpan { start, end },
                source_span: None,
                owner,
                target: None,
            });
        }
    }
    Ok(true)
}

/// Record one static relational object with its verified name span.
fn record_declared_object<E>(
    statement: &Statement,
    source: &str,
    positions: &mut SqlSourcePositions<'_>,
    graph: &mut SymbolGraph,
    check: &mut impl FnMut() -> Result<(), E>,
) -> Result<bool, E> {
    let (name, detail) = match statement {
        Statement::CreateTable(table) => (&table.name, "sql-table"),
        Statement::CreateView(view) => (&view.name, "sql-view"),
        _ => return Ok(true),
    };
    if !is_named_object(name) {
        return Ok(false);
    }
    let span = name.span();
    let start = positions.byte_at(span.start, check)?;
    let end = positions.byte_at(span.end, check)?;
    let Some((start, end)) = start.zip(end).filter(|(start, end)| start < end) else {
        return Ok(false);
    };
    let (Ok(start_line), Ok(end_line), Ok(column_start), Ok(column_end)) = (
        usize::try_from(span.start.line),
        usize::try_from(span.end.line),
        usize::try_from(span.start.column.saturating_sub(1)),
        usize::try_from(span.end.column.saturating_sub(1)),
    ) else {
        return Ok(false);
    };
    if !push_symbol_with_metadata(
        graph,
        &name.to_string(),
        SymbolKind::Struct,
        start_line,
        end_line,
        None,
        Some(detail),
        &source[start..end],
        false,
        None,
    ) {
        return Ok(false);
    }
    if let Some(symbol) = graph.symbols.last_mut() {
        symbol.source_selector = Some(SymbolSourceSelector {
            byte_start: start,
            byte_end: end,
            column_start,
            column_end,
        });
    }
    Ok(true)
}

/// Require source-owned name parts for a durable object declaration.
fn is_named_object(name: &ObjectName) -> bool {
    name.0
        .iter()
        .all(|part| matches!(part, ObjectNamePart::Identifier(_)))
}

/// Translate ordered tokenizer locations with a single traversal of the original source.
struct SqlSourcePositions<'a> {
    /// Original UTF-8 byte stream and scalar values.
    characters: Peekable<CharIndices<'a>>,
    /// Source size for a location at the end of the last token.
    bytes: usize,
    /// One-based location of the next scalar value.
    location: Location,
}

impl<'a> SqlSourcePositions<'a> {
    /// Start at the same origin as the SQL tokenizer.
    fn new(source: &'a str) -> Self {
        Self {
            characters: source.char_indices().peekable(),
            bytes: source.len(),
            location: Location { line: 1, column: 1 },
        }
    }

    /// Return the exact byte offset for a location that does not precede the cursor.
    fn byte_at<E>(
        &mut self,
        target: Location,
        check: &mut impl FnMut() -> Result<(), E>,
    ) -> Result<Option<usize>, E> {
        let mut advanced = 0;
        while self.location < target {
            let Some((_, character)) = self.characters.next() else {
                return Ok(None);
            };
            check_parser_iteration(advanced, check)?;
            advanced += 1;
            if character == '\n' {
                self.location.line += 1;
                self.location.column = 1;
            } else {
                self.location.column += 1;
            }
        }
        Ok((self.location == target)
            .then(|| self.characters.peek().map_or(self.bytes, |(byte, _)| *byte)))
    }
}

#[cfg(test)]
mod tests {
    use std::{convert::Infallible, error::Error};

    use super::super::test_checks::{TestResult, check, check_eq};
    use super::*;

    fn parse(path: &str, source: &str) -> Option<SymbolGraph> {
        extract_graph(
            path,
            Some("sql"),
            source,
            &mut || Ok::<(), Infallible>(()),
            None,
        )
        .unwrap_or_else(|never| match never {})
    }

    #[test]
    fn sql_objects_slice_exact_quoted_multibyte_names_and_crlf_lines() -> TestResult {
        let source = "-- déclaration\r\n/* λ */ CREATE TABLE sales.\"Données\"(id int);\r\nCREATE VIEW \"Résumé\" AS SELECT id FROM sales.\"Données\";";
        let graph = parse("schema.sql", source).ok_or("expected structural SQL")?;
        check_eq!(graph.parser, ParserKind::Structural)?;
        check_eq!(graph.symbols.len(), 2)?;
        for (symbol, (expected, line, column, detail)) in graph.symbols.iter().zip([
            ("sales.\"Données\"", 2, 21, "sql-table"),
            ("\"Résumé\"", 3, 12, "sql-view"),
        ]) {
            let selector = symbol.source_selector.ok_or("missing SQL selector")?;
            check_eq!(symbol.name, expected)?;
            check_eq!(symbol.detail.as_deref(), Some(detail))?;
            check_eq!((symbol.line_start, symbol.line_end), (line, line))?;
            check_eq!(selector.column_start, column)?;
            check_eq!(selector.column_end, column + expected.chars().count())?;
            check_eq!(&source[selector.byte_start..selector.byte_end], expected)?;
        }
        check!(graph.relations.is_empty())?;
        Ok(())
    }

    #[test]
    fn vendor_suffixes_admit_named_objects_and_ambiguous_suffixes_retain_fallback() -> TestResult {
        for (path, source, expected) in [
            (
                "schema.postgresql",
                "CREATE TABLE public.item (id SERIAL);",
                "public.item",
            ),
            (
                "schema.sqlite",
                "CREATE TABLE item (id INTEGER PRIMARY KEY AUTOINCREMENT);",
                "item",
            ),
            (
                "schema.mysql",
                "CREATE TABLE `item` (id INT AUTO_INCREMENT);",
                "`item`",
            ),
            (
                "schema.mariadb",
                "CREATE TABLE `item` (id INT AUTO_INCREMENT);",
                "`item`",
            ),
            (
                "schema.mssql",
                "CREATE TABLE [dbo].[Item] (id INT IDENTITY);",
                "[dbo].[Item]",
            ),
            (
                "schema.oracle",
                "CREATE TABLE item (id NUMBER(10));",
                "item",
            ),
        ] {
            let graph =
                parse(path, source).ok_or_else(|| format!("expected structural SQL for {path}"))?;
            check_eq!(graph.symbols.len(), 1, "{path}")?;
            check_eq!(graph.symbols[0].name, expected, "{path}")?;
        }
        for path in [
            "schema.sparql",
            "schema.cypher",
            "schema.cql",
            "schema.sql.bak",
        ] {
            check!(
                parse(path, "CREATE TABLE item (id INT);").is_none(),
                "{path}"
            )?;
        }
        Ok(())
    }

    #[test]
    fn sql_server_standalone_go_preserves_declarations_and_original_spans() -> TestResult {
        let source = "CREATE TABLE [dbo].[Album] (\r\n\
                      id INT NOT NULL, CONSTRAINT pk PRIMARY KEY CLUSTERED (id));\r\n\
                      GO -- end the batch\r\n\
                      CREATE TABLE [GO] (label NVARCHAR(80) DEFAULT 'first\r\nGO\r\nlast')\r\n\
                      gO\r\n\
                      CREATE VIEW [dbo].[record_view] AS SELECT id FROM [dbo].[Album];\r\n";
        let graph = parse("schema.mssql", source).ok_or("expected SQL Server graph")?;
        check_eq!(graph.parser, ParserKind::Structural)?;
        check_eq!(graph.symbols.len(), 3)?;
        for (symbol, expected) in
            graph
                .symbols
                .iter()
                .zip(["[dbo].[Album]", "[GO]", "[dbo].[record_view]"])
        {
            let span = symbol
                .source_selector
                .ok_or("missing SQL Server selector")?;
            check_eq!(symbol.name, expected)?;
            check_eq!(&source[span.byte_start..span.byte_end], expected)?;
        }
        Ok(())
    }

    #[test]
    fn sql_server_does_not_treat_inline_words_or_other_dialects_as_batch_commands() {
        for (file, go) in [
            ("schema.postgresql", "GO"),
            ("schema.mssql", "GO;"),
            ("schema.mssql", "GO 2"),
            ("schema.mssql", "GO SELECT 1;"),
        ] {
            let source = format!(
                "CREATE TABLE first_table (id INT);\n{go}\nCREATE TABLE later_table (id INT);"
            );
            let graph = parse(file, &source);
            assert!(
                graph
                    .iter()
                    .flat_map(|graph| &graph.symbols)
                    .all(|symbol| symbol.name != "later_table"),
                "unexpected SQL Server batch delimiter in {file}: {go}"
            );
        }
    }

    #[test]
    fn unconsumed_malformed_and_oversized_sql_cannot_publish_structural_declarations() -> TestResult
    {
        let unconsumed = "CREATE TABLE valid (id int) END CREATE TABLE ignored (id int);";
        let dialect = GenericDialect {};
        let mut parser = Parser::new(&dialect)
            .try_with_sql(unconsumed)
            .map_err(|error| format!("expected a located SQL token stream: {error}"))?;
        let parsed_prefix = parser
            .parse_statements()
            .map_err(|error| format!("this upstream parser accepts the prefix: {error}"))?;
        check_eq!(parsed_prefix.len(), 1)?;
        check!(parser.peek_token().token != Token::EOF)?;
        for source in [
            unconsumed,
            "CREATE TABLE valid (id int); SELECT 'unterminated",
        ] {
            check!(parse("schema.sql", source).is_none(), "{source}")?;
        }
        let oversized = " ".repeat(MAX_SQL_PARSE_BYTES + 1);
        check!(parse("schema.sql", &oversized).is_none())?;
        let excessive_tokens = " ".repeat(MAX_SQL_TOKENS + 1);
        check!(parse("schema.sql", &excessive_tokens).is_none())?;
        let excessive_statements = "SELECT 1;".repeat(MAX_SQL_STATEMENTS + 1);
        check!(parse("schema.sql", &excessive_statements).is_none())?;
        Ok(())
    }

    #[test]
    fn sql_partial_coverage_retains_only_the_validated_statement_prefix() -> TestResult {
        let prefix = "CREATE TABLE retained (id int);";
        let unsupported = format!("{prefix} CREATE TABLE broken (; CREATE TABLE ignored (id int);");
        let too_many = format!(
            "{prefix}{}CREATE TABLE ignored (id int);",
            "SELECT 1;".repeat(MAX_SQL_STATEMENTS - 1),
        );
        for source in [&unsupported, &too_many] {
            let graph =
                parse("schema.sql", source).ok_or("expected a trustworthy SQL statement prefix")?;
            check_eq!(graph.parser, ParserKind::Fallback)?;
            check_eq!(graph.symbols.len(), 1)?;
            check_eq!(graph.symbols[0].name, "retained")?;
            check_eq!(graph.symbols[0].parser, ParserKind::Fallback)?;
            let selector = graph.symbols[0]
                .source_selector
                .ok_or("missing validated SQL name selector")?;
            check_eq!(&source[selector.byte_start..selector.byte_end], "retained")?;
        }
        Ok(())
    }

    #[test]
    fn sql_ambiguous_begin_does_not_promote_inner_declarations() -> TestResult {
        let dialect = MsSqlDialect {};
        let mut parser = Parser::new(&dialect)
            .try_with_sql("BEGIN; CREATE TABLE inner_table (id INT); END;")
            .map_err(|error| format!("expected a located SQL token stream: {error}"))?;
        let parsed = parser
            .parse_statement()
            .map_err(|error| format!("expected the upstream bare BEGIN result: {error}"))?;
        check!(matches!(
            parsed,
            Statement::StartTransaction {
                begin: true,
                transaction: None,
                has_end_keyword: false,
                ..
            }
        ))?;

        let source = "CREATE TABLE kept (id INT); BEGIN; CREATE TABLE inner_table (id INT); END;";
        for path in ["schema.sql", "schema.mssql", "schema.oracle"] {
            let graph = parse(path, source)
                .ok_or_else(|| format!("expected retained prefix for {path}"))?;
            check_eq!(graph.parser, ParserKind::Fallback, "{path}")?;
            check_eq!(graph.symbols.len(), 1, "{path}")?;
            check_eq!(graph.symbols[0].name, "kept", "{path}")?;
        }
        for (path, source) in [
            (
                "schema.mssql",
                "BEGIN TRANSACTION; CREATE TABLE kept (id INT); COMMIT;",
            ),
            (
                "schema.sqlite",
                "BEGIN; CREATE TABLE kept (id INT); COMMIT;",
            ),
            ("schema.mysql", "BEGIN; CREATE TABLE kept (id INT); COMMIT;"),
            (
                "schema.mariadb",
                "BEGIN; CREATE TABLE kept (id INT); COMMIT;",
            ),
            (
                "schema.postgresql",
                "BEGIN; CREATE TABLE kept (id INT); COMMIT;",
            ),
        ] {
            let graph = parse(path, source)
                .ok_or_else(|| format!("expected declared transaction for {path}"))?;
            check_eq!(graph.parser, ParserKind::Structural, "{path}")?;
            check_eq!(graph.symbols.len(), 1, "{path}")?;
            check_eq!(graph.symbols[0].name, "kept", "{path}")?;
        }
        Ok(())
    }

    #[test]
    fn sql_foreign_key_occurrences_keep_exact_spans_and_declaring_table_ordinals() -> TestResult {
        let source = "CREATE TABLE \"café\".\"p.arent\" (id INT);\r\n\
                      CREATE TABLE child (\r\n\
                        first INT REFERENCES \"café\".\"p.arent\"(id),\r\n\
                        CONSTRAINT fk FOREIGN KEY (first) REFERENCES \"café\".\"p.arent\"(id),\r\n\
                        second INT REFERENCES \"café\".\"p.arent\"(id),\r\n\
                        label VARCHAR(32) DEFAULT 'REFERENCES distractor');\r\n";
        let mut facts = SourceSemanticFacts::default();
        let mut check = || Ok::<(), Infallible>(());
        let mut graph = extract_graph(
            "schema.postgresql",
            Some("sql"),
            source,
            &mut check,
            Some(&mut facts),
        )
        .unwrap_or_else(|never| match never {})
        .ok_or("expected structural SQL")?;
        facts
            .bind_source_spans(source, &mut check)
            .unwrap_or_else(|never| match never {});
        facts.bind_source(&graph, source);
        check!(facts.matches_graph(&graph))?;
        check_eq!(facts.dependencies().len(), 3)?;
        for (index, fact) in facts.dependencies().iter().enumerate() {
            check_eq!(fact.relation, index)?;
            check_eq!(fact.owner, Some(1))?;
            check_eq!(
                &source[fact.span.start..fact.span.end],
                "\"café\".\"p.arent\""
            )?;
            check_eq!(graph.relations[index].kind, RelationKind::DependsOn)?;
            check_eq!(graph.relations[index].line, index + 3)?;
            check_eq!(graph.relations[index].source_name, "child")?;
        }
        facts
            .retain_graph_facts(&mut graph, &[true, false], &[false, true, true])
            .map_err(|error| format!("expected remapped dependency spans: {error}"))?;
        check!(facts.matches_graph(&graph))?;
        check_eq!(facts.dependencies().len(), 2)?;
        check!(
            facts
                .dependencies()
                .iter()
                .all(|fact| fact.owner.is_none() && fact.source_span.is_some())
        )?;
        check_eq!(facts.dependencies()[1].relation, 1)?;
        Ok(())
    }

    #[test]
    fn sql_alter_foreign_keys_keep_the_prior_table_and_distinct_source_spans() -> TestResult {
        let source = "CREATE TABLE \"café\".\"p.arent\" (id INT);\r\n\
                      CREATE TABLE child (id INT);\r\n\
                      CREATE TABLE unrelated (id INT);\r\n\
                      CREATE INDEX child_id ON child (id);\r\n\
                      ALTER TABLE child ADD CONSTRAINT fk FOREIGN KEY (id) REFERENCES \"café\".\"p.arent\"(id),\r\n\
                        ADD CONSTRAINT fk_two FOREIGN KEY (id) REFERENCES \"café\".\"p.arent\"(id);";
        let (graph, facts) = parse_dependencies("schema.postgresql", source)?;
        check_eq!(graph.symbols.len(), 3)?;
        check_eq!(graph.relations.len(), 2)?;
        check_eq!(facts.dependencies().len(), 2)?;
        for (index, fact) in facts.dependencies().iter().enumerate() {
            check_eq!(fact.relation, index)?;
            check_eq!(fact.owner, Some(1))?;
            check_eq!(
                &source[fact.span.start..fact.span.end],
                "\"café\".\"p.arent\""
            )?;
            check_eq!(graph.relations[index].source_name, "child")?;
            check_eq!(graph.relations[index].line, 5 + index)?;
        }
        Ok(())
    }

    #[test]
    fn sql_alter_unproven_table_owners_stay_at_file_scope() -> TestResult {
        for (file, prefix, table) in [
            ("schema.postgresql", "", "child"),
            (
                "schema.postgresql",
                "CREATE TABLE child (id INT); CREATE TABLE child (id INT);",
                "child",
            ),
            (
                "schema.postgresql",
                "CREATE TABLE child (id INT); SET search_path TO other;",
                "child",
            ),
            (
                "schema.postgresql",
                "CREATE TABLE child (id INT); ALTER TABLE child RENAME TO old_child;",
                "child",
            ),
            (
                "schema.postgresql",
                "CREATE TABLE IF NOT EXISTS child (id INT);",
                "child",
            ),
            (
                "schema.postgresql",
                "CREATE TABLE child (id INT);",
                "other.child",
            ),
            (
                "schema.mysql",
                "CREATE TABLE child (id INT); /*!40101 CREATE INDEX child_id ON child (id) */;",
                "child",
            ),
        ] {
            let source = format!(
                "{prefix}\r\nALTER TABLE {table} ADD CONSTRAINT fk FOREIGN KEY (id) REFERENCES parent(id);"
            );
            let (graph, facts) = parse_dependencies(file, &source)?;
            check_eq!(graph.relations.len(), 1, "{source}")?;
            let [fact] = facts.dependencies() else {
                return Err(format!("expected one dependency for {source}").into());
            };
            check_eq!(fact.owner, None, "{source}")?;
            check_eq!(&source[fact.span.start..fact.span.end], "parent")?;
        }
        Ok(())
    }

    #[test]
    fn sql_alter_migration_retains_a_dependency_before_invalid_syntax() -> TestResult {
        let source = "ALTER TABLE child ADD CONSTRAINT fk FOREIGN KEY (id) REFERENCES parent(id);\r\nBROKEN STATEMENT;";
        let (graph, facts) = parse_dependencies("migration.postgresql", source)?;
        check_eq!(graph.parser, ParserKind::Fallback)?;
        check!(graph.symbols.is_empty())?;
        check_eq!(graph.relations.len(), 1)?;
        check_eq!(facts.dependencies().len(), 1)?;
        check_eq!(facts.dependencies()[0].owner, None)?;
        check!(facts.matches_graph(&graph))?;
        check!(parse("schema.sqlite", source).is_none_or(|graph| graph.relations.is_empty()))?;
        Ok(())
    }

    #[test]
    fn sqlite_complete_main_schema_binds_forward_and_circular_dependencies() -> TestResult {
        let source = r#"
            CREATE TABLE main.first(id INTEGER PRIMARY KEY, peer INTEGER REFERENCES second(id));
            CREATE TABLE "SECOND"(id INTEGER PRIMARY KEY, peer INTEGER REFERENCES "FiRsT"(id));
        "#;
        let (mut graph, mut facts) = parse_dependencies("schema.sqlite", source)?;
        check_eq!(graph.symbols.len(), 2)?;
        check!(facts.matches_graph(&graph))?;
        let [first, second] = facts.dependencies() else {
            return Err("expected both foreign-key occurrences".into());
        };
        check_eq!((first.owner, first.target), (Some(0), Some(1)))?;
        check_eq!((second.owner, second.target), (Some(1), Some(0)))?;
        check_eq!(&source[first.span.start..first.span.end], "second")?;
        check_eq!(&source[second.span.start..second.span.end], r#""FiRsT""#)?;

        facts
            .retain_graph_facts(&mut graph, &[true, false], &[true, true])
            .map_err(|error| format!("expected exact occurrence remapping: {error}"))?;
        check!(facts.matches_graph(&graph))?;
        check_eq!(facts.dependencies()[0].owner, Some(0))?;
        check_eq!(facts.dependencies()[1].owner, None)?;
        check!(
            facts
                .dependencies()
                .iter()
                .all(|fact| fact.target.is_none())
        )?;
        Ok(())
    }

    #[test]
    fn sqlite_unproved_or_other_dialect_targets_retain_reference_spans() -> TestResult {
        let child = "CREATE TABLE child(id INTEGER REFERENCES parent(id));";
        let parent = "CREATE TABLE parent(id INTEGER PRIMARY KEY);";
        for (path, setup, suffix) in [
            ("schema.sql", parent, ""),
            (
                "schema.sqlite",
                "CREATE TEMP TABLE parent(id INTEGER PRIMARY KEY);",
                "",
            ),
            (
                "schema.sqlite",
                "CREATE TABLE aux.parent(id INTEGER PRIMARY KEY);",
                "",
            ),
            (
                "schema.sqlite",
                "CREATE TABLE IF NOT EXISTS parent(id INTEGER PRIMARY KEY);",
                "",
            ),
            (
                "schema.sqlite",
                parent,
                "CREATE TABLE PARENT(id INTEGER PRIMARY KEY);",
            ),
            (
                "schema.sqlite",
                parent,
                "ALTER TABLE parent RENAME TO renamed;",
            ),
            ("schema.sqlite", parent, "CREATE TABLE broken ("),
            (
                "schema.sqlite",
                "CREATE TABLE parent AS SELECT 1 AS id;",
                "",
            ),
            ("schema.sqlite", "", ""),
        ] {
            let source = format!("{setup}{child}{suffix}");
            let (graph, facts) = parse_dependencies(path, &source)?;
            let [fact] = facts.dependencies() else {
                return Err(format!("expected exact unresolved evidence for {source}").into());
            };
            check!(facts.matches_graph(&graph))?;
            check_eq!(fact.target, None, "{source}")?;
            check_eq!(&source[fact.span.start..fact.span.end], "parent")?;
        }
        let (_, facts) = parse_dependencies(
            "schema.sqlite",
            r#"CREATE TABLE "Å"(id INTEGER PRIMARY KEY);
               CREATE TABLE child(id INTEGER REFERENCES "å"(id));"#,
        )?;
        check_eq!(facts.dependencies()[0].target, None)?;
        Ok(())
    }

    fn parse_dependencies(
        path: &str,
        source: &str,
    ) -> Result<(SymbolGraph, SourceSemanticFacts), Box<dyn Error>> {
        let mut facts = SourceSemanticFacts::default();
        let graph = extract_graph(
            path,
            Some("sql"),
            source,
            &mut || Ok::<(), Infallible>(()),
            Some(&mut facts),
        )
        .unwrap_or_else(|never| match never {})
        .ok_or_else(|| format!("expected SQL graph for {source}"))?;
        facts.bind_source(&graph, source);
        Ok((graph, facts))
    }

    #[test]
    fn sql_mysql_does_not_publish_ignored_inline_references() -> TestResult {
        let source = "CREATE TABLE child (a INT REFERENCES inline_ignored(id), b INT, FOREIGN KEY (b) REFERENCES table_dependency(id));";
        let graph = parse("schema.mysql", source).ok_or("expected MySQL source")?;
        check_eq!(graph.relations.len(), 1)?;
        check_eq!(graph.relations[0].target_name, "table_dependency")?;
        Ok(())
    }

    #[test]
    fn sql_mariadb_preserves_explicit_foreign_keys_and_defers_versioned_forms() -> TestResult {
        let source = "CREATE TABLE child (a INT REFERENCES version_dependent(id), b INT);\r\n\
                      ALTER TABLE child ADD CONSTRAINT fk FOREIGN KEY (b) REFERENCES table_dependency(id);";
        let (graph, facts) = parse_dependencies("schema.mariadb", source)?;
        check_eq!(graph.parser, ParserKind::Structural)?;
        check_eq!(facts.dependencies().len(), 1)?;
        check_eq!(facts.dependencies()[0].owner, Some(0))?;
        check_eq!(graph.relations[0].target_name, "table_dependency")?;
        for marker in ["/*!", "/*M!"] {
            let source = format!("{marker}100100 USE other */;\r\n{source}");
            check!(parse("schema.mariadb", &source).is_none())?;
        }
        Ok(())
    }
}
