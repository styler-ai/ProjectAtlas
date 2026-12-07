# Language navigation quality

## Context

The generated capability registry and accepted parser-pack manifest own current support claims. In the published baseline ABAP is catalog-only, COBOL and Fortran have optional grammars with limited navigation, and Ruby and SQL use fallback extraction. Python already has a built-in parser, symbols, and static resolution with documented limits.

## Goals / Non-Goals

Deliver the required five languages through the existing repository-navigation workflow and audit the major built-in languages. Make legacy-to-Rust planning useful with accurate source evidence. Do not introduce a transpiler, compiler, generic external-provider framework, duplicate graph, or a uniform support flag that hides different capability levels.

## Decisions

### Define full support by observable work

Each required language must recognize its declared source forms, expose useful declarations and exact spans, follow provable static calls and dependencies, answer normal CLI/MCP navigation and analysis queries, and refresh correctly after changes. Include representative dialects and a documented encoding boundary. Dynamic or malformed source must retain partial/unresolved evidence; absence from the graph is not proof that a declaration is dead.

### Reuse the seven-crate ownership

Detection and capability identity stay in core. Existing parser and symbol owners extract typed facts; existing resolvers establish only justified targets; the database owns derived generations and authored-state preservation; service, CLI, and MCP expose the same facts. Inspect and repair the shared contained-grammar-to-fact handoff before adding language adapters. Prefer existing canonical grammar dependencies and a small language owner over a new framework. Use built-in grammars where that is the smallest maintained route to all-platform support.

### Deliver the required set before optional breadth

ABAP, COBOL, Fortran, Ruby, and SQL are the minimum 0.6.0 commitment. Start with their detector/dialect contracts, then useful symbols, static facts and resolution, navigation/analysis, and incremental/platform proof. SQL requires an explicit dialect matrix, prioritizing the shared core and PostgreSQL, SQLite, MySQL/MariaDB, SQL Server, and Oracle. A dialect not proven remains explicitly limited.

Audit Rust, Python, JavaScript/TypeScript, Java, C/C++, C#, Go, Kotlin, PHP, and PowerShell against the same feature matrix. Repair material gaps and add other major or legacy languages when evidence, licensing, and maintainability support them. Do not substitute a large grammar count for completing the required set.

