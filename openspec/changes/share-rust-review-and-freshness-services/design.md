# Share Rust services and coordinate architecture reviews, live updates and token reporting across ProjectAtlas and AtlasArchitect

## Goals / Non-Goals

Rust services SHALL coordinate evidence, assessments, accepted intent and usage independently across ProjectAtlas and AtlasArchitect.

No separate AtlasArchitect backend, parallel index or task store, broad MCP catalog, new model runtime, automatic acceptance of inferred decisions or incidental rewrites of unrelated code.

## Decisions

Reuse AtlasStore and existing services. Coalesce on checkout, subject and relevant evidence revision. A source change can make one assessment stale without erasing a decision. A usage event cannot justify graph work. Retain the prior typed result during failures and report its age.

Implementers may adapt internal boundaries, command spelling and test harnesses to repository evidence. Record the reason and verify equivalent behavior. Escalate changes to authority, privacy, user-visible scope or acceptance criteria for review.

## Risks / Trade-offs

A shared facade can hide duplicate implementations. Review the actual call paths, count expensive operations under concurrent use and inject stale or out-of-order events. A green dashboard with old assessments or incomplete worktree totals fails acceptance.

## Migration Plan

Run old and shared paths against isolated copies, compare revisions, operation counts and totals, then retire superseded rules. Exercise rollback before switching storage writers.

## Dependencies / Cross-issue Impact

Required in **v0.6.0-rc2**. This issue owns shared behavior and its first working integration. #859 owns the full Center and V3 experience. #797 owns commands, hook guidance and migration. #823 owns host integration. #857 verifies the installed build. #493 owns acceptance. Coordinate with #847, #848 and #852 for observer behavior and recovery. Preserve RC1 and its release history.

Issue #860 supplies evidence to #493 through #857.

## Open Questions

None.

## Implementation and verification detail

#### One owner per rule

Inventory the existing crates and installed entry points. For each capability, record the current call sites, authoritative data, responsible Rust function or module, trigger, inputs, scope, revision, invalidation, consumers, cost limit, failure behavior and proving test. Link to code and identify the duplicate paths to remove. Carry this map in the owning OpenSpec design and architecture docs. Start from the existing dependency graph.

| Responsibility | Where it belongs |
| --- | --- |
| Identity, typed domain values, relation semantics, policies and estimates | Reuse projectatlas-core and the relevant domain crates. Leave parsing, filesystem observation and lint checks with their existing owners. |
| Durable state, constraints, transactions, migrations and conditional writes | Existing projectatlas-db / AtlasStore. Reuse checkout identities, indexes, graph, history, Memory Atlas and usage records. Keep private worktree stores isolated. |
| Shared use cases | Extend projectatlas-service and existing Rust runtime operations. Resolve evidence and impact, reconcile tasks, project architecture, manage opportunity state and produce scoped token reports. Extract reusable behavior from CLI-only modules where another consumer needs it. Keep dependencies acyclic. |
| Runtime coordination | Share existing checkout observers, synchronization, cancellation, backpressure and publication. Keep long-lived session admission, inbox, expiry and window routing separate from durable project facts. |
| CLI, TUI, hooks, HTTP, optional Center MCP and shared web view | Parse requests, validate transport, invoke shared operations and present results. Enforce domain permissions and expected revisions at the common Rust boundary regardless of caller. UI owns presentation, accessibility and local window state. |

Review navigation, indexing and recovery, purposes, graph, health and lint, architecture, findings, memory, assignments, task sources, telemetry, worktrees, host delivery and upgrade paths. Reuse a rule when its meaning, authority and lifecycle match. Keep separate rules when the semantics differ. Document why. Avoid generic shared helpers based only on similar syntax. Migrate overlapping behavior exercised by RC2 under its owning changes and remove superseded branches after parity tests. Record unrelated findings with an owner. Avoid a repository-wide rewrite.

### Capabilities

#### What updates, when, and who decides

