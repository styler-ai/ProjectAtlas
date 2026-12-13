# ProjectAtlas v0.6 Agent Surface Architecture

These views own the intended post-v0.5 CLI/MCP decision and compatibility boundary for #310, the project-authored Memory Atlas boundary for #314, verified native-runtime npm distribution for #388, and the feature-free installed-product acceptance boundary for #493. The release graph in `openspec/issue-map.json` makes #310, #314, and #388 direct children of #493, orders #314 after #310, and leaves #493 to close last.

## Evidence-led route decision

Freeze one installed stable v0.5 release before comparison. Give the three routes the same worktrees, task prompts, starting index state, timeouts, and success criteria. Keep failed runs and record the cost of starting the CLI or MCP session.

```mermaid
flowchart TB
    baseline[Installed stable v0.5 baseline]
    tasks[Same tasks and starting state]
    cli[CLI-first task runs]
    mcp[MCP-first task runs]
    mixed[Mixed-route task runs]
    metrics[Success, freshness, context, calls, latency, recovery]
    classify[Classify every public route]
    decision{Measured benefit with compatibility?}
    surface[Versioned v0.6 changes]
    nochange[Retain existing routes]

    baseline --> tasks
    tasks --> cli --> metrics
    tasks --> mcp --> metrics
    tasks --> mixed --> metrics
    metrics --> classify --> decision
    decision -->|yes| surface
    decision -->|no| nochange
```

## Accepted CLI and MCP ownership

The concise CLI is the normal one-shot shell route. MCP supports clients without shell access and capabilities that benefit from a typed session. Each request binds its project or registered worktree before work begins. Retaining task status and cancellation requires an installed producer with observable progress, cancellation, and cleanup.

```mermaid
flowchart TB
    agent[User or agent]
    cli[atlas CLI]
    mcp[MCP atlas tools]
    root[Bind exact project or worktree]
    services[Shared repository services]
    tasks[Task progress and cancellation]

    agent -->|ordinary completed shell operation| cli
    agent -->|no shell, typed session, persistent routing| mcp
    cli --> root
    mcp --> root
    root --> services
    services -->|MCP task admitted for this root| tasks
```

## Versioned compatibility migration

Runtime, CLI, MCP inventory, plugin skill, generated hosts, fixtures, and documentation move as one contract. Rollback restores a complete previous pair instead of mixing generations.

```mermaid
stateDiagram-v2
    [*] --> V05: Installed stable v0.5 contract
    V05 --> Frozen: Baseline and task outcomes captured
    Frozen --> Ratified: Every public route dispositioned
    Ratified --> Candidate: Runtime, skill, hosts, fixtures updated
    Candidate --> V06: Installed E2E and migration proof pass
    Candidate --> Rework: Drift or task regression
    Rework --> Ratified: Correct owning boundary
    V06 --> Rollback: Compatibility rollback requested
    Rollback --> V05: Restore complete compatible release
    V06 --> [*]
```

## Memory Atlas authored-state ownership

Each checkout uses its one existing SQLite database for project context, local assignments, checkpoints and published handoffs. `projectatlas-db` owns bounded queries and transactions. Concurrent agents in the same checkout use separate checkpoint stamps and compare the active assignment revision in the same writer. Source and graph generations advance independently from Memory Atlas changes.

```mermaid
flowchart TB
    files[Project files and filesystem] --> scan[Scan and graph publication]
    scan --> derived[(Derived source and graph state)]
    parent[Parent agent or operator] -->|sets assignment and completion criteria| write[CLI and MCP write adapters]
    agent[Assigned agent or subagent] -->|updates its checkpoint| write
    author[Reviewed shared reflection batch] --> write
    write --> db[projectatlas-db writes and retention in one SQLite database per exact worktree]
    service[projectatlas-service authorization and recovery] --> db
    db --> memory[(Shared orientation and published handoffs)]
    db --> checkpoint[(Worktree assignments and agent checkpoints)]
    db --> context[Database sequence and per-scope write revisions]
    scan --> structural[Independent structural generation]
    core[projectatlas-core closed records, keys, references, and errors] --> service
    core --> db
    cli[CLI] --> service
    mcp[MCP atlas_memory] --> service
    brief[Optional session-brief recovery] --> service
    settings[Content-free settings status] --> db
    derived -. portable selectors .-> memory
```

