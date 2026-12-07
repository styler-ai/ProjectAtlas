# v0.5.0 release architecture

Each mapped v0.5.0 issue owns one focused view below. The release graph in `openspec/issue-map.json` owns hierarchy and implementation order; #492 owns acceptance only and closes after every child issue.

## Issue task authority and owner slices

```mermaid
flowchart LR
    LocalTasks[(Mapped local tasks.md)] --> OwnerSlice{Issue-map owner slice}
    OwnerSlice --> Implementation[Exactly one visible Implementation Tasks section]
    IssuePacket[Complete issue packet] --> Acceptance[Exactly one canonical Acceptance and Review Tasks section]
    Implementation --> Sync[Exact text, order, ownership, and state mirror]
    Acceptance --> Gates[Five ordered review gates]
    Sync --> Contract
    Gates --> Contract
    PR[Hosted PR candidate] --> Owner[One open owner against live state]
    PR --> Base[Unrelated open slices against accepted PR base]
    Push[Git pre-push ref-update records] --> MainTarget["Exactly one refs/heads/main target"]
    Push --> CandidateTarget["Exactly one non-main refs/heads/* target"]
    Push --> InvalidTarget["Zero or multiple records; deletions; malformed or unsupported targets"]
    MainTarget --> Global[Global live-state validation]
    CandidateTarget --> CandidateObject["Non-zero local OID equals validated HEAD"]
    CandidateObject --> CandidateClean["No tracked, staged, or non-ignored untracked changes; no hidden flags; issue map, mapped tasks, and linked docs are regular candidate-tree files read from their blobs with replacement refs disabled"]
    CandidateClean --> Candidate[Local candidate branch]
    Candidate --> CandidateOwner["Each post-base subject has one same-owner (#NNN) reference"]
    Candidate --> CandidateBase["Unrelated open slices against accepted origin/main base"]
    Owner --> Contract
    Base --> Contract
    CandidateOwner --> Contract
    CandidateBase --> Contract
    Closed[Already CLOSED mapped issue] --> Inert[Native closed state only; no body migration or validation]
    Reopened[Reopened mapped issue] --> Implementation
    Hidden[Hidden, duplicate, or legacy open fields] --> Reject[Fail closed]
    InvalidTarget --> Reject
    Contract --> Ready[Truthful incremental or closure-ready state]
```

## Acceptance-state transition

```mermaid
stateDiagram-v2
    [*] --> ImplementationIncomplete
    ImplementationIncomplete --> ImplementationIncomplete: remains incomplete
    ImplementationIncomplete --> ReviewReady: all implementation checked
    ReviewReady --> ReviewInProgress: first acceptance checked
    ReviewInProgress --> Complete: all five acceptance complete
    ReviewInProgress --> ImplementationIncomplete: implementation reopens and resets acceptance
    note right of ReviewInProgress
        Acceptance checks advance as a checked prefix only
    end note
    Complete --> [*]: closure or release allowed
```

## PHP language-guidance evidence flow

```mermaid
flowchart LR
    registry[Language capability registry] --> fixtures[PHP fixtures and parser evidence]
    fixtures --> repos[Representative PHP repository tasks]
    repos --> decision{Claim established?}
    decision -->|yes| skill[Version-matched PHP guidance]
    decision -->|no| abstain[Explicit fallback or abstention]
    skill --> navigation[Overview to exact slice workflow]
    abstain --> navigation
```

## Reverse-caller query and decision boundary

```mermaid
flowchart LR
    summary[File summary symbols] --> aliases[Module and symbol aliases]
    aliases --> imports[(Bounded import-relation reads)]
    imports --> calls[(Exact call-target reads)]
    calls --> match[Ambiguity-safe caller matching]
    match --> output[Deterministic bounded called_by]
    baseline[Baseline measures and plans] --> decision{Material winner?}
    candidate[Smallest candidate] --> decision
    decision -->|yes| imports
    decision -->|no| retain[Retain current path]
```

## Graph-construction worker and publication ownership

```mermaid
flowchart TB
    probe[Advisory writer probe] -->|available; release probe| parse
    probe -->|busy| cleanup
    budget[Existing bounded stage worker ceilings] --> parse[Symbol parsing]
    budget --> derive[Graph derivation]
    budget --> admission[Graph-identity admission]
    budget --> summaries[Structural summaries]
    parse --> derive
    derive --> admission
    admission --> summaries
    summaries --> staged[Prepared generation]
    staged --> tx[(Short SQLite publication transaction)]
    tx --> current[One current generation]
    cancel[Cancellation or failure] --> cleanup[Discard staging; retain last complete generation]
```

The arrows show owning stage order in the publication pipeline, not a claim that
structural summaries consume graph rows; summaries reuse parser inputs after
graph projection. For #358, the existing bounded stage worker ceilings remain in
place because the measured shared-pool candidate did not produce a material
full-envelope improvement. Graph derivation and graph-identity admission remain
the existing sequential owning stages, and publication keeps its current atomic
transaction. The advisory writer probe refuses existing contention before
expensive staging and immediately releases its transaction. It reserves no
writer lease: final publication still revalidates inputs and acquires the
authoritative writer transaction, rolling back on late contention or failure.
The reproducible baseline/candidate evidence is recorded in
[`docs/benchmarks/v050-358-resource-measurement.md`](benchmarks/v050-358-resource-measurement.md).

## Filtered custom-harness timeout ownership

