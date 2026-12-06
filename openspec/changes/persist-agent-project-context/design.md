## Context

ProjectAtlas already solves source orientation with a purpose-led funnel and an indexed local-source view. It does not yet preserve the small set of project-wide facts an agent needs to understand why the project exists, how the system is shaped, which decisions govern it, which skills apply, and where a long-running initiative currently stands.

The Cline Memory Bank demonstrates the value of separating project brief, product context, active context, system patterns, technical context, and progress. Its Markdown hierarchy is intentionally simple, but it asks the agent to reread every file and can grow or drift without transactional bounds. The Memory Atlas keeps the useful responsibility separation while adapting it to ProjectAtlas: typed SQLite records, stable keys, bounded recovery, exact local-root ownership, and direct links back into purpose/graph/summary/slice navigation.

Current host capabilities narrow the gap but do not remove it. A supported host may resume sessions, compact conversation history, persist a task goal, load repository instructions, discover skills, connect MCP servers, and expose documented lifecycle events. Task 6.1 must verify each supported host version and record only its official event names and payload contract before automatic integration is claimed. These surfaces have different owners:

- transcript resume and compaction preserve recent conversational continuity;
- native goals preserve a current execution target;
- memories preserve useful host/user context and are not a project database contract;
- `AGENTS.md` preserves durable rules;
- skills and plugins preserve reusable workflows and integrations;
- ProjectAtlas preserves the selected project's current local-source atlas.

The Memory Atlas fills only the remaining project-local bird's-eye role. It must work for hosts with weaker native memory/goal support, but it must not become a second transcript, rule system, task tracker, or private host-memory writer.

Implementation is dependency-gated behind stable v0.5.0 and #310. The already-landed #308 storage migration, authored/derived-state boundary, fresh read snapshot, selected-root rules, session brief, and MCP foundations must be revalidated against the released baseline before #314 lands. #314 is a direct native child of feature-free release owner #493 and completes before #493 performs holistic v0.6.0 acceptance.

## Goals / Non-Goals

**Goals:**

- Recover the overarching product goal, project scope, architecture, accepted decisions, system patterns, operating workflows, relevant skills/plugins, active checkpoint, blockers, and next action in one small deterministic view.
- Keep retained project context bounded after every successful mutation and force agents to replace, retire, or compact obsolete state instead of appending session history.
- Make each write an explicit reflection point: the caller submits current replacements plus obsolete/superseded identities, while deterministic lifecycle cleanup removes expired volatile state in the same transaction.
- Preserve durable authored facts across source and graph publication while keeping them independent from structural generations.
- Integrate recovery into startup, resume, post-compaction, and supported subagent entry without adding noisy success messages or hidden background mutation.
- Link orientation records to exact reusable folder, file, symbol, issue, OpenSpec, documentation, skill, and plugin selectors.
- Return reviewed/current attribution, lifecycle, trust, and selector-resolution state so project-authored context guides navigation without becoming higher-priority agent instruction.
- Keep MCP small: one bounded read tool, one atomic update tool, and additive recovery in the existing session brief.

**Non-Goals:**

- Storing transcripts, chain-of-thought, tool output, arbitrary notes, secrets, credentials, user profiles, or host-private memory.
- Replacing host goals, host memories, `AGENTS.md`, skills, plugins, GitHub issues, OpenSpec, or task/todo systems.
- Automatic semantic summarization inside the Rust runtime, network access, embeddings, vector search, or a cleanup daemon.
- A generic memory provider trait, event-sourced history, cross-project global memory, or one MCP tool per CRUD operation.
- Repeating #308 lane, migration, publication, root, or MCP infrastructure inside #314; #314 consumes those stabilized contracts.

## Decisions

### Model a bird's-eye atlas, not a transcript bank

Use a closed `MemoryAtlasKind` with responsibility-owned records:

- `project_goal`: the durable overarching outcome, distinct from a host's current execution goal;
- `project_scope`: product purpose, users, boundaries, and non-goals;
- `architecture`: component and ownership shape;
- `system_pattern`: durable patterns and critical paths;
- `technical_context`: stack, development environment, dependency boundaries, and technical constraints;
- `decision`: accepted decisions and supersession links;
- `workflow`: operating and release workflows;
- `skill_route`: logical skill identifiers and applicability for the overarching project goal or active issue/checkpoint;
- `plugin_route`: logical plugin/capability identifiers and applicability;
- `checkpoint`: the current initiative/issue checkpoint, blockers, and next action.

