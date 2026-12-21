---
name: projectatlas
description: Use ProjectAtlas before broad source reads, preferring the installed short atlas CLI for an exact checkout and MCP for registered worktree routing, compact session briefs, or federated graph evidence.
---

# ProjectAtlas

For one checkout, prefer the installed, version-matched short `atlas` CLI. It forwards to `projectatlas`, which also works directly. Read [Short CLI command routing](references/short-cli.md) when choosing a command. Use MCP for shell-less hosts, compact briefs, registered worktrees, continuations and federation. Keep `atlas_task_status` and `atlas_task_cancel` in the originating session with the returned ID. TOON is the default.

Read-only review or CI smoke must set `PROJECTATLAS_NO_TELEMETRY=1`.

## Task Startup

At startup and after compaction, read this complete installed skill before Atlas calls. Every agent restores its exact selected project/worktree from its own live checkout, not another agent's remembered database binding. A hook reminder does not prove the skill was read. On Windows, the packaged automatic hook requires PowerShell; if Codex launches it through CMD, hooks are disabled or untrusted, or a resumed subagent has no fresh reminder after compaction, follow this recovery step manually before Atlas use.

After every compaction read repository continuity guidance and use Atlas to restore source ownership and architecture context. Recover the selected checkout's memory and narrow the startup query to the missing context. Every parent and subagent verifies its own root and assignment. Never rely on a remembered database binding.

1. Select the exact checkout. On first use there, run `atlas init` only if project-local state is absent; if an MCP read returns `init_required`, use its exact `atlas_init` next call. For a registered worktree that needs safe control-atlas hydration, use `atlas_init(worktree: "<alias>")`. Never choose a database filename or reuse another root's writable state. Every project root owns its own `.projectatlas/projectatlas.db`, config, generated host configs, and exact index. Do not substitute scan, symbol build, or hand-written MCP config for init.
2. For ordinary single-checkout work, run `atlas` from that checkout. For registered-worktree MCP use, keep the control checkout selected and pass `worktree` on each root-scoped call; for an unregistered root pass `project_path`. Use `atlas_set_project_path` only as a single-client process default. Never send both selectors.
3. Refresh only when needed: `atlas watch --once` for ordinary changed files, or `atlas_watch_once` on an MCP-routed worktree. Use `atlas scan` / `atlas_scan` only when an initialized project has no published index or typed guidance requires a full refresh. Never scan merely because a session started.
4. For a local CLI task, call `atlas next <task query>` once, follow its ranked file/folder recommendation, then use a bounded `atlas summary`, `atlas search`, or `atlas symbols relations` as needed. Use `atlas overview` and `atlas folders` before `atlas files` when broad structure is the question or `next` has no actionable candidate. For MCP-routed work, call `atlas_session_brief` once with `query`, the exact root selector, and `compact: true`; for a focused question start with `file_limit: 3`, `folder_limit: 3`, `blocker_limit: 1`, and `purpose_limit: 1`, then follow its typed next call.
   When the task has a content role, carry `content_selection: "source"`, `"documentation"`, or `"both"` on the returned files, search, summary, slice, symbol, and detailed-relation calls that expose it. Use `source` for ordinary implementation work, `documentation` for specification or guidance discovery, and `both` only when the task crosses the two. Omit the field only when the legacy candidate universe, including configuration/data and other text, is intentionally required.
5. For MCP, call a returned `atlas_file_summary` recommendation with `compact: true`; use full/default output only when complete totals or coverage state matter. For CLI, use `atlas summary <file>`.
6. Use a selected summary's direct caller/dependency facts without reconfirming them. Use outline or symbols only when summary context is insufficient. Use detailed relations when resolution, incompleteness, ambiguity, or an unshown path matters (`atlas symbols relations` locally, `atlas_symbol_relations` for MCP). Follow any MCP `next_call` unchanged; do not reconstruct its cursor.
7. Use `atlas slice` or `atlas symbols slice` locally, `atlas_slice` for MCP, for the smallest exact source range. Copy returned disambiguators rather than guessing a symbol line.
8. Stop once exact evidence answers the task. For external reachability, verify the owning module, re-export, package, or route boundary once; a public nested declaration alone is not proof, but do not repeat a boundary already established by a trusted export or exact declaration. Public exposure is not an inbound-caller question: use the trusted export or a bounded module/re-export declaration, not a relation query on the entrypoint.
9. For MCP, fall back to `atlas_overview` only when the brief is unavailable, has no actionable candidate, or broader structure is itself the task; then use `atlas_folders` before `atlas_files`.