Recovery joins the project goal, product and technical context, patterns and governing links to the requested worktree assignment and checkpoint. The packaged skill directs read-only recovery, explicit reflection, and purpose maintenance when responsibility changes. A sibling worktree can supply a read-only summary explicitly published from its own database, with its worktree, assignment ID, and revision. The Architecture Steering Center can show this summary in the agent inspector. An architecture highlight requires separate activity evidence tied to the current source and assignment. [Architecture Steering Center #767](https://github.com/styler-ai/ProjectAtlas/issues/767)

When reviewed context is empty, the service uses the same read snapshot for bounded, exact guide lookups on a verified generation. The CLI, MCP memory tool and optional brief expose those paths as discovery candidates alongside a scoped task or overview route. The host still determines which instructions apply. Neither discovery nor recovery writes to the authored store.

## Conditional reflection, transaction, and recovery state

```mermaid
stateDiagram-v2
    [*] --> Read: read bounded rows and scope revision
    Read --> Validate: submit a complete batch for one scope
    Validate --> Reject: wrong root, stale scope or assignment, terminal assignment, invalid, busy, or exhausted
    Validate --> Noop: exact state already present
    Validate --> Reconcile: validate keys, bytes, rows, and eligible cleanup
    Reconcile --> Pressure: protected state cannot fit
    Reconcile --> Commit: all writes and cleanup fit
    Commit --> Advanced: advance the database sequence and changed scope revisions together
    Reject --> Unchanged: rows and revision unchanged
    Noop --> Unchanged
    Pressure --> Unchanged
    Advanced --> Recovery: bounded read-only recovery
    Unchanged --> Recovery
    Recovery --> Funnel: purpose then graph then summary then exact slice
    Recovery --> [*]
    Funnel --> [*]
```

Recovery never initializes, scans, refreshes, changes roots, bypasses freshness, or mutates authored state.

## Host trust and skill-resolution boundary

```mermaid
sequenceDiagram
    participant Event as Verified host lifecycle event
    participant Manual as Manual session-brief fallback
    participant Atlas as ProjectAtlas recovery
    participant Registry as Trusted host skill registry
    participant Skill as Current complete SKILL.md
    participant Agent as Agent instruction stack
    alt documented, trusted, enabled event
        Event-->>Agent: verified readiness and skill reminder
        Agent->>Atlas: bounded read-only recovery request
    else unavailable, untrusted, or undocumented
        Manual->>Atlas: explicit bounded recovery request
    end
    Atlas-->>Registry: logical required and recommended skill routes
    Registry->>Skill: resolve trusted current artifact
    Skill-->>Agent: load complete instructions before use
    Atlas-->>Agent: reviewed project data below system, developer, user, repository, and skill authority
    alt timeout, missing route, stale route, or failure
        Atlas-->>Agent: typed bounded fallback with manual next action
    end
```

The integration does not read or write host-private registries, caches, credentials, transcripts, personal memories, goals, or hidden state.

## v0.6.0 holistic release acceptance

Required language navigation from #563 is part of the installed regression and source-evidence proof below. The complete indexing-performance work in #708 belongs to 0.5.1 under #715; 0.6.0 consumes that accepted baseline and checks compatibility. Language acceptance includes ABAP, COBOL, Fortran, Ruby, SQL, the major-language audit, and the legacy-to-Rust planning example.

```mermaid
stateDiagram-v2
    [*] --> Hierarchy: all accepted children, including #310, #314, and #388, closed and reviewed
    Hierarchy --> Candidate: freeze revision and build exact artifacts
    Candidate --> Inventory: install and reconcile complete CLI, nested command, and MCP inventory
    Inventory --> Regression: execute every supported route, including unchanged routes
    Regression --> NpmProof: every supported tuple: verified npm install, scripts-disabled materialization, native forwarding
    NpmProof --> HostProof: packaged host, process, root, freshness, format, error, cancellation, source-evidence E2E
    HostProof --> Readback: publish RC and verify tag, assets, checksums, runtime, plugin, MCP, hosts, Latest protection
    Readback --> NpmReadback: verify npm registry version, provenance, and native-asset mapping
    NpmReadback --> Defect: confirmed blocker
    Readback --> Defect: confirmed blocker
    Defect --> Owner: return defect to owning child issue
    Owner --> Hierarchy: land accepted fix and restart complete proof
    NpmReadback --> Stable: accepted candidate, no blocker, explicit promotion authorization
    Stable --> FinalReadback: repeat installed and hosted stable proof, including npm registry version, provenance, and native-asset mapping
    FinalReadback --> Close: verified identities, Latest, hierarchy and milestone complete, close #493 last
    Close --> [*]
```
