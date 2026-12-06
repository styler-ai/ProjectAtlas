## ADDED Requirements

### Requirement: Memory Atlas stores typed project-owned orientation
ProjectAtlas SHALL persist reviewed project goal, scope, architecture, system pattern, technical context, decision, workflow, skill route, plugin route, and checkpoint records in the selected project's SQLite database using closed kinds, canonical stable keys, bounded fields, attribution, reviewed/current lifecycle state, and typed portable references. It SHALL NOT ingest host memory, transcripts, arbitrary source files, or network content implicitly.

#### Scenario: Store a project architecture fact
- **WHEN** an agent writes a valid architecture record against the selected project and current shared-context revision
- **THEN** ProjectAtlas stores one complete typed row and returns its stable identity, revision, size, and lifecycle state

#### Scenario: Reject an unknown or oversized record
- **WHEN** a caller supplies an unknown kind, noncanonical key, ambiguous operation, invalid selector, or oversized field
- **THEN** ProjectAtlas rejects the complete batch before cleanup or persistence and does not log the rejected content

#### Scenario: Skill route contains host-local or executable content
- **WHEN** a route contains a copied skill body, installation command, executable path, machine-local path, unknown scope, or invalid ordering metadata
- **THEN** ProjectAtlas rejects the complete batch and preserves the prior revision and rows

#### Scenario: An agent stores a valid skill route
- **WHEN** an agent writes a skill route against its current revision
- **THEN** the route uses project-goal or active-issue scope, required or recommended priority, deterministic read order, applicability rationale, logical host-resolvable selector, and resolution state

### Requirement: Stable facts replace instead of accumulating history
Memory Atlas SHALL replace records by `(kind, stable_key)` in one write scope, remove named obsolete records and apply explicit supersession without appending unbounded history. A batch SHALL compare its target scope revision. A changed transaction SHALL advance the database sequence once and stamp each changed scope with it. Reads, no-ops, failures and stale writes SHALL preserve revisions and rows.

#### Scenario: Update the current project goal
- **WHEN** an agent replaces the existing `project_goal` record with the same stable key
- **THEN** the row count does not grow solely because the fact changed and one new shared-context revision becomes visible

#### Scenario: Concurrent writes to the same scope are conditional
- **WHEN** two updates target the same scope from the same observed revision and one commits first
- **THEN** the second receives a typed stale-revision conflict without mutating state

#### Scenario: Two agents write separate checkpoints in one worktree
- **WHEN** their own checkpoint revisions and assignments are current and both updates fit available budgets
- **THEN** both may commit through SQLite's serialized writes, even when the first commit advances the database sequence

#### Scenario: Independent agent processes share a worktree database
- **WHEN** separate SQLite connections race two eligible updates from different current checkpoint lanes and a reader holds a read snapshot
- **THEN** the writers may both commit under the existing single-writer transactions and only the changed scope stamps advance
- **AND** the reader sees one coherent prior or current state, same-scope races refuse stale revisions, and busy or failed operations leave no partial writes

#### Scenario: Reflection batch retires obsolete context
- **WHEN** one shared-context batch replaces current facts and removes or supersedes obsolete stable identities
- **THEN** all requested changes and deterministic cleanup commit atomically under one revision

#### Scenario: Active issue transition replaces its routes
- **WHEN** a shared-context reflection batch replaces issue orientation and names its obsolete issue-scoped routes
- **THEN** those issue routes retire atomically while unrelated project-goal routes remain unchanged

### Requirement: Every successful write remains within hard budgets
ProjectAtlas SHALL enforce configured per-record, retained-byte, row, checkpoint and recovery limits below compiled ceilings. Each changed batch and explicit compaction SHALL reconcile capacity in one transaction. Automatic cleanup SHALL reclaim only expired volatile records, eligible history, and terminal assignment packets. Current durable records require explicit removal or supersession.

#### Scenario: Expired checkpoints recover space
- **WHEN** a valid update would exceed a budget and expired or superseded checkpoints provide sufficient space
- **THEN** ProjectAtlas removes those volatile rows in deterministic order and commits the update within the same transaction

#### Scenario: Protected facts exceed the budget
- **WHEN** no permitted lifecycle cleanup can make the proposed state fit
- **THEN** ProjectAtlas rolls back the update and cleanup and returns a content-free pressure report naming stable identities, sizes, and required agent action