| Input | Rust action and timing | Judgment and visible result |
| --- | --- | --- |
| Session, subagent start, resume or compaction | Keep readiness read-only. Restore the exact checkout, assignment and outstanding review references through agent guidance and bounded commands. | The agent recovers intent and relevant open questions. A startup event never implies a fresh review. |
| File save, rename, delete, Git switch or contract change | Coalesce hints per checkout. Verify indexed changes, update affected dependencies, callers, cross-app contracts and ancestor counts. Include the old and new endpoints of removed or changed edges. Publish the verified delta. | Keep the last confirmed map while reconciling. Invalidate affected interpretations only. A matching name or similar code is insufficient to infer intent, a defect or a design pattern. |
| Material change to a responsibility, decision, test, API or dependency | Produce a bounded impact set. Use existing health, graph and lint evidence. Mark affected findings **Needs reassessment** and coalesce pending work by stable subject and relevant evidence revision. Include newly affected scopes without an existing finding. | The assigned agent evaluates affected architecture, DRY, YAGNI, security, performance and patterns at the next safe checkpoint. Retain the previous assessment with its age. |
| Material milestone, explicit review, pre-handoff or completed checks | Expose pending work through the normal agent workflow. Revalidate assignment and evidence on reply. Publish verified results after commit. | The agent explains alternatives, trade-offs and unknowns. Reviewers accept intent or exceptions. A successful build, task checkbox or agent response alone cannot resolve a concern. |
| Live host event, assignment or published checkpoint | Refresh the corresponding activity or handoff without rebuilding the graph. Expire stale markers. Do not equate file edits with author identity. | Keep agent focus separate from reader selection. Follow only controls the camera. |
| OpenSpec or GitHub change | Observe local tasks incrementally. Refresh authorized issue metadata on demand and initially every 60 seconds while subscribed. Coalesce by issue, use conditional requests, honor rate limits and back off toward five minutes or longer when required. | Preserve source, last success, offline and conflicting states. OpenSpec owns checklist state. GitHub owns issue state. No automatic write-back. |
| Recorded Atlas usage | Advance usage state independently. Refresh a visible report on entry, relevant changes, date rollover, resume or request. Coalesce work across consumers. Target a visible update within five seconds for available origins. | Show estimate, scope, coverage, last successful sync and missing origins. Token refresh must never generate new savings, start source analysis or trigger a model call. |