```mermaid
sequenceDiagram
    participant Job as Release verify job
    participant Step as Filtered custom harness step
    participant Cargo as Existing cargo test command
    Job->>Step: Start with step timeout
    Step->>Cargo: Run unchanged command
    alt completes in bound
        Cargo-->>Step: Output and exit status
        Step-->>Job: Preserve result
    else exceeds bound
        Step-->>Job: GitHub Actions timeout failure
    end
```

## Entrypoint-profile reachability

```mermaid
flowchart LR
    request[Typed non-persistent profile] --> validate[Validate root, generation, anchors, families, bounds]
    validate --> normalized_graph[(Existing normalized graph)]
    normalized_graph --> traverse[Bounded node-simple reachability]
    traverse --> reachable[Reachable]
    traverse --> candidate[Evidence-backed unreachable candidate]
    traverse --> unknown[Inconclusive: dynamic, unsupported, incomplete, or truncated]
    reachable --> output[Typed bounded analysis result]
    candidate --> output
    unknown --> output
```

## npm runtime selection and integrity

The v0.6.0 distribution plan for #388 uses the official native archives from the same release build. The package carries their exact source revision and digests. Both npm shims and the explicit npm script share materialization. A cache hit is reverified under the same per-key lock used for staging. The lock is released before returning the verified path or launching the runtime.

```mermaid
flowchart TB
  build[Four native archives and digest proofs] --> manifest[Versioned manifest in the npm tarball]
  aliases[atlas and projectatlas shims] --> select[Select the exact supported host tuple]
  explicit[Explicit materialize script] --> select
  manifest --> select
  select --> authority{Cache path has trusted write authority?}
  authority -->|no| reject[Report typed failure]
  authority -->|yes| lease[Acquire per-key cache lock]
  lease --> cache{Trusted and verified cache slot available?}
  cache -->|yes| ready[Release lock and return verified path]
  cache -->|no| stage[Stage exact local or HTTPS archive]
  stage --> verify{Archive digest, executable digest and version valid?}
  verify -->|no| reject
  verify -->|yes| publish[Reserve a slot and link executable without overwrite]
  publish --> ready
  ready -->|npm shims| cli[Launch native CLI or stdio MCP]
  ready -->|Materialize script| path[Print verified executable path]
```

## Real host configuration consumption

```mermaid
sequenceDiagram
  participant I as Installer
  participant C as Isolated host config root
  participant H as Real host CLI
  participant M as Generated ProjectAtlas MCP config
  participant R as Verified runtime
  participant L as Isolated loopback model endpoint
  I->>C: write host-specific config and plugin/skill state
  H->>C: parse/list configuration through native reader
  H->>M: consume generated MCP entry from native config
  H->>R: launch generated runtime with exact root/database/config/version
  R-->>H: initialize + tools/list
  alt OpenCode native title preflight
    H->>L: no-tools title request
    L-->>H: bounded title response
  end
  H->>L: model request with ProjectAtlas tool schema
  L-->>H: exactly one tool_use/tool_call
  H->>R: invoke atlas_slice through the launched MCP session
  R-->>H: source evidence for the isolated fixture
  H->>L: matching tool_result with the source marker
  L-->>H: final bounded marker and end_turn/[DONE]
  H-->>I: host output plus causal isolated source evidence
  Note over H,L: Synthetic key, localhost only, isolated roots, no ambient credentials
```

## Released-main database baseline decision

```mermaid
flowchart LR
    normal[Measure normal init and scan] --> decision{Net product benefit?}
    seed[Measure exact-revision seed] --> decision
    decision -->|no| retain[Retain normal initialization]
    decision -->|yes| verify[Verify digest, revision, schema, runtime]
    verify --> copy[Create private writable project copy]
    copy --> refresh[Reconcile current and dirty source]
    verify -->|invalid| fallback[Typed full-init fallback]
    refresh --> local[(Independent project database)]
```

## Deterministic architecture-community analysis

```mermaid
flowchart LR
    normalized_graph[(Current normalized graph)] --> admit[Resolved local non-containment edges]
    admit --> bound[Node, edge, time, memory, iteration bounds]
    bound -->|complete and within bounds| labels[Stable-order weighted label propagation]
    bound -->|partial coverage or node/edge/intermediate-memory overflow| uncertain[Typed inconclusive or truncated result]
    labels --> ids[Stable parameter-and-member community IDs]
    ids --> result[Bounded returned output: members, evidence, coverage, convergence, truncation]
    uncertain --> result
```

## Bounded PDF and DOCX extraction

```mermaid
flowchart LR
    file[Repository file bytes] --> admit{PDF or DOCX magic and policy?}
    admit -->|no| unsupported[Typed unsupported coverage]
    admit -->|yes| limits[Compressed, expanded, time, memory, entry, recursion limits]
    limits --> format{Admitted format}
    format -->|PDF| pdf[Fixed WASI guest in-process: memory and fuel ceilings]
    format -->|DOCX| docx[Bounded ZIP read and streaming XML]
    pdf --> evidence[Text plus exact format locator and provenance]
    docx --> evidence
    pdf -->|malformed, limited or canceled| bounded
    docx -->|malformed, limited or canceled| bounded
    evidence --> publish[(Atomic indexed-text and graph publication)]
    publish --> navigate[Search, summary, graph, exact evidence]
    limits -->|exceeded or canceled| bounded[Typed bounded failure; no complete claim]
```