ABAP uses the pinned MIT Tree-sitter outline grammar for class and interface declarations, chained method declarations, and qualified method implementations with exact source selectors. The native archives retain both upstream MIT notices. The grammar accepts generic statement tokens, so the graph reports incomplete relation coverage even when all outline nodes parse. Includes, macros, and malformed structure can leave only an earlier verified outline. Call and dependency bindings require separate evidence. [ABAP outline grammar](https://github.com/zooloo303/tree-sitter-abap/tree/14db66a2f6c45b1992d5e252148a7d5a05724d86) · [SAP ABAP Objects](https://help.sap.com/docs/abap-cloud/abap-keyword/abap-objects-keywords)

The COBOL detector recognizes `.cobol`, `.cob`, `.cbl`, and `.cpy`, including uppercase extensions. The native outline uses the same language identity for full and incremental scans with or without an optional pack. It reads standard fixed source records and a leading `>>SOURCE FORMAT IS FREE` selection, preserving declaration names and their physical byte selectors. Its first profile covers named programs, sections, paragraphs, and simple group and picture declarations in program data and copybooks. In a declared IDENTIFICATION or ID division, a single-record alphabetic PROGRAM-ID accepts the optional separator periods documented by [IBM](https://www.ibm.com/docs/en/cobol-zos/6.3.0?topic=appendixes-extensions-cobol-standards). Data entries behind an opaque level or unexpanded COPY stay unpublished until the source establishes their owner. The outline leaves relation coverage partial. Tab-expanded records, continuations, unsupported directives, replacement preprocessing, and embedded execution blocks can limit it to the verified prefix. COPY resolution and installed all-platform navigation require separate proof. The new pack retains the other 148 grammars. The published v0.5.1 pack stays paired with its existing runtime. [GnuCOBOL programmer’s guide](https://gnucobol.sourceforge.io/HTML/gnucobpg.html) · [GnuCOBOL copybook search order](https://gnucobol.sourceforge.io/faq/)

An admitted single-record literal CALL has an exact operand occurrence owned by its source procedure. A complete plain COPY statement has an exact dependency occurrence owned by its source section or file. The runtime keeps these targets unresolved when compiler and runtime search configuration are unavailable. A file with the same name does not authorize a binding. Statement layout, comment and literal boundaries, and unsupported preprocessing remain visible in the partial coverage. [GnuCOBOL CALL and COPY](https://gnucobol.sourceforge.io/HTML/gnucobpg.html)

A period-terminated single-record `PERFORM procedure-name.` can bind to a unique indexed paragraph or section in the same source program by case-insensitive name. Numeric paragraph labels and numbered section headers retain their original spelling and selectors. Duplicate names, declaratives, and unexpanded COPY regions prevent an unverified binding. Range forms, qualified and looping forms, and other record layouts remain outside this relation profile. [GnuCOBOL programmer’s guide](https://gnucobol.sourceforge.io/HTML/gnucobpg.html)

Ruby uses the built-in Tree-sitter grammar for modules, classes, methods, and source spans. The CLI and MCP expose instance and singleton dispatch when the declaration syntax proves it. A runtime-selected receiver, method declared in a receiver-changing block, or second-level singleton scope leaves method coverage partial. Containment uses the target declaration's line and grammar role to distinguish same-named instance and singleton methods. A complete literal top-level `require_relative` or explicit `::Kernel.require_relative` can identify the indexed Ruby file selected by standard `Kernel` semantics. A lowercase `.rb` suffix selects an explicit Ruby source. Other feature names can receive `.rb`, including dotted names and names ending in uppercase `.RB`. Requests with a recognized native-extension suffix remain unresolved across platforms. Source-local shadowing and reflective changes to that binding suppress exact resolution. The result establishes the requested source path under those semantics. Runtime changes elsewhere can affect execution. Load-path searches, interpolated features, and paths outside the checkout remain unresolved. [Ruby Kernel documentation](https://docs.ruby-lang.org/en/4.0/Kernel.html#method-i-require_relative)

SQL uses the pinned `sqlparser` AST for complete top-level `CREATE TABLE` and `CREATE VIEW` declarations. `.sql`, `.ddl`, and `.schema` use the common grammar. `.postgresql` and `.psql`, `.sqlite`, `.mysql`, `.mssql`, and `.ora` or `.oracle` select the respective vendor parser. Explicit `.mariadb` files use the common MariaDB and MySQL grammar for shared DDL. ProjectAtlas preserves the exact original bytes of qualified and quoted names and bounds input size, token count, recursion, and statement count. At a parser failure, an ambiguous procedural `BEGIN`, or a reached statement bound it retains only previously validated declarations with partial coverage. Lexically invalid input and other detection aliases use the existing fallback route. Dialect-specific dependency and procedure support require separate evidence. [sqlparser 0.64.0](https://docs.rs/crate/sqlparser/0.64.0)

For `CREATE TABLE`, table-level foreign keys and eligible inline `REFERENCES` provide declared dependencies with exact target name spans. The supported `ALTER TABLE ... ADD [CONSTRAINT] FOREIGN KEY` form uses the same occurrence model. It attaches lexically to a unique earlier ordinary table declaration with the same exact parsed name across ordinary table creates, index declarations, and foreign-key-only alterations. Other statements or ambiguous declarations interrupt that association. Migration-only or ambiguous references keep the source file as their owner and the target span as exact evidence. Multiple references retain distinct source locations. MySQL skips unenforced inline references and uses file ownership for ALTER references when executable comments can affect identity. SQLite keeps its inline references. Its ALTER route excludes the unsupported table-constraint form. Targets remain unresolved until database and schema bindings are established. [MySQL 8.4 CREATE TABLE](https://dev.mysql.com/doc/refman/8.4/en/create-table.html) · [MySQL comments](https://dev.mysql.com/doc/refman/8.4/en/comments.html) · [SQLite ALTER TABLE](https://www.sqlite.org/lang_altertable.html)

In `.mssql` files, a standalone unquoted `GO` can delimit batches with an optional trailing line comment. The tokenizer retains the original name positions on both sides. Batch repeat counts, `GO;`, and other utility forms retain the parser's existing coverage limits. [SQL Server batch separator](https://learn.microsoft.com/en-us/sql/t-sql/language-elements/sql-server-utilities-statements-go)

The MariaDB route handles explicit table-level foreign keys in the shared syntax. Column-level shorthand is version-dependent and remains outside this route. Possible executable comment openers use fallback, since filename evidence cannot establish the server version or which comment statements run. [MariaDB CREATE TABLE](https://mariadb.com/docs/server/reference/sql-statements/data-definition/create/create-table) · [MariaDB executable comments](https://mariadb.com/docs/server/reference/sql-statements/comment-syntax)

### Preserve source and publication authority

Use current saved bytes and exact root/database bindings. Wrong-root, missing-index, stale-selector, malformed-source, and unsupported-encoding states remain typed and bounded. Language indexing cannot mutate source or transfer authored purposes on rename. Failed or cancelled work leaves the last complete generation readable.

### Test navigation and migration work

Use focused positive, negative, malformed, dynamic, dialect, and encoding fixtures plus pinned real projects. Check expected declarations, source spans, calls, imports, analysis uncertainty, and current-source readback. Exercise init, scan, incremental change, rename/delete, CLI/MCP parity, cancellation, retry, and reopen. Measure cold and changed/unchanged refresh cost, output and memory bounds, worker usage, and publication hold time at representative scale. Prove installed Windows, Linux, macOS Intel, and Apple Silicon behavior.

A legacy-to-Rust example traces a bounded component, entry points, shared data and external boundaries, identifies affected callers, and cites original source while the agent plans Rust code and behavior-preservation tests. External SAP/database/runtime facts remain visible unknowns unless separately supplied and verified.

## Risks / Trade-offs

- A grammar succeeds but useful facts are discarded: inspect the shared parser-to-graph handoff and verify persisted facts through real navigation.
- Dynamic dispatch creates false dead-code findings: carry unresolved and incomplete coverage through analysis and exact evidence.
- Legacy dialects or encodings break otherwise clean fixtures: freeze representative source forms and test the supported boundary explicitly.
- Optional-pack containment excludes a platform: choose a maintained supported route for required intelligence on all four native tuples.
- More language work causes indexing or query amplification: retain bounded workers and transactional publication and compare representative resource measurements.

## Migration Plan

This PR publishes the plan only. Future implementation lands one complete language/shared-boundary slice at a time with its causal tests and updated capability documentation. Preserve existing databases and APIs; use the normal versioned migration path if a demonstrated persisted-contract change is necessary. Keep required languages incomplete until installed behavior and independent review pass.

Fortran uses a pinned native grammar for named program units, modules, procedures, interfaces, and derived types. It supports free form and standard fixed records with bounded continuations between tokens. Selectors map back to the original bytes, including line endings and physical continuation markers. The detector recognizes `.f`, `.for`, `.ftn`, `.f90`, `.f95`, `.f03`, and `.f08`. The parser leaves unsupported preprocessing, textual includes, and compiler-specific source forms partial. The atlas resolves an eligible `USE` to an indexed module declaration by case-insensitive name and reports duplicates as ambiguous. It omits repository lookup for explicit `INTRINSIC` and for standard intrinsic names without an explicit `NON_INTRINSIC` qualifier. A direct unqualified `CALL` in a completely parsed program unit can resolve to a unique subroutine defined in that unit's `CONTAINS` section. Other calls retain their occurrence with an unresolved target, including procedure-pointer dispatch. The optional pack keeps the other 149 accepted grammar identities. Fortran moves into the native runtime across all four platforms, and the published v0.5.1 150-grammar pack remains available with its original runtime. [GNU Fortran source extensions](https://gcc.gnu.org/onlinedocs/gfortran/GNU-Fortran-and-GCC.html) · [Fortran internal procedures](https://www.intel.com/content/www/us/en/docs/fortran-compiler/developer-guide-reference/2026-0/internal-procedures.html)

## Dependencies / Cross-Issue Impact

N/A: no open implementation prerequisite is established. Issue #493 accepts the combined 0.6.0 product after #563 closes. Surface work #310 and incremental-refresh work #708 can proceed independently until a concrete shared-boundary change requires coordination. The completed PHP work supplies a structural example, not a dependency on compiler-complete semantics.

## Open Questions

None.