Use the [existing fixture](https://github.com/styler-ai/ProjectAtlas/blob/v0.6.0-rc1/docs/design/architecture-steering/browser-fixture.json) and #857 for measurement. Preserve the stricter existing p95 targets for small / large fixtures, including pending 250 / 250 ms, task highlight 500 / 750 ms and save to verified mapping 750 / 3,000 ms. Measure publication, rendering, agent queue delay and review time separately. The timing targets above are acceptance targets to test. No timer promises agent completion.

#### Opportunity lifecycle and review

- Rust verifies facts and explicit rules. Agents assess architectural meaning and suitability. An authorized review records accepted decisions with provenance and exceptions. Preserve disagreements. Only revise accepted intent through an explicit reviewed change.
- Track source freshness, assessment freshness, recorded decisions and verification as separate dimensions. Show the difference in contextual details without adding a permanent status panel. A missing agent leaves review pending. Offer a scoped review request and show its recipient and coverage. A comprehensive review runs on explicit request or a configured milestone with an approved budget.
- Preserve one finding ID across tags, hierarchy and relevant worktrees with scoped evidence. Separate evidence invalidation from delivery and resolution. A failed check keeps the concern open. Reopen or flag a resolved finding when its evidence changes. Preserve deferred reasons and accepted exceptions for reconsideration. Never auto-apply code.
- Deliver compact IDs and evidence references on demand. Deduplicate concurrent claims and expire abandoned ones. Persist outstanding review needs or reconstruct them from versioned evidence. Recheck after restart, reassignment, disconnect or compaction. Reject stale results without losing useful draft work. Use a request ID and expected revision for retries. Never hold a SQLite transaction while waiting for an agent, network or UI.
- No per-save inference, idle model polling or full-project review on every turn. If hooks are absent, the observer and commands still work. If the Center is closed, recover outstanding reviews through a read-only query derived from stored state or at the next authorized checkpoint without requiring an always-on server.

#### Token report consistency

The [CLI](https://github.com/styler-ai/ProjectAtlas/blob/37c3b5a10821fc21dcc83f87f2b4e1d9a0380590/crates/projectatlas-cli/src/main.rs#L3196-L3207) requests a [synchronized repository report](https://github.com/styler-ai/ProjectAtlas/blob/37c3b5a10821fc21dcc83f87f2b4e1d9a0380590/crates/projectatlas-cli/src/runtime.rs#L1153-L1209). The [Center](https://github.com/styler-ai/ProjectAtlas/blob/37c3b5a10821fc21dcc83f87f2b4e1d9a0380590/crates/projectatlas-cli/src/center/live.rs#L659-L702) reads its store and [labels the repository view as last sync](https://github.com/styler-ai/ProjectAtlas/blob/37c3b5a10821fc21dcc83f87f2b4e1d9a0380590/crates/projectatlas-cli/src/center/workspace.js#L481-L531).

Use one Rust reporting path with an explicit freshness policy. Separate bounded synchronization from pure reads. Synchronize eligible changed origins once per scope before claiming current repository totals. Reuse results across tabs and hosts. Keep exact checkout reads local. Preserve retired origin accounting, correct handling of unavailable siblings, signed estimates, deduplicated overview and gross trends. A fresh read timestamp cannot replace a sync timestamp. Keep provider billing separate.

### Architecture Diagrams

```mermaid
flowchart TD
    Source["Source and Git hints"] --> Verify["Verify checkout and impact"]
    Verify --> Facts["Publish indexed evidence"]
    Facts --> Map["Architecture and graph"]
    Facts --> Pending["Affected reviews"]
    Pending --> Agent["Agent at checkpoint"]
    Agent --> Check["Validate scope and evidence"]
    Check --> Findings["Findings and assessment"]
    Human["Architect decision"] --> Decisions["Reviewed intent"]
    Decisions --> Pending
    Usage["Usage recorded"] --> Report["Scoped token report"]
    Map --> Read["Shared Rust queries"]
    Findings --> Read
    Decisions --> Read
    Report --> Read
    Read --> Views["CLI, TUI and Center adapters"]
```

These are logical responsibilities over existing Rust services and SQLite. An update in one domain must not invalidate every other domain.

### Affected surface

Rust crates and runtime, SQLite migrations if justified, CLI and TUI, agent hooks, host connectors, the local HTTP and embedded views, OpenSpec, installed tests and architecture documentation.

### Agent workflow

Use the current scope and pending work from #797 before editing. Review changed responsibilities at material checkpoints, before handoff and when requested. Link findings to scoped evidence. Leave an explicit pending state if review cannot finish. Use the same operations with the UI closed.

### Acceptance criteria

1. Change payment validation in Orders across an API-only boundary with Payments. The graph advances, one affected review becomes pending and an unrelated component stays current. With no agent present the map remains usable. A real agent then submits its assessment against the current revision. Preserve a documented exception and prove a stale response cannot overwrite it.
2. Fail a contract test, redirect the proposal in host chat, accept a scoped correction and verify both services. Confirm the outcome survives restart. Repeat with hooks off, a second worktree, a second window and a burst of saves. Verify no duplicate review or agent invocation.
3. Record an eligible Atlas operation in a sibling worktree without manually running a token report. Compare Center, CLI and TUI at the same scope, estimator, range and synchronized revision. Show partial coverage on loss of the sibling. Opening more tabs causes no extra accounting and no duplicate synchronization for unchanged evidence.
4. Demonstrate that idle, selection-only, activity-only and telemetry-only changes cause no unnecessary indexing, history writes or model work. Compare work counts, cancellation, resource limits and latency against #857. Document every intentional shared-rule exception and its owner.