The same extraction result supplies bounded literal content summaries and suggested
purposes before its sparse graph is published; authored purposes remain unchanged.
The document boundary pins a fixed `pdf-extract` `0.12.0+projectatlas` guest
with `lopdf` `0.44.0`, the `wasmi`/`wasmi_core` `2.0.0` host, `quick-xml`
`0.42.0`, and `zip` `9.0.3` (ZIP defaults disabled, only `deflate-flate2-zlib-rs` enabled).
The PDF guest is embedded build-owned code; callers cannot select modules.
Linux x86-64 with the repository-pinned Rust toolchain and locked WASI dependency
tree is its canonical builder. `packaging/pdf-parser/build.py --install-target
--validate` rebuilds and requires exact equality with the checked-in bytes in CI;
`--write` is an explicit artifact update on that builder. Other hosts reject byte
production and use `--validate --source-only` for guest format, Clippy, native
tests, and locked dependency checks. All native platform jobs test the same
embedded canonical guest through extraction, CLI/MCP navigation, and measurements.
The build resolves dependency sources before canonical source-path remapping and
uses one release code-generation unit. Cross-host compiler output equality is
not an artifact claim.
One process-local admission lease covers both document formats and observes caller
cancellation and deadlines while queued, preventing source-worker parallelism from
multiplying parser memory envelopes. Each parse has 64 MiB linear memory, a 1 MiB
interpreter value stack, 256 call depth, 500 million total instruction fuel,
and a ten-second ceiling for Store setup, guest execution, and output that respects
an earlier caller deadline. Fixed trusted module translation runs once per process
under the original caller control, checked before and after initialization; a
deadline-free library caller supplies no initialization deadline. Fuel
suspensions check cancellation; real allocation denial remains a typed limit.
The host supplies bounded entropy and an empty environment, with no filesystem,
network, clock, or process capabilities. Page-tree validation and bounded
stream decoding precede exact-page formatting, including Form text with inherited graphics state, composed caller/Form
matrices, and scoped fonts. A structure-root child-link preflight refuses ActualText
replacements before formatting, including replacements on ancestors of marked content.
Ordinary tagged content remains admitted; malformed or cyclic child links fail closed.
The preflight neither interprets logical order nor follows ParentTree mappings.
Image pixels remain opaque. Local dependency patches and retained
attribution are documented in `packaging/pdf-parser/vendor/pdf-extract/PROJECTATLAS.md`.
PDF admission requires a `%PDF-` header and extracts only page text; DOCX
admission requires a ZIP header, admits only stored or DEFLATE entries, rejects
unsafe, duplicate, encrypted, or otherwise unsupported package input, and passes
only `word/document.xml` to the parser. Nested WordprocessingML text boxes retain
and resume their outer paragraph/run context, emitting interrupted run fragments
in document order with their original decoded byte offsets. Complex-field code
and deleted-text carriers are validated without execution or publication;
enclosing deleted/moved-from revisions also suppress every text leaf, separator,
and field-state mutation while retaining source paragraph/run numbering;
cached field results and instruction-text leaves outside field-code regions
remain literal document text. Each complete decoded text leaf honors inherited
`xml:space`, trimming only XML edge whitespace in default mode and retaining it
in preserve mode before logical run offsets are published; invalid modes fail
as malformed input. Live page-number and date blocks and footnote/endnote reference
markers return typed unsupported input because their text requires evaluation;
note parts are not traversed. Field nesting has its own 64-level bound and is
isolated across text-box contexts. Markup Compatibility alternatives select only
the first choice whose required namespaces are understood WordprocessingML, or
the fallback. Root `mc:Ignorable` policies retain at most 64 distinct namespace
URIs and skip unknown extension subtrees; aliases follow URI identity. Nested
policies and nonempty `mc:ProcessContent` or `mc:MustUnderstand` return typed
unsupported input. Unselected branches cannot alter text, locators, or field context;
they retain XML depth, well-formedness, and declaration checks. Explicit language overrides take precedence
over a PDF/DOCX extension. Explicit nonbreaking and soft hyphens retain their
Unicode characters and count toward decoded byte offsets. Positional tabs and
saved page breaks use the existing tab/newline separators. Font-coded `w:sym`
glyphs return typed unsupported input instead of guessed or omitted text.
Each result carries a page/text-span or
part/paragraph/run/text-span locator plus its actual emitted-text line range
for symbol slicing, parser provenance, and a complete
coverage marker. Normal text, symbol, and summary admission uses the document
parser's 8 MiB raw-input ceiling; ordinary source retains its configured ceiling.
The boundary caps input/compressed package bytes at 8 MiB,
expanded package bytes at 32 MiB, the native source/parser staging envelope at 96 MiB,
retained output at 4 MiB, and package entries and evidence facts at 256 and
4,096 respectively; embedded-document recursion is limited to zero (the outer
document depth is one). It never executes macros,
scripts, external references, OCR, or embedded documents. Valid text is reused
by the existing `file_texts` FTS projection and locator-bearing blocks by the
existing graph publication transaction; no document-specific SQLite schema is
needed. Any malformed, mismatched, encrypted, over-limit, canceled, or
source-changed operation fails before publication, preserving the last complete
generation. The staging envelope excludes shared interpreter translation and allocator
overhead; process RSS is measured separately in platform proof. `.github/scripts/measure-bounded-documents.py`
scans three fresh isolated repositories, each with 64 sixteen-page PDFs and 64
sixty-four-paragraph DOCX files, using the optimized native CLI. It checks the
exact indexed file count and records CPU time, peak RSS, wall time, database and
output bytes, and native I/O counters. Windows reports process read/write
operations and transferred bytes; Linux/macOS report `wait4` filesystem block
operations, without claiming byte-equivalence across platforms. CI retains each
platform's report with the measured binary SHA-256. Per-run acceptance ceilings
are 120 seconds wall time, 90 seconds CPU, 768 MiB peak RSS, 64 MiB database,
1 MiB captured output, and two million native I/O operations. These are fixed-case
regression ceilings; hostile per-document limits remain enforced by the parser.