Each record has a stable key, short summary, optional bounded detail, lifecycle class, attribution, reviewed/current state, timestamps, and typed references/selectors. Stable facts replace by `(kind, stable_key)`. Shared issue orientation uses a stable initiative key. A private agent checkpoint replaces the checkpoint for its admitted instance and assignment. Decisions may explicitly supersede earlier keys; old decisions are removed or marked superseded rather than retained as an unbounded narrative. Expiry is valid only for explicitly volatile records; durable goal, scope, architecture, pattern, decision, workflow, skill-route, and plugin-route records never expire automatically.

Source selectors are portable and project-relative: folder, file, optional symbol identity/span, issue, OpenSpec change/task, or public documentation reference. Machine-specific absolute paths are rejected. A skill route uses a closed `project_goal` or `active_issue` scope and records required versus recommended status, deterministic read order, a concise applicability rationale, a portable logical host-resolvable selector, current/stale/unavailable resolution state, and an optional fingerprint or capability identity. It stores no copied skill body, install command, executable path, or machine-local path. Plugin routes follow the same portable-reference boundary.

Recovery deduplicates a skill required by both scopes while retaining both applicability reasons and the strongest requirement. Project-goal routes remain visible and ordered ahead of issue-only routes; issue-scoped routes cannot hide them. The current assignment selects its exact issue or task routes. Changing one assignment changes which routes apply to that agent. Only a shared-context update can retire those routes, so another agent using the same issue retains access. Project-goal routes remain until explicitly replaced or removed. Memory Atlas routing stays below system, developer, user, repository-instruction, and current-skill authority; the harness resolves every returned route through its trusted registry and reads the complete current instructions before implementation.

This preserves the useful Cline responsibilities without copying its file hierarchy:

| Memory Bank responsibility | Memory Atlas projection |
| --- | --- |
| project brief and product context | `project_goal` plus `project_scope` |
| system patterns | `architecture`, `system_pattern`, and `decision` |
| technical context | `technical_context` with authoritative setup references and applicable `workflow` and skill routes |
| active context | one replaceable `checkpoint` per active initiative |
| progress | compact checkpoint/blocker/next-action state plus tracker references |
| rules and tools needed to continue | `skill_route` and `plugin_route` references |

Public documentation remains authoritative for full rationale. GitHub/OpenSpec remain authoritative for issue/task status. Memory Atlas rows are compact orientation and routing facts with references back to those authorities.

Alternative rejected: Markdown files. They are portable, but they cannot atomically enforce root binding, byte/row budgets, conditional updates, lifecycle cleanup, authored-state preservation, or coherent concurrent recovery. Export can be considered later only if an agent workflow proves it necessary.

### Use scope revisions for writes and one database sequence for reads

The worktree database owns one monotonic change sequence, returned as an opaque decimal string. A read returns the stamp of the selected mutation scope. `atlas_memory_update` carries the expected stamp and one typed batch for shared context, one assignment, or one agent checkpoint. A shared-context batch supports:

- `upsert`: complete replacement records;
- `remove`: exact stable identities no longer useful;
- optional `supersedes` links and expiry for volatile records.

Validation, exact-scope comparison, write, deterministic cleanup, and budget reconciliation occur in one transaction. A changed batch advances the database sequence once and uses that value as the new stamp for each changed scope. Unrelated scopes retain their stamps, even though the next combined read observes a newer sequence. Exact no-ops preserve stamps, timestamps, and cleanup metadata. Stale input, invalid records, wrong root, a busy database, exhausted sequence, or irreducible pressure leave all state intact.

The host guidance makes each meaningful checkpoint a reflection boundary. Before calling the update tool, the agent must compare the proposed bird's-eye state with returned stable identities, remove facts that became obsolete, replace facts that changed, and leave unrelated durable facts untouched. The Rust runtime performs deterministic lifecycle cleanup; it does not pretend to understand semantic obsolescence without an agent decision.

### Keep each agent's assignment and checkpoint together