#### Scenario: Repeated checkpoints reach a steady state
- **WHEN** an agent repeatedly replaces the same initiative checkpoint and retires obsolete state at meaningful boundaries
- **THEN** retained bytes and rows remain bounded and do not grow with session count

#### Scenario: Durable record supplies an expiry
- **WHEN** a caller assigns expiry to a project goal, scope, architecture, decision, pattern, technical context, workflow, skill route, or plugin route
- **THEN** ProjectAtlas rejects the complete batch and preserves the prior revision and rows

#### Scenario: An update exceeds capacity while durable current records exist
- **WHEN** expiration or automatic cleanup considers current goals, scope, architecture, decisions, patterns, workflows, or active skill and plugin routes
- **THEN** none is eligible for expiry or automatic deletion and the write fails if the remaining eligible cleanup cannot make it fit

#### Scenario: Many short-lived agents finish their assignments
- **WHEN** the workspace repeatedly admits and completes or cancels short-lived lanes beyond the retained capacity
- **THEN** expired terminal packets and their archived checkpoints are reclaimed, and pressure may reclaim the oldest eligible terminal history earlier
- **AND** active assignments and current checkpoints remain recoverable, stale revisions still fail, and a new admission uses a fresh lifecycle selector

#### Scenario: An old assignment admission is replayed after its history was reclaimed
- **WHEN** a caller resubmits the old selector with an initial scope revision
- **THEN** admission rejects it because the selector's creation sequence cannot match the next worktree sequence
- **AND** established assignments continue to use independent scope revisions without requiring the worktree sequence to remain current

#### Scenario: An operator trims outdated eligible context
- **WHEN** the operator previews cleanup and then applies it with the unexpired preview token
- **THEN** preview discloses only scope identifiers and retained or reclaimable bytes and rows without writing
- **AND** apply uses the same selected worktree, observed sequence, evaluation instant, and limits and commits once, or returns a typed stale plan without changing the database

#### Scenario: Eligible reclamation cannot restore capacity
- **WHEN** preview shows that current protected records would still exceed configured capacity after eligible cleanup
- **THEN** apply refuses without deleting rows and directs the caller to inspect the remaining pressure

### Requirement: Memory Atlas is authored state with isolated revisions
Memory Atlas rows SHALL be classified as authored state preserved across full scan, incremental graph publication, watch refresh, derived cleanup, supported repair, migration, backup/restore, and rollback. The database sequence SHALL be independent from structural generation, and cursors containing both SHALL validate them independently.

#### Scenario: Source graph publishes a new generation
- **WHEN** a successful source refresh advances structural generation
- **THEN** Memory Atlas rows, sequence and scope revisions remain byte-for-byte unchanged

#### Scenario: Memory changes without source changes
- **WHEN** a Memory Atlas update commits
- **THEN** the database sequence and changed scope revision advance while structural generation remains unchanged

#### Scenario: Supported old database upgrades
- **WHEN** a copied supported database is opened by the new runtime
- **THEN** migration creates complete constrained Memory Atlas state atomically and older runtimes reject the newer schema instead of downgrading it

### Requirement: Hot Memory Atlas queries are bounded and plan-protected
The storage owner SHALL identify recovery, list, update, retained-size, and cleanup hot queries, bind caller values through prepared or cached statements, batch writes in the caller's conditional transaction, and justify indexes by those query shapes. Recovery and list queries SHALL apply kind, key, lifecycle, task, ordering, and row bounds in SQLite. Representative tests SHALL assert result bounds and stable `EXPLAIN QUERY PLAN` invariants.

#### Scenario: Bounded recovery reads a large retained atlas
- **WHEN** recovery requests a small ordered projection from representative retained state
- **THEN** SQLite applies the required filters, deterministic order, and row bound before materialization, and the owning plan assertion uses the intended index without a full-table scan

#### Scenario: Conditional update reconciles bytes and cleanup
- **WHEN** one valid revision-conditional batch replaces rows and deterministic cleanup is required
- **THEN** prepared statements perform validation-owned writes, byte accounting, eligible cleanup, and the single revision advance inside one transaction without per-row autocommit or unbounded query fan-out

#### Scenario: A schema change degrades a hot query plan
- **WHEN** migration or index changes make a representative recovery, list, retained-size, or cleanup query lose its bounded access path
- **THEN** the query-plan regression test fails before release even if functional row assertions still pass