## Invalid graph identity admission

```mermaid
flowchart TB
  Parser["Parser facts and exact spans"] --> SourceAdmit{"Source identity admission"}
  SourceAdmit -->|valid| SourceRows["Valid source, symbol, and relation facts"]
  SourceAdmit -->|invalid| SourceReject["Typed source rejection detail<br/>file + span + parser + field + reason"]
  SourceRows --> Derive["Derive resolution keys"]
  Derive -->|valid| KeyRows["Valid resolution-key projection"]
  Derive -->|contract failure| KeyReject["Typed resolution-key rejection detail"]
  SourceRows --> Partial["Partial valid projection + bounded typed detail"]
  SourceReject --> Partial
  KeyRows --> Partial
  KeyReject --> Partial
  Partial --> Tx["One generation transaction"]
  Tx -->|all writes succeed| Current["Publish complete current generation"]
  Tx -->|fault or cancellation| Rollback["Rollback; previous generation remains current"]
```

The coarse `graph_coverage.reason` remains a stable compatibility category;
bounded identity detail is generation-owned in the existing publication
transaction and is read through structured coverage rows. Rejected identity
text is never persisted, and a fault or cancellation leaves both the detail
rows and valid graph rows at the previous complete generation.

## Built-in PHP parser and graph publication

PHP call matching uses case-insensitive names and proven namespace/type ownership, including known global callers and explicit `namespace\` references. Qualified names expand against the known caller namespace when namespace imports cannot alias them. A namespace-use symbol introduces alias uncertainty for an ordinary unrooted call when it occurs on an earlier line within the same named namespace declaration block, or no later in parser relation order on a same line whose import symbols and relations pair losslessly. A simple same-line import after the caller does not suppress that earlier call. Grouped or multi-clause same-line imports with unmatched symbol/relation counts remain conservative. An import in an earlier reopened block does not suppress a later block's proven local call. Tied line-only boundaries and omitted namespace declarations remain conservative. Include/require and type-owned trait-use facts do not introduce alias uncertainty, including when unrelated dynamic code makes coverage partial. Include relations retain bounded source syntax so the shared import kind cannot be mistaken for a namespace alias. Missing namespace-import symbols and unknown or legacy import contexts remain conservative. `self::`, fully qualified, and explicit namespace-relative calls retain their independent scope checks. Dynamic dispatch and unproven scopes remain unresolved. Namespace identities beyond the parser's identity bound, or malformed semicolon namespaces, omit dependent facts and report partial coverage instead of publishing global declarations. A declaration rejected by identity or symbol-count limits admits no descendant symbols or relations; admitted siblings remain available and coverage is partial.

A proven outer-scope `__halt_compiler();` directive ends PHP traversal; the remaining bytes are embedded data and publish no declarations or calls.

Anonymous function and arrow-function bodies have no supported stable owner, so their subtrees are omitted with partial coverage instead of attributing calls to an enclosing named function. Grouped imports bound the prefix and combined target before allocation; omitted targets mark coverage partial while admitted imports remain available. If no complete target fits, a bounded grammar-owned alias or terminal binding remains an Import symbol, preserving alias uncertainty without fabricating a target relation. Short-tag code whose first identifier starts with `xml` remains PHP; only the XML declaration prefix is excluded as a prolog.

Call-source ownership and target scope share one lookup that prefers a unique line-containing PHP callable over unrelated same-name types or imports, then falls back to a namespace owner. Unknown or ambiguous callers retain file ownership, including namespace/callable collisions on a callable boundary line where line-only facts cannot prove the owner. Semicolon namespace declarations still own their later top-level calls. Reopened blocks with the same namespace name share one logical namespace owner for top-level calls. Trait-owned `self::` targets remain unresolved because the consuming class can override the trait member and trait composition is not modeled.

Non-PHP source provenance records the parser that produced the graph, including fallback. PHP retains Tree-sitter source provenance when bounded or unsupported behavior makes its grammar-produced facts partial fallback evidence. If an erroneous PHP parse yields no facts and the generic extractor rescues declarations, both source and fact provenance record fallback.

Scoped calls match methods and ordinary calls match functions; a namespace and class sharing a name cannot substitute one callable kind for the other. Named PHP function and type declarations belong to their active namespace even inside a function or method. Their declaration identity does not imply that conditional runtime execution has already made them available.

```mermaid
flowchart LR
    php[.php bytes] --> registry[Language capability registry]
    registry --> grammar[Pinned built-in tree-sitter-php 0.24.2]
    grammar --> mapping[PHP node-to-symbol mapping]
    mapping --> exact[Admitted symbols, parents, spans, source/fact provenance]
    mapping --> relations[Conservative relations from admitted declarations]
    mapping --> dynamic[Typed partial coverage: dynamic or bounded facts]
    exact --> published_graph[(Existing graph publication)]
    relations --> published_graph
    dynamic --> published_graph