The host runs the agent and owns checkout creation. An admitted agent instance has an opaque identity and a verified checkout binding. Its display name can be reused. Several agents may be admitted in the same checkout, including a read-only reviewer whose documented host route can use a manual handoff without a database write.

The exact worktree database is the single authority for the parent-authored assignment and the agent-authored checkpoint. The parent or operator can reach that database through its registered worktree selector. Admission uses a lifecycle key prefixed by the next worktree sequence. This prevents reuse after cleanup without retaining tombstones. Updates to existing assignments compare the expected assignment revision. Checkpoints compare their own scope stamp and the exact active assignment revision. Two writes to the same scope conflict. Established lanes in a shared checkout can both commit within the same resource limits through SQLite's existing single-writer transactions.

The assignment records the intended outcome, assigned scope, constraints, parent or operator attribution, and completion criteria. Use typed authority operations to admit, revise, complete, or cancel an assignment. A checkpoint operation can report progress, blockers, verified evidence, a next action, and a request to change scope. At commit the service checks the exact binding, active state and revisions. Narrowing or revising an active assignment invalidates old writes and rolls the previous checkpoint out of current recovery. Completion and cancellation refuse further checkpoint writes even at the latest revision. Reassignment to another instance admits a new assignment and terminates the prior one. Any published handoff from the previous revision ceases to be current. Retain at most the most recent prior checkpoint per lane while capacity permits. Archive previous checkpoints and terminal assignment packets for up to seven days; pressure may reclaim them sooner. Recovery reports unavailable after expiry or cleanup. New admissions use a fresh lifecycle selector. A stale write retains its old assignment revision even after the closed packet has been reclaimed.

CLI and raw stdio MCP are operated under the local account's existing trust. They separate checkpoint and administrative payloads and filter by scope. Caller-supplied attribution does not protect records from an operator of those interfaces. An adapter promising enforcement binds the actor through the supported host route and checks it against the assignment or checkpoint ownership before a write. A verified actor is authorized to operate its own checkpoint. For assignment admission or revision, the adapter must establish the parent-to-child relationship independently of the submitted assignment packet. A role asserted inside the packet supplies no authority. If such a host identity is unavailable, the integration reports it and routes the operation to an explicit trusted-operator handoff. The browser reads shared projections through a narrow adapter and never forwards arbitrary Memory Atlas storage requests.

An operator admits an agent in an existing compatible target from that checkout's CLI or through a per-call registered MCP worktree. A registered alias must still resolve to the exact admitted checkout. Unregistered callers can work locally from the selected checkout, or explicitly register it before using the cross-worktree route. Missing or incompatible state and unavailable writes return typed guidance without creating or migrating a database. The fallback is an explicit portable assignment handoff to the child or operator, who can admit it locally when ready. A read-only reviewer can receive the handoff and produce a return summary manually without gaining write authority. Parent review of an existing shared checkpoint uses its exact lifecycle selector and read-only projection without changing a process default or writing a sibling database.

The child's recovery combines applicable project guidance, the exact checkout context, the admitted assignment, and its own latest checkpoint. An optional parent handoff carries portable references to project guidance at admission. Follow those references explicitly if local guidance is unavailable or stale. Authorized consumers can read a bounded assignment projection with worktree and agent lifecycle identities, assignment revision, parent relationship, permitted scope and issue references. The projection omits packet contents, private constraints and checkpoint text. The agent publishes a checkpoint summary explicitly. A parent reviews that summary before completing the assignment, then can accept evidence in a separate shared-context update. Completion revokes the live summary. Reads and watchers never automatically copy lanes between databases. An unpublished hydrated copy clears Memory Atlas rows and its cursor key before activation. A new worktree uses explicitly handed-off pointers to project guidance and starts with its own sequence and assignment lanes. Active assignments protect their current checkpoints from automatic eviction.

Alternative rejected: an append-only event log. The product needs current orientation, not transcript archaeology. Stable replacement plus authoritative external references is smaller and bounded.

### Enforce hard budgets during every write

Configuration defines per-record, total retained UTF-8 byte, row, checkpoint, recovery-row, and recovery-output budgets below compiled hard maxima. Defaults are selected from representative ProjectAtlas fixtures during implementation, not guessed or duplicated across code and docs.

