# Short `atlas` CLI: function and trigger

Use `atlas` in the selected checkout. It forwards to `projectatlas`. For scripts use `--format json --require-version <expected>`. For read-only checks set `PROJECTATLAS_NO_TELEMETRY=1`. Stop on root, schema or freshness errors and follow [recovery guidance](../SKILL.md#task-startup).

| Command | Function; call when |
| --- | --- |
| `atlas init` | Create/verify project-local config, DB, initial index, and host configs; only for a root without initialized local state. |
| `atlas watch --once` | Incrementally refresh changed files after edits or an offline interval; do not run at every session start. |
| `atlas scan` | Full repository index refresh; only for a missing publication in an initialized project, explicit rebuild, or typed full-refresh guidance. |
| `atlas next <query>` | Start here for a task in one checkout. |
| `atlas overview` | Check indexed structure or recover when `next` has no candidate. |
| `atlas folders <query>` | Rank candidate work areas before files when ownership is unclear. |
| `atlas files [query]` | Rank files in the chosen folder, or use `--file-pattern` for bounded glob discovery. |
| `atlas summary <file>` | Get structured file responsibility, symbols, calls, and coverage after selecting a file. |
| `atlas outline <file>` | Get a compact selected-file outline when summary context is insufficient. |
| `atlas search <pattern>` | Search indexed text with optional file pattern, context, regex, or fuzzy mode; inspect completeness and truncation. |
| `atlas slice <file>` | Read an exact line or declaration range after selecting it; copy returned selectors. |
| `atlas symbols list` | Find declarations in a selected file or bounded query. |
| `atlas symbols relations` | Inspect anchored detailed pages (default ten rows/32 KiB), documentation bridges, or explicit analysis when a summary is insufficient; explicit legacy is a complete small array only. |
| `atlas symbols slice` | Read one exactly disambiguated declaration's current source. |
| `atlas symbols build` | Rebuild a missing/stale deep symbol projection only when typed guidance or an explicit request calls for it. |
| `atlas health` | Inspect filtered structural, purpose, or parser-coverage findings when planning repair/refactoring; `health-check` is the compatibility spelling. Use `atlas health resolve` only for an inspected, intentional deterministic conflict with a rationale; fill a missing purpose instead. |
| `atlas lint` | Run the project purpose/structure/untracked gate, normally `--report-untracked --purpose-level low`; broaden strictness only intentionally. |
| `atlas purpose queue` | Get bounded missing/suggested purpose work; use `purpose set` for an inspected correction and `purpose review` for an approved batch. |
| `atlas memory read` | Recover shared guidance, an assignment or handoff. |
| `atlas memory read --input - --source` | Send `{"scope":{"view":"agent","target":{"project_instance":"<project>","agent_instance":"<agent>","assignment":"<assignment>"}}}` on stdin with the assigned target. |
| `atlas architecture pending` | Page subjects and unmapped paths separately. On `refresh_required`, treat `last_confirmed` as historical and follow `next`. |
| `atlas architecture pending --worktree <alias>` | Compare a control review with one current sibling. Page by control subject using `--after`. |
| `atlas architecture overview`, `inspect`, `history` | Check the proposed model, scoped evidence, exceptions and earlier decisions before responding. |
| `atlas architecture compact --keep-days <days>` | Preview optional source metadata removal. Only the operator confirms the same limits with `--apply --preview-token <token>`. Decisions and receipts remain. |
| `atlas architecture tasks --input -` | Check OpenSpec progress by assignment target and revision. |
| `atlas architecture update --input -` | Propose, claim or assess at the current revision. Retry with identical ID and payload. |
| `atlas architecture confirm --input <file>` | Operator confirms a decision or observed checks in the terminal. |
| `atlas memory status` | Inspect authored memory capacity and revisions without loading record text. |
| `atlas memory update` | Write one explicit revision-conditional reflection when meaningful context changes. |
| `atlas memory validate` | Verify authored Memory Atlas integrity and retained accounting. |
| `atlas memory compact` | Preview eligible cleanup. Apply explicitly with the preview's token while its state and policy are current. |
| `atlas center` | Open the Center. Repeat `--worktree <alias>` for siblings. Use `--graph-only` for browsing or `--host-stdin` for live activity. Keep credentials and launch links private. |
| `atlas center inbox` | At a safe checkpoint, claim a question or instruction for this checkout using the host-issued private recipient binding. |
| `atlas center inbox --input -` | Confirm delivery, acknowledge or answer a claimed question. For an explicitly enabled Apply host, use `apply: true` with `claim`, then send the approved ID and digest with each step. Only a fresh `start` response with `permit: true` allows one attempt within host permissions. Never replay after a timeout. |
| `atlas center context --session <window>` | Read the granted selection. Check project and revision. Never request secrets in chat. |
| `atlas center navigate --session <window> --input -` | With permission, send `request_id`, `model`, `subject` and `revision` as JSON. Require `rendered: true`. Retry unchanged. |
| `atlas center embed --session <window>` | Host only. Serve the granted selection over MCP Apps stdio. |
| `atlas token` | Estimate usage locally or across registered worktrees. Use `--view tui` for the dashboard. |
| `atlas config --print` | Inspect effective scan and ignore policy before changing selection. |
| `atlas ignore list` | Inspect Atlas-only stricter exclusions; `ignore add/remove` changes them, `ignore init-gitignore` creates a missing Git ignore file only when needed. |
| `atlas root show` | Inspect selected root, DB, config, and runtime; `root status` checks Git-worktree structure, `root verify` checks binding, and `root set` explicitly rebinds. |
| `atlas settings` | Inspect local index and cache settings. |
| `atlas watch-status` | Check watcher availability/status; `atlas watch` runs a continuous foreground refresh loop for a deliberately managed session. |
| `atlas runtime-info` | Check executable, version and capabilities. |
| `atlas parity report` | Audit CLI/MCP intelligence parity for diagnostics or release/CI proof, not ordinary navigation. |
| `atlas mcp-config` | Print a host MCP config with absolute runtime paths when explicitly configuring a host; `atlas mcp` starts the stdio server and is not an orientation command. |
| `atlas snapshot export/import` | Move a portable derived-only graph snapshot when explicitly requested; validate identity and import preconditions first. |
| `atlas parser-pack status/verify/install/enable/update/disable/remove` | Inspect or explicitly manage the optional parser pack; never change it as a side effect of navigation. |
| `atlas map` | Return the complete current AtlasMap on stdout when explicitly requested; global `--format json` selects JSON, while map-local `--json` independently writes an adjacent JSON sidecar outside CI (or with `--force` in CI). Never generates a TOON file; not needed for normal navigation or lint. |
| `atlas strip-legacy-purpose` | Preview legacy `.purpose` cleanup first; apply only after migration has been verified. |
| `atlas reset-index` | Preview derived-index/cache removal first; apply only with explicit authority and preservation of authored state. |

For source dependencies plus specifications, use the [two directional requests](../SKILL.md#classified-documentation-navigation). The inbound request uses `--relation documents --content-selection both` to include document evidence.

For registered worktrees, hydration, compact briefs and federated relations, use the [MCP workflow](../SKILL.md#worktree-mcp-workflow).