`connections_truncated` describes the compact sample. It means more relationships exist, not that the selected next call is wrong. Use the returned detailed-relations call only when those additional relationships matter.

**Fresh existing index:** make no indexing call. For graph recovery, use `atlas symbols build` / `atlas_symbols_build` only when the projection is reported missing/stale/incomplete or explicitly requested. Use one-pass refreshes. Continuous watch is for deliberate ongoing use. Indexing has a shared cooperative deadline per refresh. A refusal preserves the last valid index. Check work and terminal state before retrying with an adequate budget.

When MCP `timeout_seconds` or CLI `watch` / `symbols build` `--timeout-seconds` is omitted, Atlas estimates work from existing inventory and discovery. Unknown work gets 1,800 seconds. A verified warm no-op gets a five-second base plus measured discovery work. Publication starts at 30 seconds plus source and verification work. Both are capped at 1,800 seconds. Explicit limits take precedence and clamp to 1,800 seconds. Zero and unrepresentable deadlines fail closed. Traversal, hashing, parsing and publication share the clock. Cooperative checks can exceed the requested wall time.

## Memory Atlas

Recover the selected checkout with `atlas memory read`, `atlas_memory` or opt-in `atlas_session_brief` recovery at startup, resume, or compaction. Read current required project-goal skills followed by current active-issue skills through the host's trusted registry. Recheck authored facts against their specification and source references when decisions or responsibilities change.

Skill resolution records the last authored assessment. Verify each applicable capability with the trusted registry. On `route_conflict`, compare both requirements with current authority before proceeding. Never choose by read order.

If recovery is empty, keep the same checkout and assignment. Use `atlas memory read --source` (or `"source":true` in the same request) to check guide candidates. Resolve applicable instructions through the host before following task routes. An `indexed_candidate` is a possible entry point only. Verify its scope and contents. Use `atlas next <task>` for a discovery query or `atlas overview` without a task. On `navigation_limit`, inspect remaining assignment references and governing instructions directly. If registry access is missing, report unknown applicability. Never infer skill use from installation or save discovered prose automatically.

With `--source`, a mapped `navigation[].architecture` points to a verified view and element in `atlas.architecture.json`. Inspect the view in `atlas center` or read the catalog. Check the linked specification when present. Follow the exact source reference with `atlas summary`, then inbound callers on the exact `--symbol` and outbound file dependencies via `atlas symbols relations` as needed. Verify tests through resolved callers or scoped search and exact slices. An absent, unavailable, unresolved or ambiguous link leaves the ordinary graph route available. Narrow recovery on `output_limit`. Recheck changed conclusions against the current generation before recording them.

The parent owns assignment scope, constraints, and completion. Each agent owns its checkpoint under the current assignment revision. Reflect after a material decision, milestone, blocker, change of direction, or handoff. Use `atlas memory update` or `atlas_memory_update` with the observed scope revision. A checkpoint also carries the active assignment revision. Replace changed facts by stable key and retire outdated project guidance explicitly in the shared-context batch. Publish only the evidence needed for a shared handoff.

Use `atlas memory status` for capacity and revision state and `atlas memory validate` for deeper integrity checks. `atlas memory compact` previews reclaimable history. Apply cleanup against the preview's observed database sequence. Recovery stays read-only and routine successful maintenance stays quiet. Keep full project documents in their owning files and follow the current host and issue authorities for live tasks.

## Architecture checkpoints

For architecture work, recover the current assignment and run `atlas architecture pending` in the same checkout at a checkpoint or handoff. Follow the subject and path continuations separately. Inspect the proposal and history before assessing it. On a project with no model, identify the responsibility, callers, contracts and tests from the checkout. Explain the evidence and gaps before proposing a component or relationship. A file name or graph edge cannot establish intent.