The [representative ProjectAtlas fixture](../../../crates/projectatlas-core/src/memory/fixtures/projectatlas-recovery.json) covers eleven project facts, one assignment, its private checkpoint, and a separate published handoff. Its compact JSON input is about 6 KiB, with individual records under 1 KiB. Core tests pass the typed fixture through JSON and TOON. The defaults admit 4 KiB per record, 256 KiB and 128 retained rows per checkout, up to 32 checkpoints, and at most 20 rows and 16 KiB per recovery page. These limits leave room for several concurrent agent lanes while keeping the default recovery brief bounded. An output budget below 2 KiB cannot be configured. A separate boundary test encodes the complete recovery metadata, all distinct warning codes, and the maximum permitted continuation in both formats.

Every changed batch ends within all budgets. A reflection explicitly removes or supersedes obsolete durable facts. The storage transaction then removes expired volatile shared checkpoints and expired private history, followed by expired completed or cancelled assignment packets and their remaining history. If pressure remains, it reclaims the oldest eligible private history and terminal assignment packets using stable lifecycle keys as a tie-breaker. Active assignments, current checkpoints, and current durable project guidance are protected. A proposed write that still exceeds capacity rolls back together with its cleanup. Exact no-ops, conflicts, failed writes, and read operations preserve state.

