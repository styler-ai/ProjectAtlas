# Purpose: Document agent startup and MCP integration workflows for ProjectAtlas.

# Agent Integration

ProjectAtlas is designed to be read at agent startup so you can:

- Get a repository atlas before broad search.
- Pick the correct file quickly.
- Spot duplicated folder roles early.
- Keep structure clean as the repo grows.
- Track token savings caused by the atlas-first workflow.

ProjectAtlas is an atlas of the entire project, not a shortcut to full-file reads. For an exact local checkout, the installed `atlas` short CLI is the normal route (`atlas next <task>`, then summary/search/relations and an exact slice). `atlas` forwards to the same native runtime as `projectatlas`; the [shipped skill's short-command guide](../plugins/projectatlas/skills/projectatlas/references/short-cli.md) lists each command and when to call it. Use MCP for registered alias routing, compact session briefs/typed continuations, and cross-worktree federation:

1. Bind the intended control project, then use a registered `worktree` alias or exact `project_path` on each root-scoped call; refresh only when that selected index may be stale.
2. Call `atlas_session_brief` once with the task and compact output.
3. Follow its returned summary, search, relation, health, or slice request without repeating discovery.
4. Inspect the smallest exact source slice only after the target is known.

Use overview, folders, and files as a manual or MCP fallback when the brief is unavailable, returns no actionable candidate, or broader repository structure is itself the task.

Shell-capable hosts can use `atlas` for a single completed operation without loading MCP discovery. Hosts without shell access use the typed MCP equivalents. Keep an existing MCP session for multi-step routed work, continuations, or an active background task. Observe or cancel a returned task ID through the same session. [Installed route comparison](benchmarks/v0.6-agent-surface.md)

The atlas update order is always folder index first, file purpose and one-line file summaries second, and deep code index last. Do not treat symbol indexing as the first gate.

Purpose correctness matters. `folder_purpose` and `file_purpose` explain why a folder or file exists; `content_summary` explains what the index currently observes inside a file. Generated summaries can be deterministic metadata, but generated purposes are only suggestions. Treat a purpose as correct only when it is imported from trusted metadata or explicitly agent-reviewed in the SQLite index. Folder purposes should be curated broadly because they are the navigation backbone. File purposes should be curated selectively when they affect navigation, current work, public/build/test/runtime behavior, or stale trusted metadata. When lint or health reports a missing folder or high-impact file purpose, the agent should inspect enough context to write the correct one-line purpose and set it with `atlas_purpose_set` or `projectatlas purpose set`; ProjectAtlas is for the agent harness, so there should be no human approval bottleneck in normal operation. If the agent sees a wrong, stale, vague, or generic purpose during normal work, it should correct it immediately after inspecting enough context.

Purpose completion loop:

1. Read the focused curation queue with `atlas_purpose_queue` or `projectatlas purpose queue --limit <n>`.
2. Use the atlas sequence to inspect the path: folders, files, outline or symbols as needed.
3. Set the correct purpose with `atlas_purpose_set` or `projectatlas purpose set`.
4. For a reviewed batch, use `atlas_purpose_review` or `projectatlas purpose review --from-file <json> --apply`
   instead of raw SQLite edits.
5. Refresh with `atlas_watch_once`, `projectatlas watch --once`, or `projectatlas scan`.
6. Rerun health/lint.
7. Continue until the database has complete reviewed folder purposes, selected high-value file purposes, and the deep index is current.

When init, session brief, or the purpose queue returns an actionable `low`-scope handoff, a host with bounded isolated subagent execution delegates that exact batch to a purpose curator at the lowest reliable reasoning and cost tier the host supports while the main task continues. A host with one fixed reliable subagent tier still delegates at that tier; reasoning selection is optional. Only a host without bounded isolated subagent execution lets the main agent process the same bounded batch. The worker receives only queue rows and bounded current summary, graph, outline, or exact-slice context. It copies `task`, `work_key`, and `state_token` into conditional purpose review, never edits SQLite directly, and emits no successful-maintenance chatter in the normal conversation. ProjectAtlas reports a handoff and never claims the Rust server spawned a host agent. Automatic handoffs stay at `low`; `medium` and `strict` remain explicit.

The actionable queue contains only missing or suggested rows. Before handoff, check the purposes of files and folders whose responsibility your change affected. Inspect current source and any relevant graph evidence, then correct a genuinely repurposed path with `atlas_purpose_set` or `projectatlas purpose set`. Source changes alone preserve approved purposes. The readiness hook reminds agents of this check, and the packaged skill applies it when an agent reads the skill manually.

`atlas_purpose_queue` and `projectatlas purpose queue` default to all folders and high-impact files. Low-priority source files stay out of the default queue so agents are not pushed through every file in a large repository. Pass `projectatlas purpose queue --include-low-priority-files` or MCP `include_low_priority_files: true` only for explicit broad file-purpose cleanup. Use `projectatlas purpose queue --include-assets`, MCP `include_assets: true`, raw `atlas_health`, or bare `projectatlas health-check` only when intentionally curating assets or generated outputs; non-source files should usually inherit purpose from an approved asset root instead of becoming one-by-one queue noise.
Queue metadata includes `folder_scope` and `file_scope`; agents should use those fields to understand whether files are limited to high-impact entries, all source files, or asset-inclusive mode.

`projectatlas lint` defaults to `--purpose-level low`: stale, duplicate, and repeated temporary-folder findings fail the gate, while first-pass missing/suggested/agent-review purpose curation for folders plus high-impact files stays advisory so new installs can bootstrap. Use `projectatlas purpose queue` for the actionable low-scope curation list, `--purpose-level medium` when all source files must be agent-reviewed, and `--purpose-level strict` only when a user explicitly wants every indexed file and folder reviewed.

If a duplicate-purpose, repeated temporary folder, or similar deterministic finding is intentional after inspection, resolve that exact finding with `atlas_health_resolve` or `projectatlas health resolve <finding-id> <category> <path> --related-path <path> --rationale "<why>"`. Do not resolve missing-purpose findings; fill the purpose instead.

ProjectAtlas MCP uses the standard MCP stdio JSON-RPC transport. Per the MCP transport spec, stdio messages are
newline-delimited JSON-RPC messages; ProjectAtlas does not use LSP-style `Content-Length` framing on stdio. Tool
result text is TOON by default, so agents get compact structured payloads without changing the MCP envelope.

## Codex / AGENTS.md snippet

```
## Startup
0. Read the installed ProjectAtlas skill at startup and after compaction. Prefer the version-matched `atlas` short CLI for ordinary commands in one exact checkout; consult its short-command guide for function and trigger. Use `atlas_*` MCP tools for registered alias routing, compact session briefs, typed continuations, or cross-worktree federation. Do not assume a plugin update changed the native runtime, Codex MCP binding, or a project database.
0.1. When a GitHub issue has an OpenSpec change, use the concise v0.3.26 #305 shape: `Why`, `What Changes`, `Capabilities`, `Architecture Diagrams`, `Release Scope`, `Non-Goals`, `Pre-Mortem`, exactly one `Implementation Tasks`, and exactly one canonical `Acceptance and Review Tasks` section. Mirror `openspec/changes/<id>/tasks.md` exactly in the implementation owner slice; existing architecture-review rows remain preserved, but new lists do not need to end with one. Implementation tasks are live progress: check each row immediately after its behavior and required task-level proof pass, and reopen it immediately when review finds the implementation partial, resetting all acceptance/review rows. Keep the five acceptance tasks in exact order, unchecked while implementation is incomplete and prefix-only afterward. Map each mitigation checkbox to owned implementation task IDs with `(Implementation tasks: 1.2, 3.4)` and check it exactly when all referenced tasks are checked. Every open issue also carries exactly one accepted `complexity:*` label; unmapped backlog issues receive no fabricated task fields. Already closed mapped issues retain their historical body as inert state without retroactive acceptance or body validation; reopening an old issue requires migration to the current two-list contract. Keep `openspec/issue-map.json` current, and run `.github/scripts/issue-checklists.py` before check-in, status updates, closure, or release. Do not add issue-level commit/SHA evidence, task receipts, rendered evidence comments, hosted links per checkbox, or per-task test IDs.
1. Establish the control project root. Every checkout keeps its own `.projectatlas/projectatlas.db`; a registered worktree is addressed with its short alias without changing the agent's current directory.
1.1. Pull-request IssueOps resolves exactly one referenced owner, checks its candidate task slice against live state, requires unrelated slices to match the accepted base, and fails closed on missing or ambiguous ownership/base; `main` and release checks remain global.
2. For first-run setup in one exact checkout, run `atlas init` only when local state is absent. For an absent registered worktree, run `atlas_init` with its `worktree` alias so ProjectAtlas can hydrate a private candidate from a valid control atlas before exact reconciliation. Both routes create the target DB/config, run the initial index by default, write generated MCP configs, and return purpose and hydration/fallback state.
2.1. When init returns an actionable purpose handoff and bounded isolated subagent execution is available, delegate that exact `low`-scope batch to a purpose curator at the lowest reliable reasoning and cost tier the host supports while the main task continues; otherwise process it in the main agent. Apply with the returned tokens through ProjectAtlas purpose APIs only.
2.2. Before handoff, check the file and folder purposes affected by any change in responsibility. Verify against current source and correct outdated purposes through the purpose API.
2.3. When the exact worktree has Memory Atlas, recover it with a read-only `atlas memory read` or opt-in MCP session brief. Read current governing skills before issue-specific skills. Record material changes in revision-conditional checkpoints and explicitly retire obsolete shared guidance.
3. Refresh with `atlas watch --once` locally or `atlas_watch_once` for an MCP-routed worktree only when the index may be stale. Use a full `atlas scan` or `atlas_scan` only on typed guidance or an explicit rebuild.
4. For task-directed MCP work, call `atlas_session_brief` once with `query`, the registered `worktree` alias or legacy `project_path` when needed, and `compact: true`; follow its typed next call directly. Never send both selectors.
5. Use returned compact summaries and crisp connections for ordinary direct callers or dependencies. Use detailed relations only when resolution, completeness, ambiguity, omitted connections, or exact occurrences matter.
6. Copy returned selectors and continuations into `atlas_slice`, `atlas_symbol_relations`, or the recommended next tool instead of guessing or repeating discovery.
7. For local CLI navigation, start with `atlas next <task>`, then `atlas summary` and an exact slice. Use `atlas overview`, `atlas folders <query>`, and `atlas files <query> --folder <path>` for broader discovery. For MCP navigation, fall back to `atlas_overview`, `atlas_folders`, and `atlas_files` only when the brief has no actionable candidate or broader structure is the task.
8. Run `atlas outline <file>` or bounded `atlas search <pattern> --file-pattern <glob>` when selected-file context is insufficient.
9. Run `atlas slice <file> --start-line <n> --end-line <m>` or `atlas symbols slice <file> <symbol> --symbol-parent <parent> --symbol-kind <kind> --symbol-line <line>` for exact source; copy disambiguators from ProjectAtlas results. Use `atlas_slice` on the MCP route.
10. Run `atlas health --source-only --limit 50` when planning cleanup or refactors; `atlas_health` is the MCP equivalent.
11. Run `atlas lint --report-untracked --purpose-level low`; use `atlas_lint` for an MCP-routed worktree.
12. Run `atlas token` when the user asks how many tokens ProjectAtlas saved; use `atlas_token_report` for an MCP-routed worktree.
13. Only then run language-server lookups or broad file reads on selected files.

Note: the non-source file list (`.projectatlas/projectatlas-nonsource-files.toon`) is agent-maintained input for
non-source summaries. Agents should read current repository intelligence from the SQLite-backed CLI/MCP
surfaces, not from a checked-in static map snapshot. Purpose review batch files are replay inputs for
`projectatlas purpose review`; SQLite remains authoritative after the ProjectAtlas command applies them.
```

## Worktree memory and scoped reflection

Memory Atlas keeps a brief SQLite record of the project goal, product context, architecture and patterns, technical context, and governing workflow or skill references. Each worktree holds its own authored state. A parent owns the assignment, and each admitted agent owns its checkpoint. The host supplies live tasks and todos. Use the existing GitHub and OpenSpec links for issue status and acceptance criteria.

| Need | Short CLI |
| --- | --- |
| Restore reviewed project context | `atlas memory read` |
| Recover an exact admitted agent | `atlas memory read --input request.json` |
| Inspect revisions and retained capacity | `atlas memory status` |
| Reflect on a meaningful change | `atlas memory update --input update.json` |
| Verify authored accounting | `atlas memory validate` |
| Preview eligible retention cleanup | `atlas memory compact` |
| Apply that preview if still current | `atlas memory compact --apply --preview-token <preview_token>` |

Use the exact worktree selected at the CLI or pass an MCP `worktree` alias or `project_path`. The read tool accepts an optional typed `request` object. For example, `atlas_memory` accepts `{"worktree":"issue-314","request":{"scope":{"view":"status"}}}`. An existing `atlas_session_brief` can request `{"compact":true,"recovery":{"scope":{"view":"shared_context"}}}`. Use `source: true` in a memory read when you want a verified structural generation. A stale generation can still return authored memory and identifies the need to verify the source separately. Recovery stays read-only.

An empty recovery means no reviewed context qualified for this scope. The assignment and checkpoint remain available independently. Follow `discovery.capability` with `atlas next` and its query or `atlas overview` in the selected checkout. A supplied task query ranks eligible facts and never filters away governing context. List and exact-record requests keep their existing behavior.

Use `atlas memory read --source` or the same scoped request with `"source":true` to verify structural pointers. An empty recovery can then suggest indexed project guides, including root and nearby `AGENTS.md` files. An `indexed_candidate` identifies only an indexed file. Check host instructions for applicability before using it. The four suggestion slots include the discovery route. On `navigation_limit`, use the original assignment scope to check further paths. A stale source warning withholds discovered guides until the checkout is verified again. No discovered document is imported into authored memory.

A verified file or symbol can also return `navigation[].architecture`. For `mapped`, open the named view and element in [the Center](architecture-steering-center.md#navigate-a-diagram) or locate those IDs in the indexed catalog. The first unambiguous view in authored order is the starting point. `other_views` counts additional verified views. The optional specification path confirms that a local file exists. Check its lifecycle and contents before relying on it. No explanation, diagram or code is copied into memory.

For example, if the summary identifies a unique `read` declaration, anchor calls on the symbol. Follow file imports and documentation on the file itself.

```bash
atlas summary reader.ts
atlas symbols relations --file reader.ts --symbol read --direction inbound --relation calls --content-selection source
atlas symbols relations --file reader.ts --direction outbound --content-selection source
atlas symbols relations --file reader.ts --direction inbound --relation documents --content-selection both
```

For a change review, run `atlas symbols relations --view analysis --analysis-mode impact --vcs working-tree --file reader.ts`. Choose an exact file even when including Git changes. Follow the returned selectors for the affected code.

Check test callers and dependencies in their owning files. Treat lexical matches as candidates. If a binding is `ambiguous`, `unresolved` or `unavailable`, use the ordinary source route and verify the missing declaration or catalog before making an architectural claim. Narrow an `output_limit` read to one fact or follow the supplied cursor for further rows. A stale snapshot requires refresh. A prior source span still needs verification. Preserve the same root, generation and exact selectors when following links. Revisit the affected view after a material change and record only the changed decision, reason and references.

Skill routes preserve each scope’s recorded capability. Verify current availability with the host registry. A `route_conflict` warning means different explicit capabilities apply to one selector. Resolve the conflict against project and issue authority. An absent capability is unknown.

For shared recovery, pass `"initiative":{"kind":"issue","issue":{"number":314}}` to include that issue's reviewed context. Exact agent reads use the initiative from the assignment. A recovery session brief reports when ordinary structural discovery was omitted. Follow its navigation to inspect current paths and recheck unresolved symbols.

At a milestone, decision, material blocker, issue change, or handoff, replace the relevant stable keys and explicitly retire obsolete guidance. Submit the observed scope revision with `atlas_memory_update` or `atlas memory update`. An agent checkpoint also carries the active assignment revision. Publish a handoff deliberately. The parent can read the shared handoff and promote verified evidence through a separate shared-context update. Several local agents may share one checkout: different lanes keep independent revisions, and a stale writer receives a conflict. An unavailable or unverified host route can use an explicit portable operator handoff. The raw local CLI and stdio MCP run under the existing operator trust boundary.

For a new assignment, use the next worktree sequence followed by a hyphen and a label. If `atlas memory status` reports sequence `12`, the parent can propose `13-storage-review` with expected assignment revision `0`. After admission, reuse the exact accepted key and scope revision. If another write advances the sequence before admission, the parent can recover current state and propose a fresh key. Established lanes continue to write independently.

Ordinary scan, watch, and source-index repair preserve authored memory and purpose records. The legacy `atlas reset-index --apply` removes the local database file, including its authored state. Back up the database before that explicit reset if the worktree must retain its memory or purposes.

## Recover and submit an architecture review

At an architecture checkpoint or handoff, run `atlas architecture pending` in the exact checkout. Follow `next_after` with `--after` for more subjects and `next_after_path` with `--after-path` for changed files without a proposed owner. These are separate continuations. A page may contain no outstanding subjects and still have a continuation. The command works with the Center closed and hooks disabled. It starts no agent and performs no repair.

If files changed since publication, `refresh_required` identifies the changes and `last_confirmed` contains the older queue. Follow `next` in the same checkout when authorized, then read the current queue again before reviewing. A failed identity or policy check still blocks the read.

Run `atlas architecture pending --worktree feature` from the control checkout to compare its proposals with a registered sibling. Both publications must be current. The result names both projects and generations. It keeps outstanding control reviews and includes settled findings when cited files, approved purposes, callers or dependencies differ. Check the missing and incomplete references on each page. When `inbound_incomplete` is true, caller discovery is uncertain even on an empty page. This includes unresolved calls, incomplete coverage and checkouts above the 512-file comparison budget. Inspect the affected caller and the control overview before relying on an omitted finding. Continue with `--after` even if a page is empty. Read the original decision by subject in the control checkout and inspect the change in the named sibling. Matching evidence alone cannot verify behavior. Claims, decisions and grants stay with their original project.

Use `atlas architecture overview` to see the proposed model. Inspect a subject with `atlas architecture inspect <subject>` or preview new evidence with `--scope <file>`. Read the cited implementation, callers, contracts and tests. Explain the responsibility, alternatives and uncertainty. Use `atlas architecture history <subject>` to check prior intent, including exceptions. Use `atlas architecture tasks --input -` with the current assignment target and revision for local checklist progress.

An admitted agent submits `atlas architecture update --input -` with a JSON object containing `reviewer` and `request`. The reviewer supplies the assignment's `target` and `assignment_revision`. The request carries the exact `project_instance`, stable `subject`, unique `request_id`, `expected_revision`, `evidence_revision` and one `change`. Inspect the current revision before each transition. First propose a scope, then claim the review and assess it. Reuse an ID only to retry the same request. After a stale response or reassignment, read the current evidence and compare it with your draft.

For a new assessment, provide an explicit `outcome` alongside `finding`, `recommendation`, `alternatives` and the topic `tags`. Use `{"kind":"observation"}` to explain an intentional design, or `{"kind":"finding","impact":"high","confidence":"reproduced"}` for a supported concern. Impact is `low`, `medium` or `high`. Confidence is `limited`, `supported` or `reproduced`. Explain the evidence and trade-offs. Use `security`, `dry`, `yagni`, `patterns`, `dead-code` and `architecture` where relevant. A claim can revisit an observation. Replacing an open finding with an observation cannot resolve it.

Run `atlas architecture monitor` for the local [Architecture Monitor](architecture-steering-center.md#read-architecture-monitor). Combine `--topic`, `--subject`, `--agent`, `--impact`, `--confidence` and `--search`. Use `--status failed` for live verification failures or `--at <revision>` for a recorded point. Continue with the same filters and `--after <next_after>`. Check `partial` and `gap` before drawing conclusions.

For a checkout-wide timeline, run `atlas architecture history` without a subject. Continue with `--before <next_before>`. Read the recorded model with `atlas architecture history --at <revision>` and continue with `--at <revision> --after <next_after>`. These local commands read operator records. Never forward their raw output through a shared selection. See [earlier architecture changes](architecture-steering-center.md#read-earlier-architecture-changes) for evidence comparisons and operator-only cleanup of source metadata. A missing comparison cannot verify old source.

To remove an obsolete component or connection from the live map, first inspect the subject and review its evidence. The operator can confirm a request with the same project, subject, expected revision, evidence revision and a fresh request ID. Use `{"action":"retire","reason":"Responsibility moved to the parent"}` as its `change`. Move or retire children and connections first. A retirement keeps the reason, earlier versions and receipts in history. It reserves the ID and never changes source files. A shared review cannot retire anything.

An operator can review and confirm a decision, retirement or verification report at an interactive terminal with `atlas architecture confirm --input <file>`. Check the displayed project and request before entering the ID. A report records observed results and never executes a test command. Keep private reasoning, credentials and raw test output out of saved reports. See the [paired workflow](architecture-steering-center.md#review-a-component-or-relationship) and [executable request examples](design/architecture-steering/check_reviews.cjs).

With an admitted recipient binding, check `atlas center inbox` at a safe checkpoint or when asked. [Acknowledge and answer a question](architecture-steering-center.md#answer-a-question-from-the-map) within its target and evidence scope. Never poll for model work on every save. Keep credentials, private drafts and replies out of shared records. [Reviewed Apply](architecture-steering-center.md#review-and-apply-a-finding) needs an opted-in host and one fresh execution permit. A reconnect allows reconciliation only.

A user can [share one proposal](architecture-steering-center.md#share-a-selection-with-one-agent) with an admitted agent. Read it with `atlas center context --session <window>`. Only report a highlight after the named window acknowledges it. Treat unavailable access as a stop for that request. Never ask the user to paste a private link or credentials into chat.

## Purpose maintenance during an agent task

Act on an actionable low-scope purpose handoff for your assigned work. Before handoff, verify folder or file purposes affected by a responsibility change with current source and graph evidence. Correct them through `atlas purpose set`, `atlas_purpose_set`, or the bounded review workflow. Use `atlas watch --once` when ordinary source changes need incremental refresh. The packaged readiness hook prompts this practice, and the reviewed purpose changes remain explicit.

## Registered worktree routing

The MCP process's explicitly selected root is the control atlas and receives the reserved alias `main`. It may be an ordinary or linked checkout anywhere on the filesystem; `main` never means a branch name or folder convention. Git remains responsible for creating, switching, moving, pruning, and deleting worktrees.

An agent can remain in the control checkout for the full workflow:

```text
atlas_worktree_list(include_retired: false)
atlas_worktree_add(worktree: "<returned-stable-selector>", alias: "issue-430")
atlas_init(worktree: "issue-430")
atlas_session_brief(worktree: "issue-430", query: "target behavior", compact: true)
atlas_watch_once(worktree: "issue-430")
atlas_worktree_remove(worktree: "issue-430")
```

Registration changes only the bounded catalog in the control database. Target init preserves an existing valid database; otherwise it uses a compatible complete control atlas as a safe reusable baseline, clears non-transferable identity/telemetry/task/runtime state, reconciles the target branch and dirty bytes, validates the candidate, and activates it atomically. If the baseline is unsuitable, ProjectAtlas reports a visible ordinary-init fallback. It never manually copies a live SQLite file or shares one writable graph.

Use `worktree: "<alias>"` on normal root-scoped tools instead of switching directories or mutable process state. `project_path` remains an exact compatibility route for unregistered roots, and the two selectors are mutually exclusive. Each request captures the exact root, database, project identity, registration identity, and alias before query or background work starts.

For an explicit cross-worktree graph question, pass two to eight registered aliases in order through `atlas_symbol_relations(worktrees: ["main", "issue-430"], ...)`. The first alias is primary; every participant, result, blocker, coverage row, and continuation is labelled. Federation is bounded, read-only, and call-local.

`atlas_token_report(worktree: "main")`, `projectatlas token`, and `projectatlas token --view tui` from the control checkout combine native-control usage with active and retired registered-worktree aggregates without changing the TUI layout. An exact worktree report remains local. Alias-routed MCP events commit once in control; independent local aggregates synchronize monotonically. `atlas_worktree_remove` final-syncs available totals, retires only the alias registration, retains its accepted aggregate, and leaves Git, source, `.projectatlas`, and SQLite files untouched.

Follow typed recovery: choose one returned selector after `ambiguous`; run the returned alias-preserving init after `init_required`; refresh only the named target after `refresh_required`; select an exact active checkout after `worktree_required`; and never reset, substitute, or silently rebuild an incompatible database. See [Worktree atlas continuity](worktree-lifecycle.md) for ownership and sequence diagrams.

For `refresh_required` with reason `dependency_closure_limit`, follow the returned
`scan` / `atlas_scan` call. Its `changed` counter describes known affected source
paths. If a key, candidate or path limit stops dependency expansion early, this
is a lower bound rather than the total closure size. Graph rows, canonical keys
and bytes are separate work units and are not changed-file counts. This refusal
does not classify source edits:
`added`, `removed` and `modified` are zero and unclassified. Other source-change
reasons retain their exact added, removed and modified path counts.

## MCP Server

Prefer the `projectatlas init` or installer-generated project-local MCP config at `.projectatlas/projectatlas.mcp.json`
for `.mcp.json`-compatible hosts. Init and the installer also write
`.projectatlas/projectatlas.claude.mcp.json` for Claude Code and
`.projectatlas/projectatlas.opencode.json` for OpenCode. These files contain an absolute native
`projectatlas` binary path plus explicit project-local `--db` and `--config` arguments, and the
Codex/OpenCode configs include a `cwd` project-root hint where the host supports it. This prevents
agents from attaching to an old PATH wrapper or the wrong current working directory. `mcp-config` discovers both
`.projectatlas/config.toml` and `projectatlas.toml` from the selected DB/project root. The MCP server
also resolves path-less root-sensitive tools from config, indexed DB metadata, or the default
`.projectatlas/projectatlas.db` location so clients that ignore `cwd` still use the intended project
root.

Automatic project state uses a direct `.projectatlas` directory beneath the selected
source root. Before SQLite access, ProjectAtlas checks that root's conventional
database and WAL/SHM entries are direct regular files with a single hard link.
Initialization and root transitions also admit generated destinations before changing
identity or writing defaults. Existing config and nonsource bytes remain intact;
live nonsource aliases remain read-only inputs, while dangling aliases and aliases
encountered at creation are refused. Generated host documents are replaced atomically
with existing permissions preserved.
Ordinary navigation does not require valid generated host documents.
Managed paths remain managed through resolvable parent reductions and source-root
aliases. An unresolved parent such as `.projectatlas/missing/../projectatlas.json`
is refused before creating the intermediate directory; a failed ownership check
cannot silently select an external writer. Existing symlink parents retain their
physical filesystem meaning, and custom external destinations remain supported.
Missing managed legacy configuration is admitted before database identity repair.
On Linux, managed aliases use the containing directory's native casefold flag and
filesystem model. Ext4/f2fs use their frozen Unicode 12.1 comparison; sensitive
directories retain distinct custom names. Potential fixed-name aliases on an
unrecognized comparison model report ownership uncertainty before writes. This
does not claim support for every Linux driver or mount-specific comparison mode.

On Windows, proven managed database aliases open the canonical long filename so
DOS short names share one SQLite WAL/SHM cohort. Existing recovery sidecars under
the main entry's actual short name cause a refusal before SQLite. Close their users
and use external SQLite recovery/checkpoint tooling with that original spelling;
ProjectAtlas does not retarget or discard pending commits. Explicit `reset-index`
and `atlas_reset_index` can preview and remove canonical and proven short-name
recovery entries without opening a corrupt database. Reset discards the selected
index and its authored data; preview before applying. Separately removed main files
provide no authoritative short alias, so unknown orphan cohorts need operator
recovery. Custom/external databases and literal custom filenames remain supported.

On macOS, managed case aliases follow the containing volume's case behavior,
including Unicode case aliases. Distinct custom filenames on case-sensitive volumes
remain supported. Unavailable case evidence for a possible managed alias causes a
refusal before mutation; parent reductions use the destination volume's rules.

Ignore edits and optional JSON map output apply the same ownership boundary to
their exact managed documents. Changed default or legacy config and default JSON
sidecars reject indirect entries; atomic replacement preserves outside hardlink
targets and existing permissions. Unchanged config operations still read valid
aliases. Gitignore initialization leaves every existing entry untouched, including
dangling links, and reports a racing entry as existing rather than created.
New documents use ordinary permissions under the process umask. Explicit custom
config and map destinations retain their operator-selected behavior, including
custom filenames directly inside `.projectatlas`; the parent directory alone does
not make them managed. JSON output still refuses to overwrite its legacy TOON
import through an alias.

Replacement retains existing ownership and native file access controls: Linux
POSIX/NFSv4 ACLs and SELinux/Smack file labels, macOS ordered ACLs, and Windows
owner/group/DACL and system ACL policy. A policy that cannot be preserved causes a
causal refusal before valid output is replaced. Linux prepares changed policy and
complete bytes on an unnamed inode. macOS isolates every existing-file replacement
and binds ACL operations to retained descriptors; Windows policy updates use the
original staging handle.
Linux fs-verity-sealed outputs are refused before staging, and sealing is rechecked
on the retained source before replacement. Ordinary regeneration remains available;
ProjectAtlas does not silently replace a sealed inode with an unsealed file.
Existing EFS-encrypted Windows managed outputs are refused before replacement
because their complete native encryption policy cannot yet be preserved. The
retained source is rechecked before publication. New outputs still inherit EFS
from their directory; explicit custom outputs and database/index selection remain
supported. ProjectAtlas does not decrypt files or recreate their encryption keys.
Ordinary Windows outputs with no system ACL remain replaceable without additional
privilege. Replacing explicitly labeled or audited files requires full policy
access already available to the caller; otherwise it leaves valid output intact.
The complete retained query includes resource attributes and scoped-policy entries;
serialization and assignment select those classes explicitly. A codec that omits
native entries is refused before staging. The Windows binaries use the Rust
target's Windows 10 / Server 2016 or newer baseline.
ProjectAtlas does not enable privileges globally. Defaulted system ACLs whose
control state cannot be reproduced are refused as unsupported. Replacement also
refuses defaulted owner/group/DACL metadata that the native codec cannot reproduce;
ordinary file policy is verified through native creation and readback controls.
New outputs retain ordinary parent inheritance. The destination and staging file
identities are rechecked before publication; uncertain staging ownership withholds
cleanup. A private-directory cleanup error after publication explicitly reports
that the replacement already committed. These are bounded mutation checks, not
a lock against arbitrary concurrent filesystem changes.

Canonical source-root aliases and explicit external database/configuration paths remain
supported. A conventional-looking database filename outside the independently selected
root remains an operator-selected binding. Before startup database discovery, explicit
configuration supplies that root; an explicit binding without configuration uses the
current root for admission. Per-call `project_path` and worktree selections use their
own roots. These checks preserve ownership at the admitted operation boundaries;
they do not lock arbitrary ancestors against concurrent filesystem replacement.

One MCP server can serve the selected control checkout, its registered worktrees, and unrelated
indexed repositories. Prefer per-call `worktree` for a registered checkout and use `main` for the
control atlas. Use `atlas_set_project_path` to change the active process default only in a
single-client stdio session, or pass per-call `project_path` for an exact unregistered root. Never
send both selectors, and do not use the active default as a concurrency boundary. Root-level compatibility arguments
such as `atlas_scan.path` and `atlas_watch_once.path` are selected-root assertions first. If they
resolve outside the active project and the addressed root already has
`.projectatlas/projectatlas.db`, ProjectAtlas may route that call to the addressed indexed project.
If the addressed root is not already indexed, the tool returns a clear error and the agent must
switch with `atlas_set_project_path`, pass the correct `project_path`, or use ordinary filesystem
tools instead of ProjectAtlas for out-of-project files. File, folder, slice, purpose, health, and
search paths remain repository-relative inside the selected project.

`atlas_session_brief` is the compact task-start probe for agents. Call it once with `compact: true`,
follow its returned next call directly, and do not repeat folder/file discovery. It returns selected project identity,
index availability, overview counts when present, bounded ranked folder/file candidates, health
blockers, and typed next-call recommendations without scanning, writing telemetry, or reading source
content. `atlas_settings` includes an additive `mcp_session` capability block with nearest-project
startup policy, selected DB/config roots, path scope, telemetry mode, scan policy, runtime identity,
and no-secret guarantees. The same settings response includes content-free language registry and
accepted-set versions, digests, the complete per-row detector/owner/tier/provenance matrix, pinned
optional-catalog identity, and independently derived detected, parsed, symbol, semantic, and
benchmarked counts; aliases and extensions never inflate those capability totals, and catalog
membership never implies an installed or accepted grammar. `atlas_task_status`
and `atlas_task_cancel` expose the bounded MCP
task-progress contract; scan, watch, search, summary, slice, and CLI commands are synchronous by
default.

Indexing uses one cooperative work budget across traversal, source hashing, parsing and publication
checkpoints. MCP `atlas_scan`, `atlas_symbols_build` and `atlas_watch_once` expose it as
`timeout_seconds`; CLI `symbols build` and `watch` expose `--timeout-seconds`. Omitted limits use work-based cooperative defaults from already-required source inventories
and discovery counters; unknown work, including a cold initial index, retains 30 minutes.
The ceiling remains 30 minutes. Explicit limits take precedence, larger representable budgets
are clamped, zero refuses immediately, and unrepresentable deadlines fail closed.
The [indexing reference](benchmarks/v0.5.1-indexing.md#automatic-budget-coefficients) defines
the coefficients. A verified warm no-op gets a five-second base plus measured discovery work. Planned source work reserves at
least 30 seconds plus source and complete-verification work. Continuous `watch` applies the budget to each refresh, rather than the whole watch session.
The clock starts when indexing work control is created. Root/config/store setup performed afterward
consumes it; earlier startup/target selection is outside the budget. Checkpoint-based stopping can
exceed the requested wall time. A deadline refusal preserves the last valid index, identity and approved purposes;
retry with an adequate budget to refresh it.

The plugin no longer ships a PATH-based fallback `.mcp.json`. Registering a plugin-level MCP file with
`command = "projectatlas"` is not portable across Windows, Linux, and macOS because an already-running
host process may not see PATH changes made by the runtime installer. Use the generated project-local
configs instead; they are version-guarded and point at the verified runtime by absolute path.

### Runtime installation and repair

Use `projectatlas --format json runtime-info` as the compatibility probe. It reports runtime identity
and capabilities without creating `.projectatlas` or touching the project-local database.

Marketplace plugin installation copies plugin files; it does not install the native runtime or
replace a Codex MCP registration. Run the version-matched installer for the intended project
before claiming CLI/MCP integration readiness. From a source checkout, use:

```powershell
plugins/projectatlas/scripts/install-runtime.ps1
```

On Linux/macOS:

```bash
bash plugins/projectatlas/scripts/install-runtime.sh
```

When testing a newly released ProjectAtlas plugin through Codex, refresh the
configured Git marketplace snapshot if `codex plugin add` keeps installing an
older cached plugin version:

```bash
codex plugin marketplace upgrade projectatlas --json
codex plugin remove projectatlas --marketplace projectatlas
codex plugin add projectatlas --marketplace projectatlas
codex plugin list --marketplace projectatlas --available --json
```

If `codex plugin marketplace list --json` shows that the `projectatlas`
marketplace source is pinned to an older release tag, upgrade correctly keeps
that pinned ref. Replace the marketplace source only after confirming it is the
dedicated `styler-ai/ProjectAtlas` source and no unrelated plugin depends on it:

```bash
codex plugin marketplace remove projectatlas
codex plugin marketplace add styler-ai/ProjectAtlas --ref <new-release-tag>
```

Installer and release tests can provide an already-built runtime without
downloading a release or mutating PATH: use `-RuntimePath <path-to-projectatlas>`
on PowerShell or `PROJECTATLAS_RUNTIME_PATH=<path-to-projectatlas>` with the
POSIX installer. The supplied binary is still verified through
`projectatlas --format json runtime-info`, including version pinning when
`PROJECTATLAS_VERSION` is set. Because this mode does not persist PATH, a stale
parent bare command is reported as requiring unlock/removal and an installer
rerun; restarting that parent alone cannot repair it.

Installer updates preserve project-local atlas state by default. They rewrite
generated MCP configs and managed runtime binaries, but they do not delete
`.projectatlas/projectatlas.db`, SQLite sidecars, token telemetry, approved
purposes, health resolutions, project config, or nonsource metadata. Use
`projectatlas reset-index --apply` only when you explicitly want local atlas
state removed.

Installers also prune verified stale ProjectAtlas shims from known user-local
locations such as Cargo and npm shim folders. Unknown PATH shadows are reported
with an actionable warning instead of being deleted automatically.

Installers also report obsolete `projectatlas` binaries or shims that remain on
PATH. Generated MCP configs use absolute, version-guarded runtime paths, but a
stale Python, npm, or Cargo shim can still affect bare `projectatlas` commands
in another shell until PATH order is fixed or the obsolete shim is removed.
The installer makes its own active process prefer the verified runtime on
Windows, Linux, and macOS; if a parent host process still cannot resolve the
bare command, follow its reported remedy: restart when the verified runtime was
persisted and resolves first in the effective fresh Machine-plus-User PATH, or
unlock/remove the stale command and rerun when persistence was skipped or a
Machine PATH entry still shadows it. Generated MCP configs remain usable through
their verified absolute runtime. On Windows, restart the environment-owning
launcher or terminal session before starting a new Codex or shell; restarting
only a child of an unchanged launcher can retain its stale process PATH.

When `codex` is available, installers also inspect the official
`projectatlas` Codex marketplace and `codex mcp get projectatlas --json`. If the
official marketplace is stale, the installer replaces that marketplace ref with
the runtime release tag and reinstalls the `projectatlas` Codex plugin. When
Codex exposes the installed plugin source path, the installer verifies the
ProjectAtlas skill artifact and manifest version; if the running host still has
older in-process skill metadata, restart the host after installation. If a
global Codex MCP server named `projectatlas` exists but points to a stale runtime
version or another project's DB/config, the installer removes and re-adds that
registry entry with the verified absolute runtime, current project database,
current config, and matching `--require-version`. On a first install it adds
the entry only after a well-formed `codex mcp list --json` confirms absence;
an ambiguous inventory leaves the registry unchanged. On Windows, the LocalAppData
stable mirror is repaired for bare `projectatlas` PATH use, but MCP configs and
Codex registry entries stay pinned to the verified runtime path. Set
`PROJECTATLAS_SKIP_CODEX_PLUGIN_UPDATE=1` only when a managed environment
intentionally owns the Codex ProjectAtlas plugin marketplace, and set
`PROJECTATLAS_SKIP_CODEX_MCP_REGISTRY_UPDATE=1` only when it intentionally owns
the global Codex MCP registry. These variables skip mutations only; they do not
make missing or stale plugin/registry state ready. Registry verification parses
the JSON transport, requires every contract field to have its expected type,
and accepts exactly one installed ProjectAtlas plugin plus one exact registry
entry. It requires the exact runtime command and complete ordered
`--require-version`, `--db`, optional `--config`, and final `mcp` arguments.
Only executable, database, and config path values use Windows path normalization,
so scalar or duplicate plugin results, non-string arguments, substrings,
reordered flags, another project's DB/config, and extra arguments remain
mismatches. A marketplace already pinned to the target release does not bypass
repair: the installer removes and re-adds the plugin when the current-ref skill
is missing or its digest is stale. After plugin/runtime updates, agents should
verify `codex plugin list --marketplace projectatlas --json` and
`codex mcp get projectatlas --json` or `codex mcp list`; stale entries should be
repaired by rerunning the ProjectAtlas installer instead of left for the next
Codex restart.

After plugin, runtime, generated-config, and registry checks pass, the installer
writes a small readiness receipt in user state (`%LOCALAPPDATA%/ProjectAtlas/state`
on Windows or `${XDG_STATE_HOME:-$HOME/.local/state}/projectatlas` on POSIX).
It binds the selected project, registered runtime, and installer-owned direct
CLI to SHA-256 hashes of the runtime, generated host config, and user Codex
config. On Windows the direct CLI can be the byte-identical stable mirror while
MCP remains pinned to the versioned runtime. Only the MCP name,
enabled state, transport type, command, and ordered arguments are retained;
MCP environment values are not copied. The read-only SessionStart hook checks
the receipt before invoking the exact runtime, then verifies database
root/schema binding. It never runs a PATH-resolved `codex` command or repairs
external state itself. Missing/stale receipts, PATH shadows, and a project
`.codex/config.toml` override report incomplete with the version-matched
installer command. A custom Codex profile, CLI `-c` override, managed policy,
or already-running host process can differ from this user-config proof; check
the effective host with `codex mcp get projectatlas --json` and restart the
environment-owning host where needed. Disabled/untrusted hooks require the
same explicit manual check and make no automatic readiness claim.

On Windows, a running obsolete MCP child can lock the stable LocalAppData
mirror. The installer takes one Windows process snapshot with a five-second
inspection bound and may hand off exactly one unambiguous stable-path process
whose complete command ends in `mcp`. Its observed parent must have an absolute
`codex.exe` image, matching absolute command identity, and a creation time no
later than the child's. Signature inspection
resolves the module-qualified
`Microsoft.PowerShell.Security\Get-AuthenticodeSignature` cmdlet from the trusted
`$PSHOME\Modules\Microsoft.PowerShell.Security` tree and rejects session command
shadowing. That cmdlet must report `Valid`, `SignatureType = Authenticode`, and
signer simple name `OpenAI OpCo, LLC`. Selection captures both complete process
identities plus the child and parent image digests.

Before selection, the installer reads each generated config once and binds its
semantic validation and SHA-256 to that same byte snapshot. Before invoking
retirement, it revalidates the target runtime digest, all three captured config
digests, the parent signature and digest, and late plugin/registry readiness.
Any drift returns
`replacement_readiness_changed`. Final reporting re-probes the target runtime
and rechecks all three config snapshots; uncertainty in that runtime/config
bundle keeps convergence partial, reports `runtime_mcp_configs_ready=false`, and suppresses integration-verified
claims. Bounded JSON probes likewise emit a valid payload only after their owned
process and temporary-file cleanup succeeds, so cleanup uncertainty becomes an
unready result instead of aborting the installer. The native helper then holds both process
handles while revalidating creation times, image paths, complete commands,
parent relationship, and both image digests; it terminates only the exact child.
A non-Codex, unsigned, wrong-signer, missing, current, inaccessible, ambiguous,
incomplete, changed, or unready identity preserves every process. Only an actual
no-such-process or observed child exit returns `exited`; the installer performs
one stable-mirror retry only after that actual exit or exact child retirement.
The Codex parent is never terminated. A failed post-retirement retry reports
`retry_failed` and preserves the versioned runtime plus project-local configs;
any bundle that cannot be reverified is reported unready with rerun guidance.

When the stable mirror stays locked but the versioned runtime and generated
configs remain verified, final output names the captured stale bare-command
path and its observed version (or `unavailable`), the verified absolute runtime
and target version, and whether restarting the environment-owning host can
repair command resolution. Use the emitted absolute runtime command until the
lock owner exits or releases the mirror, then rerun the emitted installer
command. From the reported project root, require both the bare-command
version gate and `projectatlas --require-version <target> token --view tui`
before declaring convergence. Restart never makes the locked mirror ready by
itself, and this recovery path adds no process-termination authority.

Local installer fixtures prove the selection, identity, readiness, failure, and
retry-reporting contracts, but do not prove the real Codex parent/child
lifecycle. Release acceptance for this handoff additionally requires an
installed-Codex exact-version test showing that the parent survives, the
obsolete child is replaced, and the target MCP server completes
initialization.

The installers verify Claude Code and OpenCode generated MCP configs after writing them. The checks
parse the generated JSON and require the verified runtime path, `--require-version`, selected DB
path, effective config path when present, and final `mcp` command; OpenCode also requires
`type = "local"`, `enabled = true`, and the project `cwd`. Claude Code/OpenCode do not currently
have a ProjectAtlas-managed marketplace/cache repair path in the installer, so convergence is
generated-config verification plus explicit restart guidance for any running host session that cached
older instructions. The installers also warn on stale official ProjectAtlas release URLs in
downstream `.github/workflows` files. These workflow-pin warnings are intentionally non-mutating:
update the workflow pin deliberately or keep the warning as an explicit migration decision.

Harness-specific config can also be generated directly:

```bash
projectatlas --format json --db .projectatlas/projectatlas.db mcp-config --harness codex
projectatlas --format json --db .projectatlas/projectatlas.db mcp-config --harness claude-code
projectatlas --format json --db .projectatlas/projectatlas.db mcp-config --harness opencode
```

OpenCode uses the generated `opencode.json` shape with `mcp.projectatlas.type = "local"` and a
command array. Claude Code uses a plugin-compatible `.mcp.json` shape under `mcpServers`; ProjectAtlas
does not rely on Claude Code `cwd` support because the generated arguments bind the absolute DB/config
paths.

Installer verification uses the stable runtime contract:

```bash
projectatlas --format json runtime-info
```

The response must identify project `ProjectAtlas`, major version 3 or newer, capability `mcp`, text format `TOON`,
and the expected release `version` when a plugin manifest or `PROJECTATLAS_VERSION` pins the runtime.

## MCP Tool Sequence

Prefer the version-matched `atlas` CLI for one exact checkout. Use MCP when registered aliases, compact session briefs/typed continuations, or cross-worktree federation are needed. The `projectatlas` examples below use the same command arguments as the short `atlas` forwarder.

- `atlas_worktree_list`, `atlas_worktree_add`, and `atlas_worktree_remove`: list existing structural worktrees, register one stable selector under a short alias, or final-sync and retire only that ProjectAtlas registration. They never manage Git lifecycle.
- Per-call `worktree`: select `main` or one registered worktree for normal concurrent calls without changing directory or process state. `atlas_set_project_path` and per-call `project_path` remain compatibility routes for an exact unregistered repository.
- `atlas_watch_once` or `atlas_scan`: refresh only when the selected index may be stale.
- `atlas_session_brief`: call once with the task and compact output, then follow its returned summary, search, relation, health, or slice request directly.
- `atlas_overview`, `atlas_folders`, and `atlas_files`: fallback when the brief is unavailable, returns no actionable candidate, or broad repository structure is itself the task.
- `atlas_file_summary`: read structured file facts and purpose state before opening source.
- `atlas_outline`: read compressed line-level context for a selected file.
- `atlas_symbols`: inspect functions/classes/methods/packages/dependencies.
- `atlas_symbol_relations`: inspect imports, calls, dependencies, and containment; pass an ordered `worktrees` list only for an explicit labelled read-only federation.
- `atlas_search`: search indexed files with filters and pagination.
- `atlas_slice`: fetch exact line or symbol source only after selection.
- `atlas_health`: find cleanup/refactor/DRY structure issues. Use `limit`, `start_index`, `category`, `severity`, `path_prefix`, `summary_only`, or `source_only` for large health surfaces.
- `atlas_watch_once`: bounded refresh after local file changes when no continuous watcher is running.
- `atlas_token_report`: report estimated token savings; `main` scope combines active and retired registered-worktree aggregates, while an exact alias remains local. Optionally pass one repository-relative `benchmark_results` artifact for validated publication evidence.
- `atlas_settings` and `atlas_watch_status`: diagnose runtime/index/cache state.
- `atlas_reset_index`: preview or clear local SQLite/cache files when the index is corrupt or intentionally being rebuilt.
- `atlas_strip_legacy_purpose`: remove migrated `.purpose` files when explicitly requested.
- `atlas_purpose_queue`: return the folder-first queue of missing, suggested, stale, and structural purpose work for agent curation.
- `atlas_purpose_set`: write agent-approved purpose metadata into SQLite.
- `atlas_purpose_review`: preview or apply a reviewed purpose batch into SQLite.
- `atlas_health_resolve`: mark an intentional deterministic health finding resolved with rationale.
- `atlas_init`: initialize ProjectAtlas files for first-time setup.
- `atlas_runtime_info`: inspect runtime identity and capabilities.
- `atlas_root` and `atlas_root_set`: inspect, verify, or bind project root identity.
- `atlas_config`: inspect effective scan, purpose, and exclusion policy.
- `atlas_ignore_list`, `atlas_ignore_init_gitignore`, `atlas_ignore_add`, and `atlas_ignore_remove`: manage the stricter ProjectAtlas manual ignore layer.
- `atlas_lint`: run structure, purpose, and untracked-file lint gates.
- `atlas_mcp_config`: generate harness MCP config with absolute runtime, DB, and config paths.
- `atlas_map`: return the current map; `json: true` also writes an adjacent JSON sidecar outside CI (or with `force: true`).

Reviewed CLI-only exceptions: `projectatlas mcp` starts the server process, continuous `projectatlas watch` needs a terminal/lifecycle contract, and `projectatlas token --view tui` renders a terminal dashboard. Use `atlas_watch_once`, `atlas_watch_status`, and `atlas_token_report` for MCP-safe equivalents.

For read-only reviews or diagnostics, set `PROJECTATLAS_NO_TELEMETRY=1` before running CLI commands or the MCP server.
This preserves normal atlas reads while preventing usage telemetry writes to `.projectatlas/projectatlas.db`.

## Relation navigation in 0.5.1

`atlas symbols relations --file src/lib.rs` and
`atlas_symbol_relations(file: "src/lib.rs")` now select detailed graph pages by
default: ten rows and 32 KiB encoded output. Select an exact file first; use an
optional exact symbol anchor to narrow it. Follow the returned continuation
unchanged. Returned rows, total knowledge, coverage and reached budgets are
separate facts; a bounded page does not imply the remaining graph is empty.

Explicit `--view analysis` / `view: "analysis"` keeps its established 50-row and
256-KiB defaults and opt-in profiles/modes. Larger detailed requests retain their
existing validated bounds.

Clients that need the compatibility array must explicitly select `legacy`.
Its omitted row limit remains 50; requests accept 1–200 rows, default to 32 KiB
and permit at most 256 KiB encoded output. The whole eligible array must fit:
additional rows, excess bytes or exhausted query work return narrowing guidance,
not a silently truncated array. Use detailed continuation for large results.
Zero bounds and unsupported graph selectors/traversal controls are errors.
File and substring filters retain their SQL LIKE `%`/`_` semantics, with at most
1,024 UTF-8 query bytes. Compatibility reads share 100,000 SQLite instructions,
a cooperative one-second query deadline and 1 MiB intermediate/decoded state;
smaller applicable caller limits take precedence. Output bytes include the final
CLI JSON/TOON payload or MCP selected-project/audit text wrapper.

For a worked example using call occurrences and exact source to plan a behavior-preserving port, see [Plan a COBOL-to-Rust migration with ProjectAtlas](cobol-to-rust-migration.md).

## When To Call What

| Situation | MCP route when needed | Equivalent CLI route (`atlas` preferred) |
| --- | --- | --- |
| List and register an existing Git worktree | `atlas_worktree_list`, then `atlas_worktree_add` with its stable selector and a short alias | No CLI lifecycle equivalent; Git creates/manages the worktree and MCP registers only ProjectAtlas state |
| Route a registered worktree from the control checkout | Per-call `worktree` alias; use `main` for control | Run the CLI from the exact checkout when MCP is unavailable |
| Retire ProjectAtlas routing while retaining totals | `atlas_worktree_remove` with the alias | Preserve target files and use MCP for the catalog mutation |
| One MCP server may serve an unregistered repository | `atlas_set_project_path` or per-call `project_path` | `projectatlas --db <repo>/.projectatlas/projectatlas.db ...` |
| First-time ProjectAtlas setup | `atlas_init`; pass `worktree` for a registered target | `projectatlas init` from an unregistered exact root |
| Runtime identity and capabilities | `atlas_runtime_info` | `projectatlas --format json runtime-info` |
| Root diagnostics or binding | `atlas_root` with `verify` when needed, `atlas_root_set` | `projectatlas root show`, `projectatlas root verify`, `projectatlas root set <path>` |
| Start a non-trivial repo task | Refresh only if stale, then call `atlas_session_brief` once with `compact: true` and follow its returned call | Use the manual overview/folders/files funnel when session brief is unavailable |
| Choose the work area | `atlas_folders` | `projectatlas folders <query>` |
| Choose files inside a work area | `atlas_files` | `projectatlas files <query> --folder <path>` |
| Direct glob file discovery | `atlas_files` with `file_pattern` | `projectatlas files --file-pattern <glob>` |
| Need structured file facts | `atlas_file_summary` | `projectatlas summary <file> --limit <n>` |
| Need effective scan/config policy | `atlas_config` | `projectatlas config --print` |
| Manage manual ProjectAtlas ignores | `atlas_ignore_list`, `atlas_ignore_init_gitignore`, `atlas_ignore_add`, `atlas_ignore_remove` | `projectatlas ignore list`, `projectatlas ignore init-gitignore`, `projectatlas ignore add ...`, `projectatlas ignore remove ...` |
| Need compressed file context | `atlas_outline` | `projectatlas outline <file>` |
| Need functions/classes/methods/packages | `atlas_symbols` | `projectatlas symbols list --file <file>` |
| Need imports/calls/dependencies/containment | `atlas_symbol_relations`; add `worktrees` for explicit labelled federation | `projectatlas symbols relations --file <file>` |
| Need filtered text matches | `atlas_search` | `projectatlas search <pattern> --file-pattern <glob>` or `projectatlas search <pattern> --fuzzy --file-pattern <glob>` |
| Need exact source | `atlas_slice` | `projectatlas slice ...` or `projectatlas symbols slice ... --symbol-parent <parent>` |
| Files changed locally | `atlas_watch_once` | `projectatlas watch --once` |
| Long local editing session | `atlas_watch_status` for diagnostics | `projectatlas watch` |
| Planning cleanup/refactor/DRY work | `atlas_health` with filters/paging when needed | `projectatlas health-check --source-only --limit <n>` |
| Lint structure and purpose state | `atlas_lint` | `projectatlas lint --report-untracked --purpose-level low` |
| Curating missing or generated purposes | `atlas_purpose_queue`, then `atlas_purpose_set` or `atlas_purpose_review` | `projectatlas purpose queue --limit <n>`, then `projectatlas purpose set ...` or `projectatlas purpose review --from-file <json> --apply` |
| Intentional health conflict | `atlas_health_resolve` | `projectatlas health resolve ... --rationale <why>` |
| User asks for repository-wide saved tokens | `atlas_token_report` with `worktree: "main"` | `projectatlas token` from the control checkout |
| User asks for one worktree's exact local detail | `atlas_token_report` with that `worktree` alias | `projectatlas token` from the exact worktree |
| Compare the controlled navigation benchmark with live token context | `atlas_token_report` with repository-relative `benchmark_results` | `projectatlas token --benchmark-results <path>` |
| Human asks for a terminal token dashboard | `atlas_token_report` first for agent state | `projectatlas token --view tui` |
| Runtime/index diagnostics | `atlas_settings`, `atlas_watch_status`, `atlas_runtime_info` | `projectatlas settings`, `projectatlas watch-status`, `projectatlas runtime-info` |
| Generate harness MCP config | `atlas_mcp_config` | `projectatlas --format json --db .projectatlas/projectatlas.db mcp-config` |
| Read current AtlasMap | `atlas_map` | `projectatlas map` |
| Corrupt or intentionally discarded local index | `atlas_reset_index` dry-run first | `projectatlas reset-index --dry-run`, then `projectatlas reset-index --apply` |
| Migrating old `.purpose` files | `atlas_strip_legacy_purpose` dry-run first | `projectatlas strip-legacy-purpose --dry-run` |

Use Git's documented `GIT_CONFIG_GLOBAL=/dev/null` or
`GIT_CONFIG_SYSTEM=/dev/null` to disable that configuration level for an
isolated CLI or MCP process. The other level, default excludes and repository
ignore files retain their normal precedence. Start a new process with the
updated environment and run `atlas watch --once` or `atlas_watch_once` to
reconcile an existing index.

Case-insensitive literal, fuzzy and regex search uses locale-independent Unicode simple case folding while returning original source lines. Canonical normalization and multi-character folding (`ß` to `ss`) are not applied. Case-sensitive search preserves exact scalar distinctions; candidate acceleration must not discard Unicode equivalents.

Default sequence for single-checkout coding tasks (use the MCP column above when routed-worktree behavior is needed):

1. Bind the intended project and refresh if stale.
2. Call `atlas next <task>` once.
3. Follow its ranked file/folder recommendation with `atlas summary`, search, or relations as needed.
4. Continue from returned selectors without rediscovery.
5. Read the smallest exact slice.
6. Edit.
7. Run `atlas watch --once` for changed files; scan only on typed full-refresh guidance.
8. Run health/lint/tests.
9. Report tokens only when requested.

### Document search coverage and indexing errors

Lexical search counts matches in text from the current published index. When the
selection includes documentation, read `document_coverage` alongside
`total_is_complete`. A document can have an extraction gap even when search
reports zero matches over persisted text. Each gap names the repository-relative
path and its extraction reason. `checked` covers the full selected metadata
scope, `bounded` indicates a time, row, or output limit, and `unavailable` means
the current coverage check could not run. Narrow the path for a bounded result.
Source-only search omits the document coverage field.

When document admission or extraction prevents publication, the structured CLI
or synchronous MCP error includes `document_failure` with the affected path,
stage, and reason. CLI initialization exposes it under `scan` on failure.
An MCP background task exposes the detail in `atlas_task_status`. Its existing
bounded error string retains the reason and a useful path suffix for long paths.
A file-specific resource failure includes the parser limit when available.
Repair the identified input and refresh the selected index. A fatal failure
preserves the last valid publication.

### Token reporting and human TUI

Token savings estimate context that ProjectAtlas prevented the agent from wasting: wrong-folder exploration,
wrong-file opens, and unnecessary full-code reads avoided by the session-brief -> returned next call
-> exact-slice funnel. Agent and MCP surfaces stay structured TOON; Ratatui terminal charts belong only to the
explicit `projectatlas token --view tui` view.

The TUI captures one columns-by-rows viewport. The established overview uses the
full layout only at 80x50 or larger, and trends use it at 80x30 or larger; a
smaller width or height selects a priority-ordered compact Ratatui snapshot that
never emits more rows or columns than the captured viewport. The optional Atlas
preview is loaded only for a full overview at 190 columns or wider. For redirected
or test output, valid non-zero `COLUMNS` and `LINES` provide deterministic bounds;
invalid or zero values fall back to 140x50. Structured CLI and MCP token reports
are unchanged.

The default token report is a fast offline heuristic, not provider billing telemetry. It estimates emitted
ProjectAtlas payload text with `ceil(chars / 4)` and file-size baselines with `ceil(bytes / 4)`. Reports expose
bucket, baseline kind, confidence, accounting layer, provider, model, tokenizer backend, and accuracy labels so agents can separate
observed full-file compression from modeled navigation savings. Use `tokens_avoided` or `average_tokens_avoided` for the primary value: measured compression plus unchanged non-folder savings plus `floor(deduped aggregate directory-walk baseline / 2)`, minus the complete Atlas payload. `maximum_tokens_avoided` uses the same inputs but retains the full all-files directory-walk baseline. `average_policy` identifies this as a fixed 50% policy estimate, not a benchmark, provider counter, or measured Codex average. `estimated_saved` remains the legacy gross compatibility value. Local tokenizer calibration is explicit with `projectatlas token --tokenizer o200k_base` or `projectatlas token --tokenizer cl100k_base`; normal orientation and `atlas_token_report` must stay local and fast.

In a registered-worktree setup, control/main scope reports repository-wide totals: native control events, alias-routed MCP events recorded once with their worktree origin, and monotonically synchronized local aggregates from active and retired registrations. Hydration clears telemetry so a copied baseline cannot double count main history. Synchronization copies no raw per-session query/path detail and a stale retry cannot decrease or duplicate the accepted total. An exact worktree report stays local and labels the selected alias; the existing TUI receives the combined control overview without a new selector screen or layout change.

To attach the controlled v0.4 navigation benchmark to the existing overview,
pass its repository-relative path:

```bash
projectatlas token --benchmark-results docs/benchmarks/v0.4-agent-navigation-results.json
projectatlas --format json token --benchmark-results docs/benchmarks/v0.4-agent-navigation-results.json
```

The equivalent MCP request adds:

```json
{
  "benchmark_results": "docs/benchmarks/v0.4-agent-navigation-results.json"
}
```

The path is optional and applies only to token overviews, not trend reports.
The human TUI always remains the focused live token-impact dashboard and
reserves no space for release or plain-control comparisons. Supplying a
benchmark path populates only the structured CLI JSON/TOON and MCP report; even
an explicit `--view tui --benchmark-results <path>` combination leaves the
human layout and all non-clock cells unchanged.
ProjectAtlas accepts only a direct regular file below the selected project root
and reads at most 8 MiB. No path yields `unavailable`; safe read/decode failures
yield `failed`; a decoded but unsupported contract yields `incompatible`;
retained unmatched failures yield `partial`; and fully matched evidence yields
`compatible`. Absolute, parent-escaping, symlink, reparse-point, and non-file
paths are rejected at the request boundary.

The comparison is read-only publication evidence. It is attached once as
`TokenOverview.agent_efficiency` and rendered identically by CLI JSON/TOON and
`atlas_token_report`; the Ratatui overview never renders it. The benchmark is
never written to SQLite, added to live `tokens_avoided` or file-read estimates,
or cached.
Provider token counters remain descriptive-only; capability rows report calls
and emitted bytes without claiming per-tool token causality.

Read-avoidance counters are also local workflow estimates. Observed
summary/outline/slice replacements are stronger evidence than search-modeled
file reads avoided; aggregate bucket-only reports must stay `not_recorded`
instead of inventing whole-file-read counts.

The TUI keeps the observed summary/slice and search-modeled file-read sources as
separate proportional bars rather than adding standalone bar panels. Average
tokens avoided remains the dominant hero; complete average and maximum
without-minus-with equations are stacked directly below it.
Broad folder walks and candidate files remain in the exact source ledger, but
only the folder-walk row receives the 50% average-policy adjustment. The ledger
and composition use the same persisted rows, counts, and token allocation.

For freshness, treat `projectatlas watch` as the steady-state updater for local editing sessions. Line slices
validate against SQLite and then read the current file from disk. Symbol slices also read current disk content,
but their line ranges come from the deep symbol index and should be kept fresh by the watcher or `atlas_watch_once`.

## Codex skills

ProjectAtlas ships public agent guidance through repository docs and the packaged plugin skill.
The packaged Codex plugin registers its read-only readiness command for root `SessionStart`
on startup, resume, clear, compaction and fork, and for `SubagentStart`. On those events, it checks the manifest
version and a safe readiness receipt against the installed package guidance and skill asset hashes.
When that package check passes, it prints the package-bound routing reminder and skill path. Project
readiness remains incomplete until the separate project-root, runtime, database, generated config,
and Codex registration checks pass; the hook does not run Atlas commands during this check. Missing
or invalid receipts, or damaged package assets, suppress the guidance and path. The subagent event
reuses the same package-bound scripts and instructions; it does not initialize, scan, or rebind
project state.
A [fork](https://learn.chatgpt.com/docs/hooks) starts a separate thread. Recover the exact checkout and assignment before reading or publishing. A fork inherits no steering permission.

The packaged Windows command explicitly
uses the Windows PowerShell executable under `SystemRoot`; it does not resolve a bare executable from
the session directory. This command requires PowerShell interpretation. When the hook is launched
through CMD, it does not provide automatic guidance; read the installed skill manually.

Native Windows proof with Codex 0.162.1 observed package guidance, complete installed skill and
CLI-guide reads, and correctly rooted navigation for a parent and two subagents at startup. The
parent also recovered after manual compaction and an observed automatic compaction. In two tested
child recovery sequences, each subagent reread the complete skill and CLI guide, selected its own
checkout, and completed CLI navigation after an observed compaction. These sequences verify the
explicit recovery path; they do not establish automatic reminder delivery after every subagent
compaction. With hooks explicitly disabled or the `SessionStart` definition modified, native tests
observed no `SessionStart` guidance and completed the manual full-skill and CLI-guide reads and
correctly rooted navigation. The modified definition was restored exactly after the host closed;
a separate fresh host verified the original trusted handlers.

Codex's `PostCompact` event does not provide the additional developer-context output needed to refresh
an already-running subagent after compaction. After resuming without fresh guidance, re-read the complete version-matched
skill and reselect the checkout before another Atlas call; hook delivery alone does not prove the
skill was read.

For Memory Atlas, the packaged Codex readiness reminder directs the agent to read-only recovery through the skill. Codex CLI 0.174.0 documents root `SessionStart` and `SubagentStart` context. Use the same manual recovery when hooks are disabled, untrusted, or missing after child compaction. Worktree selection and the parent assignment still require explicit admission. [Codex hooks](https://learn.chatgpt.com/docs/hooks)

An isolated native Codex 0.174.0 run with a local model fixture received the packaged purpose and recovery guidance on both the parent and child requests. Separate runs verified that the guidance was absent when hooks were disabled or awaiting trust. Exact worktree selection and private assignment recovery are also verified through the normal CLI and MCP handoff.

Claude Code 2.1.201 provides a documented child identity and working directory at `SubagentStart`. The current ProjectAtlas package uses its generated MCP configuration and explicit recovery. [Claude Code hooks](https://code.claude.com/docs/en/hooks)

OpenCode 1.18.10 provides child session identifiers through ACP. ProjectAtlas uses its generated MCP configuration and explicit recovery. The installation does not infer a verified parent assignment from ACP state. [OpenCode ACP](https://opencode.ai/docs/cli/acp/#child-sessions)

The read-only database check verifies schema and selected-root binding without running a full
integrity scan on every event; `projectatlas root verify` remains the explicit integrity check. A
stale/missing layer reports `integration incomplete` with a versioned installer command; it never
repairs, initializes, scans, or rebinds anything itself. On POSIX, the hook uses `python3` or `jq`
to validate JSON; without either, it reports incomplete. Codex presents bundled hooks for review;
users must trust the current hook definition before it runs. Disabled or untrusted hooks cannot
establish readiness, so use the installed skill manually, then check
`projectatlas --format json runtime-info` and `codex mcp get projectatlas --json`. A fresh
child-process check does not prove an already-running Codex parent has refreshed its inherited PATH
or MCP child.
When no project boundary is found, the hook withholds a repair command instead of inferring the
filesystem or user-profile root; select the intended project directory explicitly first.
Personal workspace memory is local state and should stay ignored/untracked through `.gitignore`.

## Claude Code Plugin And OpenCode MCP Config

The ProjectAtlas plugin package includes:

- `.codex-plugin/plugin.json` for Codex plugin metadata.
- `hooks/hooks.json`, `hooks/agent-instructions.txt`, and platform readiness scripts for trusted,
  package-bound, read-only Codex SessionStart and SubagentStart guidance.
- `.claude-plugin/plugin.json` plus the root `skills/` folder for Claude Code plugin packaging.
- `opencode/opencode.json` as a disabled OpenCode MCP config template with absolute-path placeholders.
- Installer scripts that generate project-local Codex-compatible, Claude Code, and OpenCode config files after runtime verification.

The generated project-local files are the supported MCP registration path because they contain absolute runtime and project paths.
Checked-in templates must not be enabled with a bare `projectatlas` command.
The current ProjectAtlas release uses the generated project-local MCP config for OpenCode.
An installable `opencode plugin` package is separate distribution work.

## Lint and CI

ProjectAtlas `lint` should run in local and CI workflows to surface missing or unapproved SQLite purpose records.
`projectatlas map` and `atlas_map` return the current map without writing a TOON file. Existing legacy `.projectatlas/projectatlas.toon` files remain read-only purpose-import inputs; normal CI should not require a committed map diff.