```

## Bounded document-reason publication

```mermaid
flowchart LR
  Total["Complete resolved + unresolved result"] --> Preflight["Global duplicate and target-compatibility preflight"]
  Preflight --> Chunks["Prepared chunks<br/>each <= GraphLimits::MAX_ROWS"]
  Chunks --> Tx["One savepoint / transaction<br/>one generation"]
  Tx -->|all chunks succeed| Commit["Commit and advertise generation current"]
  Tx -->|fault or cancellation| Rollback["Rollback every chunk<br/>previous generation remains current"]
```

## Canonical project-root identity

```mermaid
flowchart LR
  Input["Native path input"] --> Existing{"Existing addressed root?"}
  Existing -->|no| Missing["Typed missing-index/root result<br/>no mutation"]
  Existing -->|yes| Canon["Filesystem canonicalization"]
  Canon --> Identity["CanonicalProjectRoot<br/>native identity"]
  Identity --> Compare{"Bound database equivalent?"}
  Compare -->|unrelated| Wrong["Typed wrong-root result<br/>no mutation"]
  Compare -->|legacy equivalent| Repair["Atomic metadata reconciliation"]
  Compare -->|exact| Services["CLI / MCP / watcher / worktree / graph / telemetry"]
  Repair --> Services
  Identity --> Persist["Lossless versioned SQLite encoding"]
  Identity --> Display["Terminal UTF-8 display or typed unavailable"]
```

## Rust 1.98.0 toolchain upgrade and verification

Rust 1.93.1 is retained only as historical reproduction evidence. Each intended
stable upgrade is evaluated in its own issue and pull request; the repository
pins a numeric version only after the complete local and hosted gates pass.
Floating `stable` and workflow-local numeric pins are not release inputs.

```mermaid
flowchart LR
  History["Historical reproduction<br/>Rust 1.93.1"] -. evidence only .-> Decision["Issue/PR selects intended stable"]
  Official["Official stable release<br/>Rust 1.98.0"] --> Decision
  Decision --> Pin["rust-toolchain.toml<br/>exact 1.98.0<br/>sole numeric source"]
  Pin --> Preflight{"Expected = actual<br/>rustc / cargo / clippy / rustfmt?"}
  Preflight -->|no| Stop["Fail before expensive or mutating work"]
  Preflight -->|yes| Matrix["Linux + Windows + macOS x64 + macOS arm64<br/>features + parser pack + package + installer"]
  Matrix -->|pass| Artifacts["Reproducible v0.5 artifacts"]
  Matrix -->|fail| Keep["Do not accept a partial pin/release"]
```

## macOS optional-parser capability truth

```mermaid
flowchart LR
  Tuple["OS + architecture + features"] --> Authority{"One typed parser capability authority"}
  Authority -->|accepted Linux/Windows tuple| Contained["Verified pack + containment backend"]
  Contained --> Worker["Bounded worker<br/>limits + cancellation + cleanup"]
  Authority -->|macOS arm64 or unsupported| Unavailable["Typed optional-parser unavailable<br/>no pack mutation or worker start"]
  Unavailable --> BuiltIn["Built-in parser coverage remains usable"]
  Authority --> Report["Installer + runtime + CLI + MCP + tests<br/>same capability truth"]
```

## Native non-UTF-8 worktree identity

```mermaid
flowchart LR
  Native["Path / OsString<br/>root + Git common + Git admin"] --> Identity["Shared native identity from #481"]
  Identity --> Codec["Lossless versioned SQLite codec<br/>native uniqueness"]
  Identity --> Route["Alias routing + capacity + watcher + retirement"]
  Identity --> Process["Native filesystem and Git Command arguments"]
  Identity --> UTF8{"UTF-8 representable?"}
  UTF8 -->|yes| Display["Public path display"]
  UTF8 -->|no| Typed["Stable alias + typed display unavailable"]
```

## Clean macOS Apple Silicon installed lifecycle

```mermaid
sequenceDiagram
  participant Gate as macOS arm64 release gate
  participant Install as Existing installer
  participant CLI as Packaged CLI/runtime
  participant DB as New project SQLite DB
  participant MCP as Generated MCP host config
  participant OS as Worktree/watcher/filesystem
  Gate->>Gate: Isolate HOME, config, cache, project, PATH
  Gate->>Install: Install exact candidate artifact
  Install-->>Gate: Verify path, version, digest
  Gate->>CLI: init, scan, overview, files, summary, slice
  CLI->>DB: Create schema and publish one current generation
  Gate->>MCP: start session and verify project identity
  Gate->>OS: /var alias, worktree, watch, telemetry, symlink docs
  Gate->>CLI: verify built-in parser and typed optional-parser unavailability
  alt wrong root, fault, or cancellation
    CLI-->>Gate: typed failure with no implicit/partial state
  else success
    DB-->>Gate: same identity and complete generation
  end
  Gate->>Gate: Assert cleanup and no ambient-state dependency
```

## macOS all-features reachability

```mermaid
flowchart LR
  Cargo["Cargo target + features"] --> Capability["#483 canonical parser capability"]
  Capability -->|supported optional pack| Backend["Compile contained worker backend"]
  Capability -->|unsupported / macOS| Fallback["Compile typed unavailability + built-in fallback"]
  Backend --> Check["Rust 1.98.0 check + pedantic Clippy<br/>warnings denied"]
  Fallback --> Check
  Check --> Matrix["macOS x64/arm64 + supported Linux/Windows combinations"]