Each meaningful update provides a cleanup opportunity. During quiet periods an operator can run `atlas memory compact` to preview eligible rows and authored bytes. Applying that preview requires its observed database sequence and uses the same deterministic cleanup plan. Cleanup releases logical rows and permits SQLite to reuse pages. Database file size includes tables for source and graph data and SQLite storage overhead. The preview reports authored payload bytes; it does not promise that the SQLite file or WAL shrinks immediately. [SQLite VACUUM and page reuse](https://sqlite.org/lang_vacuum.html)

### Reuse existing authored-state and root ownership

Memory Atlas tables are authored state. Full scans, incremental graph publication, source deletion, watcher refresh, and derived-slot cleanup never replace them. Supported schema migration, repair, backup/restore, and rollback preserve them under the #308 database contracts.

All reads and writes use the selected project's canonical/physical root and per-call `project_path` rules. Missing, wrong-root or incompatible databases fail explicitly. A supported predecessor with a native root identity remains discoverable under that identity and returns the explicit schema migration handoff on ordinary reads. The legacy display path cannot override a native binding. A stale source index leaves authored memory available and labels structural references with their own recovery state. Memory operations never initialize, scan, migrate, switch active roots, or fall back to another repository.

The database change sequence and structural generation are independent. Continuations bind the admitted scope and filter, database sequence, fixed lifecycle evaluation instant, and structural generation when requested. A cursor carries its original absolute expiry across pages. Check current admission and publication access on every read so the fixed lifecycle time cannot keep revoked records visible. Report exact omitted counts only when the bounded query established them.

### Expose two Memory Atlas tools and enrich session brief

The shared decoder admits requests up to 128 KiB. CLI reads enforce the limit for files and stdin. The native MCP host applies its normal message limit, and the Memory Atlas adapter bounds its encoded copy before typed decoding.

The agent MCP surface gains only:

- `atlas_memory`: bounded status/list/detail retrieval with kind/key/task filters, pressure, stable identities, and revision-bound pagination;
- `atlas_memory_update`: atomic conditional upsert/remove/reflection batches.

Use the same typed reads and bounded update entry point for assignment, checkpoint, and shared handoff scopes, with distinct payload variants. Task 2.5 verifies the #310 inventory and compatibility baseline before the CLI names, discovery schema, or host routes are frozen.

`atlas_session_brief` gains an optional recovery mode that composes the highest-value Memory Atlas rows with existing project identity, freshness, and next-call orientation. `atlas_settings` reports capability, effective budgets, pressure, revision, and counts without content. The short CLI uses `atlas memory status` for content-free capacity and revision state, `atlas memory read` for bounded recovery, and `atlas memory update` for a revision-conditional reflection. It offers `atlas memory validate` for deeper integrity and accounting checks and `atlas memory compact` for explicit preview and revision-conditional apply. Memory recovery in `atlas_session_brief` remains opt-in.

There is no separate Memory Atlas goal tool. The overarching project goal is a protected `project_goal` record; a host-native goal remains the current execution mechanism. This avoids the dual-goal system in the earlier draft and keeps tracker/task ownership clear.

TOON remains the default for uniform rows. The recovery projection may use a small typed topology when references form a path. Exact source remains available only through normal slice calls.

### Make recovery a small ordered bird's-eye view

Recovery mode returns, in order:

1. selected project identity, freshness, database sequence, and pressure;
2. overarching project goal and scope;
3. deduplicated governing and active-issue skill routes in deterministic required-read order;
4. architecture, system patterns, and technical context;
5. current initiative checkpoint, blockers, and next action;
6. applicable decisions, workflows, and plugin routes;
7. reusable folder/file/symbol/tracker selectors and the best next atlas call.

Rows are deterministically ranked and bounded. Shared-context pagination preserves the original lifecycle instant while verifying current access to the selected agent's private assignment. A continuation expires immediately when that assignment passes its retention cutoff. Truncation includes the returned count, remaining coverage, and a bound continuation. Include omitted counts only when the query can establish them within its budget.

This output rejoins the normal navigation sieve:

```text
Memory Atlas bird's-eye context
→ folder purpose plus graph role
→ file purpose plus relevant connections
→ summary plus trust/coverage
→ exact slice
```

The Memory Atlas does not decide which source is current. #308 freshness remains authoritative; stale structural state is reported separately from stale memory context.

### Complement documented host capabilities

Host integration is capability-driven and truthful:

- Codex: after task 6.1 verifies the supported version's official lifecycle contract, a trusted enabled hook may inject a fixed instruction to request read-only recovery on the documented startup/resume/compaction or subagent boundary. The specification does not invent event names or payload fields. Recovery directs the agent to resolve and completely read required project-goal skills followed by active-issue skills before implementation. Stable native goals may carry the current execution target. Experimental memories remain host-owned and optional. `AGENTS.md`, skills, and plugins remain their own instruction/workflow surfaces.
- Claude Code and OpenCode: use only capabilities and event contracts verified from their supported official versions. Where automatic startup recovery is unavailable, untrusted, or undocumented, packaged guidance makes the manual `atlas_session_brief` recovery explicit.
- Generic MCP: use the two Memory Atlas tools and session brief without assuming any native memory or goal API.

Successful recovery and routine checkpoint updates stay out of user-facing narration unless they change the plan, reveal pressure/conflict, or fail. No host integration reads transcript paths, personal memory directories, global config, or private caches.

The packaged skill teaches agents to restore the bounded overview at startup, resume, or compaction and to open governing source and skill references in the stated order. At a milestone, decision, material blocker, task transition, or handoff, the agent compares the current stable keys and proposes only the changed facts, explicit removals, or its own checkpoint. The parent reviews shared evidence and owns assignment changes. A child reports how its work advanced, what evidence it verified, what is blocked, and which next action belongs to its current assignment. Routine file edits and recovery reads do not trigger writes.

When a harness uses a quiet background maintainer, it supplies only the bounded current brief and the explicit task outcome/checkpoint. The maintainer uses the normal `atlas_memory_update` revision precondition, exact stable identities, and reflection rules. An exact no-op remains fully silent and changes neither revision nor timestamps. A stale background writer loses without retrying over newer accepted facts; conflicts, protected pressure, invalid roots, rejected content, and decisions requiring an owner are surfaced, while recovery and source navigation never wait for maintenance.

Alternative rejected: automatic PreCompact/PostCompact mutation. Those events do not provide a reliable semantic checkpoint transaction, and hidden writes could race or capture low-quality state. Session-start recovery is automatic when supported; authored updates remain explicit agent actions.

### Treat Memory Atlas as reviewed project data, not agent authority

Recovery labels every record's attribution, lifecycle/review state, and stale or unresolved references. Memory Atlas content cannot override system, developer, user, repository `AGENTS.md`, or currently loaded skill instructions. A route recommends only a logical installed capability and must be resolved through the harness's trusted registry and policy before its complete current instructions are read.

No stored field is interpolated into shell commands, SQL identifiers, filesystem roots, or plugin installation inputs. Validation failures and diagnostics never echo rejected content. This keeps useful project prose from becoming an execution or prompt-priority boundary.

### Rust pattern fit and crate ownership

- `projectatlas-core`: closed kinds, identities, references, lifecycle, revision, pressure, recovery, and request/response types.
- `projectatlas-db`: migration, constraints, indexed ranking, coherent snapshots, conditional transactions, retained-byte accounting, cleanup, and authored-state preservation.
- `projectatlas-service`: read authorization, continuation validation, bounded recovery and source-reference composition.
- `projectatlas-cli`: CLI/MCP/settings adapters, host capability rendering, and plugin guidance. The write and settings adapters use the database's scoped transactions and metadata.

Concrete structs/enums and existing service boundaries are sufficient. No trait objects, actors, background tasks, new dependency, or eighth crate are justified.

`projectatlas-core` owns canonical root identity through `CanonicalProjectRoot`. `projectatlas-db` separates schema migration from `AtlasStore::begin_index_publication`. `AtlasStore::begin_index_read_snapshot` and `projectatlas-service`'s `with_index_read_snapshot` keep a composed read bound to one generation. The CLI MCP adapter's `state_for_target` resolves the selected root, `atlas_session_brief` dispatches the full or compact read, and `atlas_settings` reports capabilities for that target. The plugin's `hooks.json` and packaged skill own lifecycle instructions. Extend these owners only after task 2.5 verifies their installed behavior and compatibility together.

## Risks / Trade-offs

- **[Facts become stale]** → Store attribution, review time, references, and optional fingerprints; surface stale/unresolved selectors and require replacement rather than silently trusting them.
- **[Agents append low-value notes]** → Closed kinds, short field limits, stable keys, protected/volatile lifecycle, write-time reflection, and hard total budgets reject diary-like growth.
- **[Cleanup removes valuable context]** → Automatic cleanup reclaims expired volatile rows, eligible private history, and terminal assignment packets. Protected current facts require explicit revision-conditional removal. Pressure is visible before capacity is exhausted.
- **[Memory duplicates host or tracker state]** → Store the overarching project goal and compact checkpoint/reference only; hosts own live goals/memories and trackers own task status.
- **[Recovery becomes a context dump]** → Fixed priority, row/byte limits, typed truncation, and bounded follow-up reads.
- **[Private data leaks]** → Explicit bounded input only, no implicit ingestion, no content in ordinary settings/telemetry/logs/errors, and hostile sentinel tests. The runtime does not claim universal secret detection for caller-authored prose.
- **[Lifecycle hooks are unavailable or untrusted]** → Capability/status reporting and packaged manual recovery remain correct; no automatic behavior is claimed when the host cannot run it.
- **[Schema work races #308]** → Do not implement until #308's storage/session/compatibility surface is merged and frozen for this consumer.

## Migration Plan

1. Land the lean OpenSpec and synchronized issue without Memory Atlas runtime code; retain #314 as one direct child of #493 and blocked by #310.
2. After #310 merges and closes against the stable baseline, revalidate the #308 foundation in task 2.5. Then add typed contracts, measured budgets, and migration/storage.
3. Add shared service lifecycle, reflection batches, bounded reads, and recovery projection with shared tests.
4. Add CLI/MCP/settings and replay every existing request/default.
5. Add host guidance/hooks and ProjectAtlas dogfooding through the public tools.
6. Run focused tests after each significant slice; run the complete workspace, line-coverage, and mutation campaign once after all #314 behavior is finished.
7. Merge only when OpenSpec/GitHub tasks are synchronized and the combined issue is reviewed; then let #493 execute holistic installed-product acceptance and close last.

Before release, rollback removes the unshipped migration and additive surfaces together. After release, supported rollback uses the existing verified database backup/restore path; older runtimes reject the newer schema rather than downgrading it.

## Dependencies / Cross-Issue Impact

#310 must merge and close before implementation. Task 2.5 verifies the accepted tool inventory, root binding, and #308 schema, publication, freshness, and snapshot contracts. #493 owns installed release verification. #767 can consume deliberately shared handoffs and needs separate activity evidence for current architecture highlights. Task 2.3 selects exact numeric budgets from measured fixtures during implementation.

## Open Questions

None.
