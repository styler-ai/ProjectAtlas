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

The [schema owner](../../../crates/projectatlas-db/src/schema.rs) admits the exact predecessor layout and root before migration. Schema 25 adds the review log, its reverse evidence lookup and the current impact queue to schema 24. A failed migration rolls the whole change back. Repair the reported cause and retry with the same checkout. The migration test injects a failure before publication and checks that the original Memory Atlas state remains readable on retry.

Before an installed upgrade, keep a consistent backup of the prior checkout database and its compatible runtime. Direct rollback to a binary that cannot open the new layout requires that matching backup. Preserve the upgraded store separately if it has received new decisions. Never downgrade a schema marker, copy a live SQLite main file in isolation or reset authored state. Test package replacement and recovery under #857.

An index publication captures old and new graph endpoints in the same writer transaction as the affected review queue. The service reads this queue with the evidence revision. Each subject keeps its latest impact and an independent immutable review history. A worktree created from a hydrated index starts without the source checkout's review history or pending work.

An isolated edit to visible checkbox marks still updates indexed text and advances the graph generation. If the checklist has no cross-file neighbors or cited review evidence, the publication records just its path and generation as a reuse hint. An observer can reuse an unaffected mapping across one such generation, including a publication from another process. A skipped revision, changed purpose, changed link, mixed edit, expired claim or referenced path requires normal verification. Always rekey the viewer's source authorization.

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

#### Operation owners