### Requirement: Memory Atlas operations are offline and root-bound
Every Memory Atlas read and write SHALL use the same canonical and physical selected-root plus per-call `project_path` isolation as other ProjectAtlas tools. Missing, incompatible, wrong-root or busy databases SHALL fail explicitly without initialization, scanning, migration, root switching, private host access or network access. A compatible exact database with stale source SHALL return available authored memory, with affected structural references labelled as needing refresh.

#### Scenario: Shared MCP server addresses two projects
- **WHEN** concurrent calls include two explicit project paths
- **THEN** each Memory Atlas operation remains bound to its verified project and neither changes the process default

#### Scenario: Wrong-root database is addressed
- **WHEN** the selected root does not match the database identity
- **THEN** ProjectAtlas returns a typed root error before disclosing or mutating any Memory Atlas content

#### Scenario: Project has no index
- **WHEN** a Memory Atlas read targets a project without an existing compatible index
- **THEN** ProjectAtlas reports the missing index and creates no `.projectatlas` state

### Requirement: Diagnostics exclude Memory Atlas content by default
ProjectAtlas SHALL accept only explicit bounded caller content and SHALL exclude Memory Atlas content from ordinary settings, logs, errors, telemetry, benchmarks, scan output, and non-requesting tool responses. Settings and status MAY expose capability, counts, sizes, pressure, revision, and compatibility without record text.

#### Scenario: Secret sentinel is stored explicitly
- **WHEN** a test record contains a sentinel string
- **THEN** unrelated commands, logs, errors, settings, telemetry, and benchmark output do not disclose the sentinel

#### Scenario: Status approaches pressure threshold
- **WHEN** retained state crosses the configured warning threshold
- **THEN** settings and Memory Atlas status report pressure and the next safe maintenance action without returning record content

### Requirement: Stored context is data rather than executable authority
Memory Atlas records SHALL remain reviewed project data below system, developer, user, repository-instruction, and current skill authority. Portable references SHALL reject machine-specific absolute paths, executable commands, automatic-install directives, SQL identifiers, or filesystem roots, and no stored field SHALL be interpolated into those execution boundaries.

#### Scenario: Route attempts to install or execute a capability
- **WHEN** a skill or plugin route contains a command, automatic-install directive, or machine-local executable path
- **THEN** ProjectAtlas rejects the complete batch without echoing the rejected content

### Requirement: Agent checkpoints belong to an admitted assignment and worktree

ProjectAtlas SHALL store an agent-authored checkpoint and its parent- or operator-authored assignment in the same selected worktree database. A checkpoint binds to an agent instance, assignment revision, and validated worktree identity. Checkpoint edits SHALL compare the exact active assignment revision and that checkpoint's scope revision inside the same conditional batch. Active checkpoints SHALL be protected from automatic eviction.

#### Scenario: An agent checkpoints within its scope
- **WHEN** a caller updates an admitted checkpoint against the current checkpoint and assignment revisions
- **THEN** the update replaces that agent's current checkpoint without changing the parent assignment or any sibling checkpoint

#### Scenario: An agent requests a change to the assigned scope
- **WHEN** a caller records a scope-change proposal with self-declared attribution
- **THEN** the proposal grants no host identity, assignment ownership, or execution authority, and an assignment change requires the typed administrative operation within the trusted local operator boundary

#### Scenario: An agent or checkout is replaced
- **WHEN** an agent name, branch, worktree alias or directory is reused by a different lifecycle identity
- **THEN** the new instance does not inherit the previous assignment or checkpoint without an explicit handoff

#### Scenario: Parent changes the assignment during work
- **WHEN** an agent receives a new assignment revision from its parent
- **THEN** a write using the older revision is refused with recovery guidance, and earlier checkpoints and shared handoffs cease to be current
- **AND** an eligible earlier checkpoint may remain as bounded history with an explicit unavailable state after cleanup

#### Scenario: An agent checkpoints after completion or cancellation
- **WHEN** a caller uses the latest revision of a completed or cancelled assignment
- **THEN** the conditional update verifies lifecycle state inside the transaction and refuses the checkpoint without changing retained rows or revision

#### Scenario: A host adapter claims verified actor ownership
- **WHEN** its caller claims another agent's or parent's identity in the request payload
- **THEN** the adapter uses the independently bound host actor and refuses an unauthorized operation before a database write

#### Scenario: An existing worktree seeds a new one
- **WHEN** an existing checkout provides reusable state through registered-worktree hydration
- **THEN** the destination contains no copied active assignment or agent checkpoint and has its own database sequence and scope revisions