```

## CLI E2E contract ownership split

```mermaid
flowchart TB
    support[Shared test support owner: crates/projectatlas-cli/tests/support/mod.rs]
    lifecycle[Lifecycle and database contracts] --> support
    delivery[Installer and release contracts] --> support
    navigation[CLI, MCP, graph, document, language contracts] --> support
    worktrees[Worktree, watcher, freshness, federation contracts] --> support
    maintenance[Purpose, lint, telemetry, TUI contracts] --> support
    ci[CI and release exact selectors] --> lifecycle
    ci --> delivery
    ci --> navigation
    ci --> worktrees
    ci --> maintenance
```

## Codex MCP owner fixture readiness

Accepted-owner teardown uses native exact stop. Readiness failure retains the existing stop request, bounded owner observation and exact child recovery; the fixture finalizer retires its child before a confirmed owner exit. Deliberate helper-fault tests retain the primary, fallback and final-native chain and its original error after recovery.

```mermaid
flowchart TB
    suite[Parallel Windows E2E] --> owner[Spawn compiled Codex owner]
    owner --> child[Start obsolete MCP child]
    child --> publish[Atomically publish PID, start time, and path]
    owner --> poll{Publication and identity readiness within one named 30 s deadline}
    publish --> poll
    poll -->|published before same deadline| validate{Native exact capture valid before same deadline?}
    validate -->|yes| installer[Run existing installer handoff assertions]
    installer --> cleanup[Native exact child stop within existing cleanup deadline]
    cleanup --> reap[Kill and reap owned parent, preserving prior errors]
    reap -->|all cleanup complete| done[Owned cleanup complete]
    reap -->|any cleanup failure| diagnostic[Fail closed with cleanup diagnostic]
    poll -->|not ready| pause[Wait 25 ms]
    pause --> poll
    poll -->|exit or deadline| fail[Existing bounded owner and exact-child failure recovery]
    validate -->|no| fail
    fail --> refused[Return typed readiness failure after owned cleanup]
    fault[Deliberate helper-failure fixture] --> helper[Bounded exact-identity stop helper]
    helper -->|child stopped| reap
    helper -->|stalls or fails, retain original error| fallback[One bounded exact-identity cleanup fallback]
    fallback -->|child stopped or already gone| reap
    fallback -->|fallback stalls or fails| final[One bounded helper-free native exact-identity stop]
    final -->|stopped, absent, or cleanup failure| reap
```

## Production module ownership decision

```mermaid
flowchart LR
    callers[CLI, MCP, tests, services] --> map[Call, state, data, error, transaction map]
    map --> decision{Independent durable owner proven?}
    decision -->|no| retain[Retain current module with evidence]
    decision -->|yes| move[Move cohesive responsibility]
    move --> facade[Preserve owning public re-export]
    facade --> tests[Compatibility, SQLite, fault, concurrency, E2E proof]
    db[(One schema and transaction authority)] --> move