Submit only within the assigned scope and current evidence revision. Claim once before assessing. If ownership or evidence changes, compare your draft with a fresh inspection. Keep decisions and test attestations with their authorized reviewers. See the [command guide](references/short-cli.md) and [review workflow](https://github.com/styler-ai/ProjectAtlas/blob/main/docs/agent-integration.md#recover-and-submit-an-architecture-review). Recovery works with the Center closed and without hook delivery.

## Worktree MCP Workflow

Treat `main` as the reserved alias for the explicitly selected control atlas, not as a branch or directory name. The control checkout may itself be linked, live under `.worktrees`, or live anywhere else on the filesystem. ProjectAtlas discovers existing Git structure but never creates, switches, moves, prunes, or deletes a Git worktree or branch.

1. Use `atlas_worktree_list(include_retired: false)` from control. Copy a stable selector. Refuse ambiguous, invalid or lossy paths.
2. Register an existing checkout with `atlas_worktree_add(worktree: "<selector>", alias: "issue-430")`. This changes only the control catalog.
3. For an absent target use `atlas_init(worktree: "issue-430")`. Accept verified hydration or explicit ordinary-init fallback. Never copy a live DB.
4. Keep that alias on each call, e.g. `atlas_session_brief(worktree: "issue-430", compact: true)`. Honor typed recovery. Never bypass missing or replaced identity by switching to paths. Retire a stale registration before explicitly registering a replacement. `project_path` remains the compatibility route for unregistered and older workflows.
5. For a federated detailed or analysis request use `atlas_symbol_relations` with `worktrees: ["main", "issue-430"]` (two to eight, primary first, no legacy `roots`). Compare labelled results read-only. Never merge sibling graphs.
6. `atlas_token_report(worktree: "main")` includes control and active and retired aggregates, as does the control TUI without adding a worktree selector UI. A target report is local.
7. `atlas_worktree_remove(worktree: "issue-430")` retires only the alias, retains synchronized totals and leaves the checkout, Git registration, branch, files, `.projectatlas`, and SQLite database untouched.

## Bounded Relation Navigation

Ordinary `atlas symbols relations --file <path>` / `atlas_symbol_relations(file: "<path>")`
uses detailed pages: ten rows and 32 KiB encoded output. Supply an exact file,
optionally an exact symbol. Follow returned continuations unchanged; preserve
unknown totals, coverage and reached limits rather than treating a page as the
whole graph. Analysis stays explicit with its existing 50-row/256-KiB defaults.

Use explicit `--view legacy` / `view: "legacy"` only for complete small compatibility
arrays. Omitted legacy rows remain 50; valid requests are 1–200 rows, default
32 KiB and hard maximum 256 KiB output. Additional eligible rows, excess bytes
or query work refuse with detailed-navigation guidance. Legacy SQL/decode work is
bounded by 100,000 instructions, a cooperative one-second deadline and 1 MiB
intermediate state; query text is at most 1,024 UTF-8 bytes with existing LIKE
wildcard semantics. Tighter applicable caller limits win. Unsupported detailed
controls and zero/oversized bounds are errors; never increase a legacy limit to
try to fetch the whole graph.

## Classified Documentation Navigation

- Treat `classification` as a derived file role, not parser trust, purpose authority, or runtime truth. `documentation` is guidance; confirm implementation claims in current `source` summaries, symbols, or exact slices.
- Start with classified files or search. Use `source` for code-only work, `documentation` for docs-only discovery, and `both` when finding an explicit bridge. The closed selections exclude configuration/data, other text, and opaque rows; omission preserves the broader legacy behavior.
- Follow an explicit document bridge with `atlas_symbol_relations` using `view: "detailed"`, `relation: "documents"`, and the exact file or heading anchor. Outbound traversal moves from documentation to its validated repository target. Inbound traversal from source returns the same stored relation under the read-only `documented_by` view; no inverse fact is stored.
- Inspect parser provenance, coverage, completeness, resolution, and typed unresolved reason together with classification. Missing, ignored, outside-root, case-conflicting, unsupported, and non-static targets are evidence to narrow or repair the navigation request, never permission to guess.
- Submit the returned `next_call` unchanged. It preserves the exact file or heading selector, content selection, generation, and bounds; finish at current source evidence before making an implementation claim.

For a source file's dependencies and specifications, run both bounded requests from the same checkout.

```bash
atlas symbols relations --view detailed --file <source-path> --direction outbound --content-selection source --limit 10
atlas symbols relations --view detailed --file <source-path> --direction inbound --relation documents --content-selection both --include-occurrences --limit 10
```

With MCP, pass the same arguments in snake case to `atlas_symbol_relations` with the same exact root selector. For the reverse check, use the returned document file with `direction: "outbound"`, `relation: "documents"` and `content_selection: "both"`. Compare the canonical relation, occurrence span, checkout, generation and authored-purpose revision. Each endpoint owns its own approved purpose. Restart a stale cursor after a purpose edit. Continue truncated CLI pages with the exact returned `--cursor` and unchanged arguments. A filter can consume the edge budget before returning a row. Continue even an empty page when it is truncated and provides a cursor. A source-only page cannot establish whether a specification exists. Check the project's specification lifecycle and read the linked source before inferring which requirements apply. Examples, proposals and historical links can all appear in the same graph.

## Source and analysis

Current saved bytes govern, including dirty and non-Git trees. For public reachability, a reviewed purpose and nested `pub` declaration are selection evidence, not exposure proof. Check parser trust, coverage, resolution, reached limits and unknown totals. Fallback or partial evidence cannot rule out dynamic calls. Use bounded lexical search for exact candidates. Check searched files, bytes and truncation. Semantic and hybrid search require explicit selection and may be stale or unavailable.

Follow callers, dependencies and specification links from an exact anchor. For Git impact use `atlas symbols relations --view analysis --analysis-mode impact --vcs working-tree --file <file>`. This compares Git state. It cannot date an agent's observations. At milestones, after feedback and before handoff, check architecture, registries, exports and source for duplication or obsolete paths. Zero inbound rows alone cannot prove dead code. Reuse verified evidence while its inputs match. Check requirements against saved source and behavioral evidence. Report unknown specification authority and missing links explicitly. Record decisions, outcomes and remaining uncertainty in project continuity guidance.

Use `atlas_search` to narrow by file pattern, `atlas_symbols` for declarations and `atlas_slice` for exact ranges. For broad CLI discovery use `atlas overview`, then `atlas folders` before `atlas files`. Follow typed continuation and cancellation states. Use `atlas_map` only on request. It returns the map without a TOON file and writes a JSON sidecar only with explicit `json: true`.

For PDF and DOCX searches, inspect `document_coverage`. Even an exact zero match count can reflect incomplete extraction. Narrow the path when coverage was bounded. On `document_failure`, inspect its path and typed reason before retrying. Case-insensitive search uses simple Unicode folding without normalization or multi-character expansion.

## PHP Navigation

Use this profile only when the selected runtime's language capabilities report built-in PHP support and its version matches the installed plugin. Read the PHP row in the bundled [generated language-support reference](references/language-support.md) for capability and parser identities; do not infer support from the `.php` extension or a release label alone. Regenerate that reference with the existing `render_language_support` example when the registry changes; its bytes must match the repository's generated language-support document.

Check Composer roots, ignore policy and authored inputs. Use file, kind, parent and span to resolve duplicates. Distinguish Tree-sitter facts from fallback declarations. Inspect unresolved calls in source. Names, autoload rules, static includes, imports and conditional declarations cannot establish runtime dispatch, container binding, reflection or generated behavior.

## Purpose Curation

`folder_purpose` and `file_purpose` explain why a path exists; `content_summary` explains what is currently in it. Generated purposes remain `suggested` until an agent approves them. A purpose written through `atlas_purpose_set` or successfully applied through `atlas_purpose_review` becomes `approved`, `source: agent`, and `agent_reviewed: true` immediately; it is no longer a generated suggestion and needs no second approval pass. Approved purposes are durable authored responsibility: source, summary, symbol, graph, scan, and watcher changes do not demote them. Deleted/excluded paths leave purposes dormant; renames do not transfer approval.

When init, session brief, or `atlas_purpose_queue` returns an actionable `low`-scope handoff:

1. Keep the main task moving.
2. If the host supports bounded isolated subagents, partition a large queue into bounded, non-overlapping batches and delegate them to one or more agents at the lowest reliable reasoning and cost tier the host supports. Examples when available: Codex `gpt-5.6-luna` with `low` reasoning, or Claude Code `haiku`; otherwise use the host's lowest reliable equivalent as model names and availability change. Respect the host's subagent and ProjectAtlas worker budget, assign each path to exactly one curator, and curate folders before files whose responsibility depends on them. Otherwise process the queue in the main agent.
3. Give each curator only its queue rows and bounded summary/graph/outline/slice context.
4. Copy each batch's `task`, `work_key`, and `state_token` into `atlas_purpose_review`. Write only through `atlas_purpose_set` / `atlas_purpose_review` or their CLI equivalents; never edit SQLite. A successful agent write is already approved and agent-reviewed.
5. The queue handles missing and suggested purposes. Review an accepted purpose separately when your change affects that path's responsibility or a known inconsistency is reported.
6. Keep successful maintenance out of normal conversation. ProjectAtlas exposes the handoff; the Rust server does not spawn an agent.
7. Never expand automatic work to `medium` or `strict`.

Before handoff, check the purposes of files and folders whose responsibility your change affected. Inspect current source and graph evidence, then correct a genuinely repurposed path with `atlas purpose set` or `atlas_purpose_set`. Ordinary source freshness is handled by the normal incremental refresh. For missing/suggested rows, use the bounded queue, review, refresh, and rerun health/lint. Do not resolve a missing-purpose finding; fill the purpose. Use `atlas_health_resolve` only for an inspected deterministic conflict that is intentionally correct.

`atlas lint` defaults to `--purpose-level low`. Use `medium` only when all source files must be reviewed and `strict` only when every indexed file and folder must be reviewed.

## Root, Ignore, and Isolation Rules

- Run from the project root; the normal database is `<root>/.projectatlas/projectatlas.db`.

- Use `atlas_root` with `control_root` (or `projectatlas root status <path>`) for bounded mutation-free structural worktree status. A common manager with one active worktree may select it; zero or several active worktrees require an exact worktree path.

- Never route a path outside the selected root unless that addressed root is already indexed and explicitly selected.
- If the selected DB is incompatible or belongs to another project, do not reset, migrate, attach, merge, substitute, or fall back silently. Use typed recovery guidance or an explicit isolated DB.
- `.gitignore` is dynamically authoritative. ProjectAtlas manual ignores are a stricter atlas-only layer applied afterward.
- Use `atlas_ignore_list` before adding excludes. Use `atlas_ignore_init_gitignore` only when the project root genuinely lacks the needed `.gitignore`.
- Keep local agent/editor/cache state in `.gitignore`; do not encode personal tool folders as product invariants.
- Run `atlas_reset_index` as a dry run first and apply only when rebuilding derived state is acceptable.
- Remove legacy `.purpose` files only after scanning/importing and a successful `atlas_strip_legacy_purpose` dry run.

## Setup and Runtime Repair

After installing ProjectAtlas, read and follow this shipped skill before broad source reads. If the harness does not load plugin skills automatically, preserve the repository's existing guidance and add one durable pointer to the nearest harness instruction file: `AGENTS.md` for Codex, `CLAUDE.md` for Claude Code, or the host's equivalent. The pointer should tell future agents to use the installed/version-matched ProjectAtlas skill and MCP tools, run init only when project-local state is absent, and follow the skill's incremental freshness policy. Do not replace unrelated project instructions or paste a duplicate copy of the full skill.

For local CLI readiness, inspect the resolved short command first; use `atlas_runtime_info` for an MCP-routed host. The native-runtime diagnostic is:

`projectatlas --format json runtime-info`

The runtime must report MCP, SQLite, TOON, and a runtime `version` matching the selected plugin release. Verify the installed plugin version and shipped skill artifact separately through the installer and harness plugin inventory. If the runtime is missing or stale, resolve the installer from the installed, version-matched ProjectAtlas plugin root or a checked-out matching ProjectAtlas release, then pass the target project root separately:

- Windows: `& "<projectatlas-plugin-root>\scripts\install-runtime.ps1" -ProjectRoot "<target-project-root>"`
- Linux/macOS: `bash "<projectatlas-plugin-root>/scripts/install-runtime.sh" "<target-project-root>"`

The command path belongs to the ProjectAtlas plugin/release artifact; the working/project-root argument belongs to the repository being initialized. Do not assume an unrelated target repository contains `plugins/projectatlas/scripts`.

Prefer installer-generated absolute host configs:

- generic/Codex: `.projectatlas/projectatlas.mcp.json`
- Claude Code: `.projectatlas/projectatlas.claude.mcp.json`
- OpenCode: `.projectatlas/projectatlas.opencode.json`

After plugin/runtime updates, verify `codex plugin list --marketplace projectatlas --json` and `codex mcp get projectatlas` (or `codex mcp list`). Rerun the installer if the official plugin cache, skill, MCP registry, runtime version, DB/config binding, or downstream release pin is stale. Use `PROJECTATLAS_SKIP_CODEX_PLUGIN_UPDATE=1` or `PROJECTATLAS_SKIP_CODEX_MCP_REGISTRY_UPDATE=1` only in intentionally managed environments. A parent host may need restart; absolute generated configs remain authoritative.

For a stale official plugin snapshot, run `codex plugin marketplace upgrade projectatlas --json`, `codex plugin remove projectatlas --marketplace projectatlas`, `codex plugin add projectatlas --marketplace projectatlas`, then `codex plugin list --marketplace projectatlas --available --json`. If that source is pinned to an older release tag, replace only the dedicated `styler-ai/ProjectAtlas` source after confirming it has no unrelated consumers: `codex plugin marketplace remove projectatlas`, then `codex plugin marketplace add styler-ai/ProjectAtlas --ref <matching-release-tag>`.

MCP stdio uses newline-delimited JSON-RPC, not `Content-Length` framing.

## Token Reporting

Use `atlas_token_report` or `projectatlas token` when asked. Control/main scope combines native control events with monotonically synchronized aggregates for active and retired registrations; an explicit worktree alias remains exact to that origin and does not present sibling detail as local. Treat `tokens_avoided` as the compatibility alias for the primary `average_tokens_avoided`: measured compression plus unchanged non-folder savings plus 50% of the deduped aggregate folder-navigation baseline, minus the complete Atlas payload. `maximum_tokens_avoided` retains the all-files folder-scope calculation. Inspect `average_policy`; 50% is a fixed policy estimate, not a benchmark-derived Codex average or provider-billing value. Default accounting is offline `ceil(chars_or_bytes / 4)` heuristic. Distinguish observed summary/slice replacement from modeled navigation narrowing; inspect accounting layer, baseline, confidence, provider/model/backend, accuracy, origin synchronization, and detail-availability labels. Search-modeled file reads avoided are weaker than observed summary/slice replacements. Tokenizer calibration is explicit; normal reporting never calls network APIs.

## Repository Gates

For ProjectAtlas itself:

```bash
cargo fmt --check
cargo check --workspace --all-targets --all-features
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo test --doc --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features
cargo run -p projectatlas-cli -- lint --report-untracked
```

When an issue has OpenSpec tasks, keep exactly one visible `Implementation Tasks` section synchronized with its mapped local owner slice and exactly one canonical five-row `Acceptance and Review Tasks` section. Implementation tasks are live progress: check each row immediately after its behavior and required task-level proof pass, and reopen it immediately when review finds the implementation partial, resetting all acceptance/review rows. Keep acceptance unchecked until implementation is complete, then use a checked prefix. Every open mapped issue uses this current two-list contract; an already closed mapped issue is inert historical state and is not body-migrated or repeatedly task-validated. If an old issue is reopened, migrate its body to the current contract before work proceeds. Every open issue carries exactly one accepted `complexity:*` label, including unmapped backlog issues, without fabricating task fields. Use `(Implementation tasks: <task IDs>)` for open mapped pre-mortem mitigations, preserve existing implementation rows, and run the repository IssueOps checker before transitions. Pull-request validation resolves exactly one referenced owner, checks that open owner against live state, compares unrelated open slices with the accepted base, excludes closed unrelated history, and fails closed without ownership or base authority; `main` and release validation remain global and require native closed state for closure/release.

## References

- <https://github.com/styler-ai/ProjectAtlas>
- <https://styler-ai.github.io/ProjectAtlas/>
- `docs/projectatlas-3-architecture.md`
- `docs/agent-integration.md`
- `docs/format.md`
- `docs/workflow.md`
