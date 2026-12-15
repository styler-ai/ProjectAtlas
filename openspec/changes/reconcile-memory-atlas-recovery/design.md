## Evidence and ownership

The [Memory Atlas model](../../../docs/v060-agent-surface-architecture.md#memory-atlas-authored-state-ownership) already distinguishes reviewed project facts, parent assignments, private checkpoints and public handoffs. The [existing recovery contract](../persist-agent-project-context/specs/memory-atlas-recovery/spec.md) specifies skill order, selection, cursor limits and scope. Preserve those mechanisms. The [fixture](../../../crates/projectatlas-core/src/memory/fixtures/projectatlas-recovery.json) demonstrates the shape, not current project truth.

The development checkout returned an empty shared-context result despite existing project guidance. This is a legitimate empty database. A new agent still needs a route to the project. Expose available governing documents and ranked Atlas navigation with provenance. Let an authorized agent propose stable reviewed facts through the existing conditional update. Never treat discovered prose as approved policy.

## Goals / Non-Goals

Recover enough verified context to choose the next action after startup, resume or compaction. Preserve parent and child isolation. Expose a route into the current architecture and source without copying skill text, graph edges or diagrams into memory. Host policy edits and inference from chat history are outside this change.

## Dependencies / Cross-Issue Impact

#314 owns private checkpoint, assignment and handoff authority. #751 supplies verified document links. #466 owns graph navigation. #767 owns the live Center and its browser leases. #818 supplies the recovery projection and public handoff requirements. #493 verifies their combined installed behavior before RC1.

## Decisions

Use the following order for each selected agent. Preserve the same source generation across navigation claims and retain explicit uncertainty on failed verification.

### Recovery order

1. Confirm project instance, checkout and agent assignment through existing selectors. Show the common goal, scope and material decisions. Add the current actor's objective, constraints, blockers and next action. Use the host and issue tracker for live work. A parent sees coordination evidence and explicitly published handoffs. A child receives only its own admitted private state and applicable shared context.
2. Resolve project instructions and required project skills before issue-specific routes, preserving scope and all applicable requirements. Distinguish required from available and observed. A missing trusted registry means unknown availability. Never infer usage from installation or copy skill bodies.
3. Link the selected architecture view and component to the verified graph anchor, specification and owning tests. For example, a reader change should take the agent from the relevant flow to the declaration, its callers, dependencies and documentation backlinks. Recheck current source before making a claim. Offer bounded graph navigation when no diagram is available. Label an unresolved or ambiguous match instead of guessing.
4. At a consequential change, review whether the architecture still describes the implementation and which callers and tests are affected. Save only changed decisions, reasons and references. When two records point at the same authority, show the reference once and retain each applicable obligation. A conflicting instruction remains visible for resolution.

## Reconciliation

| Evidence | Recovery action | Persistence |
| --- | --- | --- |
| Superseded, expired or withdrawn | Exclude from current guidance immediately | Use existing eligible retention rules |
| Changed or missing selector | Revalidate affected targets, mark uncertainty and show a repair route | Preserve durable decisions pending a reviewed replacement or retirement |
| Unavailable service or stale index | Report the missing check and keep authored context separate | No automatic mutation |
| Unchanged scope | Reuse current evidence within its validity window | No repeated scan or write |

Use the existing per-worktree limits and continuations. A read cannot perform cleanup. A permitted maintenance write rechecks the expected scope revision or compaction token and leaves the previous state intact on failure. Keep the existing manual path when host signals are unavailable.

## Public handoff

The Linux development reproduction used one admitted agent with a published checkpoint and an unchanged assignment. After a second publish and then withdrawal, Chromium showed the previous text 3.6 seconds after each commit. An explicit read returned the right state both times. The assignment list and graph revision can stay unchanged through both transitions.

Keep public publication identity separate from assignment and graph identity. Check the bounded public stamp only for the explicitly opened detail, scoped to its exact assignment revision. Assignment summaries contain no publication stamps. Fetch changed content only while the same detail remains open. On change, discard old text before refetch. Compare checkout, assignment, publication and current selection again when the detail arrives. A withdrawal must win over any delayed response. Neither private checkpoint changes nor unrelated actor updates should collapse the open panel or disclose unpublished progress. Expire live attribution on missed confirmation and verify again on resume.

## Recovery matrix

Run the following checks after startup, resume and compaction. Compare CLI, MCP and compact brief evidence using the same selectors. Repeat each agent row with the required skill available, absent and unverified. Only a trusted registry can establish availability. A missing required skill remains visible as a requirement. An absent registry leaves availability unknown. No case authorizes a replacement skill.

| Checkout and actor | Expected evidence and authority |
| --- | --- |
| Empty, parent or child without assignment | Shared recovery reports empty authored state and bounded discovery. A requested unknown assignment cannot borrow another actor’s checkpoint. |
| Shared, parent | Show reviewed project goal, decisions, project routes and the parent’s next action. Use assignment summaries and explicit public handoffs for children. |
| Shared, storage child | Apply the project Rust route before the issue SQLite route. Show its own constraints, blockers and next action only. |
| Shared, browser child | Apply project guidance without the storage route. Exclude both other private checkpoints. |
| Separate, same display names | Select each checkout explicitly. Resolve its own project instance, source generation and actor. Reject a foreign assignment even if the display names match. |
| Any actor after an edit or expiry | Withhold stale links and expired facts. Recover restored links without rewriting reviewed decisions. Reject cleanup against a superseded preview. |

## Verification

Exercise independent agents and worktrees through real CLI, MCP, session brief and browser routes. Include empty memory, a shared skill, an unavailable required route, a renamed source, stale architecture, unrelated writes, compaction, delayed browser responses, a hidden tab, a disconnect and a changed assignment. Verify recovery budgets, no writes during reads and [Center latency and resource limits](../../../docs/design/architecture-steering/performance.md). Preserve explicit fallback when the host cannot establish an identity.

## Authority and bounds

For empty recovery, start with the exact admitted project and a bounded set of indexed project-relative selectors. For a known task path, consider the applicable ancestor instruction files within that root, the declared project guide and existing reviewed workflow references. Apply the same ignore, path and symlink boundaries as source navigation. Return candidate paths and provenance only. The host resolves precedence, activation and skill identity through trusted instructions and registries. A disabled hook, absent registry or unreadable scope yields explicit manual recovery and unknown applicability. No private host discovery, network call, skill execution or filesystem crawl occurs on recovery.

Use only a validated catalog binding, an explicit reviewed reference or a resolved service relation for a navigation claim. Require the selected checkout, verified source generation and exact selector at each hop. An authored document link proves that link alone. An architecture node name cannot establish a test association. Label lexical candidates as discovery results. Preserve the existing four navigation suggestions per page, recovery byte and row limits and service continuation rules.

An explicitly opened handoff needs a bounded exact-target check independent of assignment paging. Compare an opaque equality token derived from the exact checkout instance, assignment lifecycle and revision, and current public handoff revision or explicit absence. Use the same SQLite snapshot for the public identity and detail, with a session-local request generation so a delayed result cannot survive a change away and back. Do not send the global sequence or private checkpoint revision in workspace summaries. Publishing again after withdrawal yields a new public identity even for identical content. An unchanged private update does not invalidate that identity. Reuse existing public keys without a schema change. If persistence becomes necessary, require an explicit migration, upgrade and retention review first.

A later page, slow peer or failed check cannot extend a detail's confirmation deadline. Invalidate on hide and disconnect. Track expiry independently of list rendering and require fresh confirmation on return. Cover both transition orders when a withdrawal races a read and when an agent returns under a new assignment with the same display name.

## Risks / Trade-offs

A short brief can omit a relevant route. Preserve the continuation and report omissions. Scope and revision checks add work, so compare repeated source reads with an unchanged database. An unavailable source can be temporary. Keep the durable decision while withholding the unverified link. A withdrawn handoff must disappear even if the browser receives an older response later.

## Migration Plan

Keep the existing worktree database and versioned records. Add optional recovery fields and reuse the Center’s verified mapping. Older clients can continue requesting memory without source evidence. Rolling back the projection leaves authored records intact. Require ordinary schema compatibility before reopening with an older runtime.

## Open Questions

None.

## Development baseline

The Linux RC1 preview returned an empty warning and no navigation on an initialized fixture with AGENTS.md, README.md and source but no authored facts. After an explicit reviewed update, one parent and two child assignments each recovered their own private next action. All received the project Rust skill. Only the storage child received the issue-specific SQLite skill. A renamed file produced refresh-required, then missing-path after watch, then current-path on restoration. The authored sequence stayed at seven through structural generations two and three. Preserve these behaviors while improving the empty starting point and the route into architecture.

On Linux the staged RC1 executable (SHA-256 `12c51d1faee77993591a24f60f0af980842d4fda918a1c2f9d0e3f8c2517dc88`) ran 21 source-verified JSON CLI reads alternating between a parent and two children, then 21 conditional checkpoint replacements on one child. End-to-end median and nearest-rank p95 were 33.22 and 43.81 ms for reads and 42.11 and 45.15 ms for writes. Reads preserved database bytes and authored sequence seven with telemetry disabled. Writes ended at sequence 28. These small-fixture observations include process startup and concurrent development work. They establish a baseline only.

The [baseline observations](baseline.md) retain the sample order, fixture identity, commands and database digest.

## Recovery checks

An empty verified read now offers indexed guide candidates and a bounded discovery action. No guidance becomes authoritative through discovery. The native Linux CLI and MCP test covers stale and ignored guides, wrong node kinds, task ranking, retained assignment evidence and suggestion limits. The parent and two child fixture retained its private next actions and authored sequence through rename and restoration.

Previously two reviewed routes for Rust with distinct capability identifiers merged as current. Preserve scope-specific capability identities and report a conflict on the visible page. Unavailability takes precedence over staleness. Linux CLI JSON, MCP memory and compact session recovery decoded from TOON agreed for conflicting, absent in either order, both absent and unavailable cases. This compares authored identities only. Current host availability still requires registry verification.

### Recovery into the Center

A source-verified recovery read resolves the catalog against the same checkout and generation as its file and declaration evidence. It reuses the Center resolver and the bounded declaration batch. Memory stores neither rendered diagrams nor copies of graph edges. A name match alone cannot confirm a declaration. Missing, stale, ambiguous and mismatched references withhold the link. A constrained response reports omitted architecture evidence and retains the continuation.

The Linux CLI, MCP and compact brief test exercised mapping, ambiguity, invalid catalog, signature mismatch, stale evidence and recovery. In a separate parent and two-child fixture, the reader reference selected the reader element in the read-flow view and its specification. Detailed relations exposed the storage import, test caller and specification backlink. Rename and restoration changed the source evidence while the authored sequence stayed at seven. Under a 2,048-byte limit, JSON used 1,884 bytes and TOON used 1,986 bytes with explicit output limits. These are development results. Installed cross-platform verification remains open.

### Impact navigation and retention checks

The impact request without a file incorrectly reported a detailed-view error through the common anchor validation path. CLI and MCP now identify the analysis requirement and suggest bounded file discovery. Entrypoint profiles retain their explicit-anchor alternative. The Linux native CLI on a Git fixture with the Atlas directory ignored reported one changed path for the anchored working-tree query. The stdio MCP check confirmed impact guidance with and without working-tree selection, entrypoint and detailed guidance, and successful file-anchored analysis. The CLI navigation tests and MCP adapter test passed. The guidance changes no traversal semantics.

A Linux CLI fixture confirmed a volatile checkpoint disappeared from recovery when it expired. A conditional decision replacement retained predecessor provenance and removed the old summary. A cleanup preview taken before replacement was refused at revision two. Repeating eligible cleanup left the sequence at two. Conditional removal of the replacement and validation agreed on sequence three. Database tests also exercise rollback, pressure, cleanup at preview time and stale writes. Missing source evidence alone never authorized retirement.

### Installed recovery and retention

The [held package](https://github.com/styler-ai/ProjectAtlas/actions/runs/49479946836) at `82ade45e` supplied the Linux x64 executable. Two independent Terra High participants took the database and browser assignments. Each participant and the parent started a new client for initial recovery, resume and recovery after Memory Atlas compaction. Each phase covered main and a linked feature checkout with separate databases and the same three agent names.

All 18 actor, checkout and phase combinations checked CLI JSON, MCP memory and the compact session brief. Each returned the goal, the checkout-specific decision, task, next action, Rust guidance and the mapped reader boundary and specification. Only the database assignment required the SQLite skill after Rust. The checks rejected every foreign private marker. Detailed relations led to the storage dependency, inbound test caller and specification backlink. These tests exercised scoped recovery, without forcing a host conversation reset.

Reads preserved authored sequence 7. After one temporary record expired in each checkout, applying the corresponding cleanup preview moved each sequence to 8. Both stores went from 12 to 11 records, retaining three current checkpoints. Another preview found no eligible work. All three readers recovered the same scoped guidance at sequence 8. A separate interleaved update invalidated an older preview. With a 2,048-byte budget the constrained recovery returned an output limit and continuation in JSON and TOON. Conflicting, omitted and unavailable capability identities agreed across the three interfaces. Authored routes do not by themselves prove host installation.

In the [integrated browser walkthrough](../architecture-steering-center/design.md#packaged-interactive-walkthrough), a separate recipient used both checkout lanes. CLI and registered MCP recovery agreed on the declaration, diagram and OpenSpec reference. The open panel tracked replacement, publication and withdrawal without exposing the private checkpoint.

The same revision passed all four hosted native installer and staged npm jobs with publication disabled. The two-participant recovery exercise ran on Linux. Terra High reviewed the integration and both participants independently confirmed the checks for their assigned scope.