```

### Durable ownership map

This map follows the current callers, state, and publication boundaries. It is a responsibility decision, not a line-count partition, and it preserves the seven-crate workspace. Dependency direction remains CLI adapter -> runtime/service -> database/core; database internals stay private while the database root retains the compatibility re-exports used by callers.

| Owner | Callers, state, and data | SQLite, concurrency, cancellation, and errors | Tests and hot path | Decision and rejected splits |
| --- | --- | --- | --- | --- |
| `crates/projectatlas-cli/src/mcp.rs` | `main.rs::run` starts `run_mcp_server`; RMCP invokes `ProjectAtlasMcpServer` through its tool router. The module owns MCP parameter/response schemas, route dispatch, selected-project state, usage lifecycle, source observations, and server lifecycle. | It opens the root-bound `AtlasStore` and delegates SQL/publication to the database crate. `Arc<RwLock<_>>` protects selected project/task state, `Arc<Mutex<_>>` protects bounded telemetry, and the background envelope bounds aggregate work. The request cancellation bridge propagates cancellation and joins its monitor on drop. Runtime, service, and database errors are converted at the RMCP boundary without changing their typed meaning. | `mcp.rs::tests` and CLI/MCP route smoke exercise the adapter. The hot path is request decode/validation, bounded runtime/service/database read, and response serialization; task status/cancel uses the same session state. | Retain the protocol adapter and all route state here. The only accepted move is private `mcp/task_registry.rs`: its bounded session-local records have one lifecycle, no database or wire ownership, and no independent external caller. Splitting DTOs, routes, telemetry, root selection, or cancellation would sever shared request state and add a facade without a durable owner. |
| `crates/projectatlas-cli/src/runtime.rs` | `main.rs` and `mcp.rs` call the shared runtime. It owns `ScanRuntimePlan`, init/scan/watch orchestration, freshness/read status, symbol-build options/reports, settings/lint/telemetry orchestration, and the stage transitions shared by CLI and MCP. | It does not own SQL or commit publication: it passes `IndexWorkControl` through bounded filesystem/parser/service stages and asks `AtlasStore` to begin/complete caller-owned transactions. `CliError` preserves filesystem, database, service, cancellation, and resource failures. | Runtime tests plus submodule tests cover the shared path. Scan/watch freshness, staging, and symbol projection are the hot paths. | Retain the orchestration module and its existing private submodules. `graph_projection.rs` remains coupled to runtime stages and graph publication; `module_resolution.rs` remains a bounded compiler-config helper consumed by that projection; feature-gated `optional_parser_runtime.rs` remains coupled to parser work types and resource admission; `source_observation.rs` remains the runtime freshness registry and its `pub(crate)` re-export. Splitting by phase, report, or feature would duplicate cancellation, bounds, and publication state. |
| `crates/projectatlas-db/src/lib.rs` | CLI runtime/MCP, service, and snapshot callers use the `AtlasStore` façade. It owns the SQLite connection, read-snapshot state, database path/location, validated native project binding, direct-library telemetry instances, and compatibility re-exports. | `schema.rs` owns schema/migrations and `lib.rs` owns the store/guard lifetimes: immediate publication and purpose transactions, read snapshots, binding validation, commit/rollback, and ancillary telemetry connections. SQLite read/write serialization and short lock scopes remain here; `DbError` propagates storage, binding, corruption, and rollback failures. | `projectatlas-db` unit/integration tests cover these guards and public methods; every indexed read/publication is a hot path. | Retain `AtlasStore`, `IndexPublicationGuard`, `PurposeMutationTransaction`, and the public re-export façade. No submodule split is accepted: `content_classification.rs` (classification rows), `derived_snapshot.rs` (portable snapshots), `diagnostics.rs` (bounded reports), `hydration.rs` (backup hydration), `project_identity.rs` (root binding), `repository_graph.rs` (graph SQL), `schema.rs` (schema authority), `sqlite_profile.rs` (connection profile), `telemetry.rs` (usage persistence), and `worktree_registry.rs` (registry persistence) each remain behind the existing façade because their APIs borrow its connection/guards or share its binding and transaction invariants. |
| `crates/projectatlas-db/src/repository_graph.rs` | `AtlasStore` methods are called by runtime, service, snapshot, and navigation paths. The module owns normalized graph entities, relations, occurrences, coverage, resolution-key rows, graph staging, bounded hydration/read pages, and graph-specific row reconstruction. Its public graph types remain re-exported by `projectatlas-db/src/lib.rs`. | It owns graph SQL, prepared statements, graph read budgets, and staging helpers, while `AtlasStore` owns the live connection and outer commit/rollback guard. `IndexWorkControl` is checked during bounded reads and staging; failures return typed `DbError`/graph-contract errors and never advertise partial rows. | Repository-graph tests and database/service integration tests cover publication/navigation; graph staging, relation hydration, and bounded navigation are hot paths. | Retain one graph owner. Moving navigation, staging, row decoding, or query families would split shared keys/limits/schema and `AtlasStore` lifetimes, duplicate SQL authority, and obscure transaction/cancellation/error behavior. The existing `repository_graph.rs` boundary is the smallest durable owner. |

No schema, index, query, transaction, migration, or database-authority change is part of this amendment. The existing `schema.rs` and `AtlasStore` boundaries remain authoritative; the map documents why the private task registry is the only accepted move and why all other proposed splits are no-change decisions.

## Benchmark artifact retention boundary

```mermaid
flowchart LR
    run[Benchmark run] --> classify{Compact durable evidence?}
    classify -->|yes| source[Sanitized summary or bounded result in source]
    classify -->|large raw trace| local[Ignored local output]
    classify -->|release evidence| release[Release or external artifact]
    gate[Deterministic tracked-file policy] --> source
    gate --> reject[Reject accidental oversized raw source artifact]
```

## Repeatable real-task agent evaluation

```mermaid
flowchart LR
    prereg[Versioned preregistration] --> baseline[Baseline arm]
    prereg --> atlas[ProjectAtlas arm]
    baseline --> retain[Retain success, failure, timeout, uncertainty]
    atlas --> retain
    retain --> sanitize[Redact private paths/content and bound artifacts]
    sanitize --> metrics[Success, time, wrong-file reads, context, tool bytes]
    metrics --> report[Compact observed comparison; modeled claims remain separate]
```

## atlas shim lifecycle and command compatibility

Forwarder ownership comes from the exact generated body, provenance, and private capability state, so retirement remains possible when its target is missing or cannot execute. New publication verifies the destination runtime separately. Lifecycle locking is still mandatory: macOS can use another discoverable verified ProjectAtlas runtime as its native lock helper; if none is available, uninstall preserves the owned artifacts and asks the user to restore a runtime and retry.

A failed final runtime check reports unsuccessful installation while retaining the complete authenticated forwarder pair for repair or uninstall. Windows compares runtime identity independently of letter case, then preserves the authenticated record's spelling for exact ownership-content checks.

```mermaid
flowchart TB
  installer[Installer] --> identity[Canonical verified runtime identity]
  identity --> locks[Discover destination plus effective candidate; acquire at most two canonical locks ascending under one deadline; reclassify while held; release reverse]
  locks --> collision{Existing atlas command?}
  collision -->|unmanaged| reject[Typed collision; no overwrite]
  collision -->|owned current| stage[Stage shim and provenance]
  collision -->|owned prior target| stage
  collision -->|absent| stage
  stage --> state[Publish private capability state]
  state --> provenance{Publish provenance no-clobber succeeds?}
  provenance -->|no| state_cleanup[Quarantine and verify newly owned state]
  state_cleanup -->|retired| reject_publication[Fail; preserve foreign provenance and unrelated bytes]
  state_cleanup -->|retirement fails| retained[Retain exact state; report cleanup failure]
  retained --> refuse[Later install refuses unretired orphan state]
  refuse --> recover[Proven-owned retirement enables retry]
  provenance -->|yes| forwarder{Publish shim no-clobber succeeds?}
  forwarder -->|no| pair_cleanup[Retire only newly owned provenance and state]
  pair_cleanup -->|retired| reject_publication
  pair_cleanup -->|state retirement fails| retained
  forwarder -->|yes| shim[Publish verified managed shim]
  shim --> migrate[Quarantine and verify prior owned pair before identity-safe retirement]
  migrate --> discover[PATH discovery; preserve concurrent foreign replacements]
  discover --> aliases[Complete argv forwarded unchanged]
  aliases --> canonical[Canonical handlers including health report]
  aliases --> resolve[atlas health resolve]
  aliases --> legacy[atlas health-check remains compatible]
  shim --> uninstall[Managed uninstall/repair]
  uninstall --> clean[Remove only managed pair and private state]