The [workspace dependencies](../../../docs/projectatlas-3-architecture.md#workspace-layout) also apply to AtlasArchitect. The following inventory identifies existing owners and the gaps the implementation must close. Paths are relative to the selected checkout. Every read starts from its admitted project and worktree. A changed identity ends the operation. Tests use an isolated control checkout and a registered sibling with the same filenames.

| Input and consumers | Owner, scope and invalidation | Failure control and proof |
| --- | --- | --- |
| CLI, host and Center select a checkout | [Git structure](../../../crates/projectatlas-fs/src/worktree.rs), [registration guard](../../../crates/projectatlas-db/src/worktree_registry.rs) and [registration validation](../../../crates/projectatlas-cli/src/runtime/registration.rs) check native identity, registration lifecycle and database binding on access. | Refuse alias reuse and missing state without initializing another root. Exercise removal, replacement and re-registration in [worktree tests](../../../crates/projectatlas-cli/tests/e2e_worktrees.rs). #797 moves adapter routing. |
| Startup, resume, admission and handoff | [Hooks](../../../plugins/projectatlas/hooks/hooks.json) supply readiness. [Memory service](../../../crates/projectatlas-service/src/memory.rs) bounds recovery by scope and revision. [AtlasStore](../../../crates/projectatlas-db/src/memory.rs) owns assignments, per-agent checkpoints and conditional publication. | Recheck access after reassignment. Only publish the shared handoff. Compare hooks on and off in #797 and the [scoped memory tests](../../../crates/projectatlas-cli/tests/e2e_navigation.rs). |
| Watch, explicit refresh and Center observe saved inputs | [Source observation](../../../crates/projectatlas-cli/src/runtime/source_observation.rs) verifies hints. [Graph projection](../../../crates/projectatlas-cli/src/runtime/graph_projection.rs) uses [parsers](../../../crates/projectatlas-symbols/src/lib.rs) and old and new resolution keys. [Graph storage](../../../crates/projectatlas-db/src/repository_graph.rs) commits the affected closure. | Keep the prior generation historical on cancellation, ambiguity or closure limits. Check held peers and recovery in [observer tests](../../../crates/projectatlas-cli/src/center/live.rs) and #847, #848 and #852. |
| Navigation, summaries, exact slices and relation pages | [Service](../../../crates/projectatlas-service/src/lib.rs) resolves selected source and [analysis](../../../crates/projectatlas-service/src/analysis.rs) traverses the scoped index. Structural generation and purpose revision guard the read. | Preserve separate decode and output limits, unresolved occurrences and continuation. Run [navigation tests](../../../crates/projectatlas-cli/tests/e2e_navigation.rs) and #849 and #854 before removing the predecessor handler. |
| Purpose review, health and lint | [Runtime](../../../crates/projectatlas-cli/src/runtime.rs) validates review batches and evaluates the existing inventory. Authored purpose changes use the expected state token. [Core health](../../../crates/projectatlas-core/src/health.rs) supplies deterministic findings. | Refuse stale reviews. Keep enforcement independent of report formatting. Use [maintenance tests](../../../crates/projectatlas-cli/tests/e2e_maintenance.rs) and #858. A health finding alone cannot accept an architectural decision. |
| Agent proposes a component, contract or explanation | [Catalog bindings](../../../crates/projectatlas-cli/src/center/architecture.rs) verify scoped selectors. [Review evidence](../../../crates/projectatlas-service/src/architecture.rs) verifies a proposal against saved files and purposes even without an authored catalog. The agent groups responsibilities and cites callers, contracts and tests. Rust checks references and distinguishes proposal, observation and reviewed intent. | Verify Orders and Payments with no import, then remove the contract and check the unrelated component. Never promote a route name to a confirmed call. #859 owns hierarchy and history. |
| Agent focus and assignments reach the map, outline and recovery | [Host](../../../crates/projectatlas-cli/src/center/host.rs) admits sequenced reports. [Live publication](../../../crates/projectatlas-cli/src/center/live.rs) returns unique verified targets per view at the matching revision. Windows choose a view and camera from these targets. | [The renderer](../../../crates/projectatlas-cli/src/center/workspace.js) uses these targets for both activity and navigation. Check ambiguity, expiry and remapping in the [Reader fixture](../../../docs/design/architecture-steering/check_workspace.cjs), #845 and #853. |
| Local task, authorized issue or published checkpoint changes | [Assignment tasks](../../../crates/projectatlas-service/src/tasks.rs) join project, worktree, assignment, issue, change and task ID. [Tracker](../../../crates/projectatlas-service/src/tasks/tracker.rs) schedules one conditional read per subscribed issue. The parent owns transport and credentials. OpenSpec owns checklist state, GitHub owns issue status and recorded checks own verification. Keep separate revisions and refresh only the subscribed projection. | Test an offline issue, a local change and a failed check under #857. A checkbox edit still publishes the saved Markdown. Reuse an unaffected mapping when the isolated edit has no review dependents. Never write back or share private memory. |
| Material evidence change or explicit review | [AtlasStore](../../../crates/projectatlas-db/src/architecture.rs) retains the subject, relevant evidence revision, outstanding review, decision and verification. [Impact](../../../crates/projectatlas-db/src/architecture/impact.rs) updates affected scope in the publication transaction. The assigned agent evaluates meaning at a checkpoint. Only authorized decisions change intent. | Use the same ID across both API endpoints. Exercise competing claims, a late reply, failed verification, exception and restart with the Center closed and open. No lock spans the agent wait. |
| Eligible usage, report entry, rollover or resume | [Telemetry](../../../crates/projectatlas-db/src/telemetry.rs) owns counters and revisions. The [runtime](../../../crates/projectatlas-cli/src/runtime.rs) coordinates repository synchronization for CLI, TUI and Center. Exact reports use the [pure service read](../../../crates/projectatlas-service/src/lib.rs). | Within five seconds show one new sibling call before invoking the CLI. Keep the prior total with coverage on loss. Check the [snapshot and retention tests](../../../crates/projectatlas-db/src/telemetry.rs) and #857. |
| Local and embedded requests, installation or upgrade | [HTTP](../../../crates/projectatlas-cli/src/center/http.rs) and [host inbox](../../../crates/projectatlas-cli/src/center/host.rs) own transport and ephemeral delivery. [Window grants](../../../crates/projectatlas-cli/src/center/host/reviews.rs) authorize selection and delivery. #823 owns discovery and host integration. The [installers](../../../plugins/projectatlas/scripts) own runtime replacement and registration. | Require an acknowledgment from the named view, reject revoked requests and keep the CLI usable alone. Exercise a running predecessor, rollback and opt-in host setup in #846, #797 and #823. |

#### One proposal across clients

The [local commands](../../../crates/projectatlas-cli/src/architecture.rs) and [host review handler](../../../crates/projectatlas-cli/src/center/host/reviews.rs) call the same [review service](../../../crates/projectatlas-service/src/architecture.rs). `inspect_review` and `review_page` read one snapshot. `prepare_review` checks the assignment, evidence, transition and request identity before a writer is acquired. The runtime verifies the source witness at commit. SQLite rechecks the publication and subject revision and appends the event once. A duplicate request returns the original receipt. No writer remains open for agent or browser input.

The control project owns the decision. `pending_worktree_reviews` compares that evidence in a registered sibling using the existing [federation](../../../crates/projectatlas-service/src/federation.rs) capture and final checks. Missing coverage, unresolved relations or a comparison above 512 paths cannot prove that all callers are unchanged. Copies of review history never authorize work in a sibling.

[Paired commands](../../../crates/projectatlas-cli/src/center/paired.rs) and the [embedded adapter](../../../crates/projectatlas-cli/src/center/paired/embedded.rs) both call the local host with one recipient identity. Only the approved selection enters `shared_summary`. The app receives its scoped diagram separately. A guide may request one highlight when permitted. The browser confirms the original element after paint. A brief source recheck suspends access. A changed model requires a new grant. No remote relay or model call belongs to this path.

#### Baseline and integration checks

On the installed Windows RC1, initialize two Git worktrees and register the sibling. Read the control Center's repository overview, run one eligible `summary reader.ts` in the sibling and poll the overview for five seconds. The call count stayed at zero. Running `atlas token` in the control made the next overview show one. RC1 synchronized before CLI and TUI reads but its Center timestamped a local read. The new path compares the accepted origin revision under the registration guard before exporting an aggregate. A missing origin makes the Center show partial coverage with its last complete result. CLI readers require complete synchronization. Both policies prevent an incomplete result from being called current.

The Reader fixture checks repeated labels across views. RC1 selected the first unique match in Rust and repeated the match in JavaScript. Rust now returns each unique target. The reader chooses the view. An ambiguous declaration cannot receive an individual badge. A published activity change must preserve the evidence revision.

Run `cargo test --locked -p projectatlas-db --all-features worktree_usage` for aggregate publication, `cargo test --locked -p projectatlas-cli --all-features --bin projectatlas synchronization` for control replacement and catalog races, and `PROJECTATLAS_NATIVE=/absolute/path/to/projectatlas node docs/design/architecture-steering/check_workspace.cjs` for browser interaction. Compare the same Orders and Payments changes through the local commands (#797), paired and embedded windows (#823) and installed matrix (#857). Keep source publication, agent response and rendered confirmation times separate.

On Windows, the installed development build passed the browser tests for two simultaneous readers, source changes, scoped review, revocation, worktree totals and recovery. With hooks and Atlas MCP disabled, Codex CLI found the Orders to Payments call from the HTTP request, handler, contract and tests. The original checkout kept its exception. In a sibling, the agent diagnosed the broken input check and corrected it after a failed test and a request for changes. Both windows showed the verified decision. After shutdown the local CLI returned the same history.

The locked workspace suite passed on Windows. Three terminals opened the same review with the Center closed. One confirmed the exception and the others received stale replies. An identical retry returned the original receipt. Changing the decision under the same request ID was refused. After a failed check and a redirect, Codex CLI corrected Orders and left Payments unchanged. Editing Orders while the verifier was confirming the passing tests made that result stale. Restoring the file required a fresh assessment and approval. The next verification passed and a new process recovered the history without any cancelled or stale writes.

On two Windows displays, open the same project in Chrome with a different worktree in each window. Select Inventory on one and share the Orders to Payments relationship on the other. With hooks and Atlas MCP disabled, Codex CLI identified `POST /v1/charges` and explained the two validation boundaries. Only the approved edge lit up. The client received a rendered receipt and an identical retry succeeded. Revocation denied another read. Both cameras and the Inventory selection stayed in place. Swapping the worktrees preserved the original exception and the sibling's verified correction.

The Codex in-app browser also rendered the approved highlight and kept the selection during an activity change. A local test host supplied the grants. The restricted resource ran in a browser iframe with a test host. The full chat, launch and embedding checks remain with #823 and the installed candidate checks in #857.

A worker report during a 55-pixel drag used to interrupt movement after 11 pixels on both RC1 and the development build. Pointer capture now stays on the window's persistent diagram surface. The [live browser test](../../../docs/design/architecture-steering/check_workspace.cjs) requires continued movement while the second agent changes focus. Playwright MCP also opened the selected caller's source after the worker moved to the handler.

On Windows a plain project under a busy temporary directory briefly returned to Reconciling on parent-directory notifications. The selected node could be replaced during a camera measurement. A separate source preview timed out once and passed in isolation. Keep these cases in #847 and #848 alongside the populated checkout tests. Do not ignore uncertain ancestor changes or count a Git checkout alone as plain-directory proof.

A separate Windows upgrade rehearsal used an isolated RC1 project with a reviewed purpose and an active assignment. The new reader requested migration. Explicit initialization preserved the project, purpose and assignment. RC1 refused the upgraded store. With all processes stopped, restoring the complete prior state made RC1 usable again. Reopening the retained upgraded state recovered its later assessment. The [lifecycle tests](../../../crates/projectatlas-cli/tests/e2e_lifecycle.rs) also compare predecessor bytes after overview, trend and session reads before initialization.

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
flowchart TB
    Files["Saved evidence"] --> Verify["Verify checkout and revisions"]
    Verify -->|One transaction| Index["Index and affected scopes"]
    Index --> Pending["Pending review"]
    Pending -->|Explicit checkpoint| Agent["Assigned agent"]
    Agent -->|Claim and assessment| Review["Shared Rust review service"]
    Architect["Architect"] -->|Decision or exception| Review
    Tests["Verifier"] -->|Observed results| Review
    Review -->|Recheck and commit| History["SQLite review history"]
    History --> Pending
    History --> Map["Verified map and inspector"]
    Index --> Map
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