```

## v0.5.0 RC2 candidate, readback, remediation, and stable promotion

```mermaid
stateDiagram-v2
  [*] --> RC1Audit: published RC1 audit confirms an owning defect
  RC1Audit --> Remediation: reopen #492 and its six owning child issues
  Remediation --> PublishedIssueReadback: every owner is accepted on exact main
  PublishedIssueReadback --> PublicationRepair: mapped task, document, heading, or Mermaid is missing or stale
  PublicationRepair --> PublishedIssueReadback: planning PR publishes corrected evidence
  PublishedIssueReadback --> ExactRevision: publication admission and every required review pass
  ExactRevision --> SurfaceInventory: freeze complete CLI and MCP inventory
  SurfaceInventory --> CandidateBuild: package exact main revision
  CandidateBuild --> InstalledProof: safely execute every supported installed route
  InstalledProof --> UpdateProof: update exercised v0.4.5 installation and database
  UpdateProof --> RC2: state, migration, failure, retry, and rollback hard gate passes
  UpdateProof --> Remediation: update or migration blocker
  RC2 --> HostedReadback: independently verify tag, assets, runtime, hook, parser pack, and Latest
  HostedReadback --> Remediation: confirmed blocker
  Remediation --> PublishedIssueReadback: return defect to owning child issue and restart proof
  HostedReadback --> RCCloseout: all RC2 children closed and state synchronized
  RCCloseout --> [*]: close 492 last with v0.4.5 Latest
```

The RC1 audit reopened #492 only for confirmed #604–#609 remediation. RC2 acceptance closes #492 after every accepted child. Stable promotion remains unstarted in [#602](https://github.com/styler-ai/ProjectAtlas/issues/602); it requires separate authorization and repeated proof before Latest or downstream pins change.

## Installed release acceptance

The packaged contract runner owns complete route execution and real predecessor
upgrade proof. Artifact checks precede installation; read-only snapshots distinguish
authored authority from derived freshness. Every supported platform must pass.

Pinned Claude Code and OpenCode readers use generated MCP configurations bound to
the checksum-verified installed candidate. The test inventory must contain exactly
one reader contract. Both hosts must return the source marker from each isolated
project through an actual MCP tool call. Missing hosts, exact test discovery,
installed-runtime binding, or source evidence fail the publication gate.

An exercised v0.4.5 Unix database has no native root identity. Ordinary opens and
initialization refuse its ambiguous legacy path display. After verifying the
candidate archive and retaining a compatible database backup, the operator uses
the candidate executable to run `root set <project-root> --transition adopt-legacy`,
then retries installation. MCP exposes the same explicit `adopt_legacy` transition
on `atlas_root_set`. Adoption requires an intact schema-19 database at that root's
conventional project-local path and revalidates its identity inside the migration
transaction and after commit. It preserves authored state and publishes the native
root atomically; a pre-commit failure rolls back. A committed-location error means
the transaction committed on an opened database whose location could not be
verified afterward: stop before configuration publication or installer retry and
preserve both database locations with their WAL/SHM sidecars for inspection.
Current databases use the existing bind/repair operations. Installers and ordinary
operations never select adoption implicitly.

```mermaid
flowchart TD
  Published[Published v0.4.5 archive and checksum] --> Old[Install and exercise released predecessor]
  Old --> State[Capture authored state and valid predecessor backup]
  Candidate[Exact candidate archive and checksum] --> Refusal[Inject invalid candidate admission]
  State --> Refusal
  Refusal --> Preserve[Verify prior runtime, configs, and state unchanged]
  Preserve --> Legacy{Legacy Unix root identity?}
  Legacy -->|no| Retry[Retry verified candidate update on same project]
  Legacy -->|yes| Adopt[Operator explicitly adopts root with verified candidate]
  Adopt -->|commit and location verified| Retry
  Adopt -->|pre-commit failure| Rollback[Preserve predecessor schema and authored state; repair and retry]
  Adopt -->|committed location changed| PreserveBoth[Stop; preserve both databases and WAL/SHM; inspect]
  Rollback --> Adopt
  Retry --> Continuity[Verify identity, authority, generation, and source continuity]
  Continuity --> Routes[Execute complete CLI routes and live MCP tool cases]
  Routes --> Recovery[Verify compatible recovery and incompatible rollback refusal]
  Recovery --> Readers[Claude Code and OpenCode read through installed candidate MCP]
  Readers --> Gate[All native tuples pass before publication]
```
