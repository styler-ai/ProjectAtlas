# Use short Atlas commands locally and retire the general ProjectAtlas MCP tool catalog

## Goals / Non-Goals

Local workflows SHALL use the installed short Atlas CLI without requiring MCP, including recovery and worktree routing.

- The ChatGPT integration belongs to #823 and #859. It requires no general ProjectAtlas server.
- Changes to SQLite storage or a new workspace server just to mirror MCP transport behavior.
- Retiring other vendors’ MCP integrations, including Playwright MCP used for browser testing.

## Decisions

Compare a complete predecessor tool inventory to installed replacements before removal. Maintain a separate allowlist for host operations that actually require the Center profile. Reuse typed service results and existing transport. Preserve installer ownership records for rollback.

Implementers may adapt internal boundaries, command spelling and test harnesses to repository evidence. Record the reason and verify equivalent behavior. Escalate changes to authority, privacy, user-visible scope or acceptance criteria for review.

## Risks / Trade-offs

A command can look equivalent while losing selector identity, a continuation, or a recovery path. Exercise representative positive and failure cases against the predecessor and the installed CLI. An upgrade can remove unrelated host settings if ownership is inferred from a name alone. Test installer ownership, rollback, and preservation of user-managed settings against realistic predecessor configurations. Moving every wire operation verbatim can make the CLI harder to use. Check the command names and complete workflows in real local agent sessions before freezing the surface.

## Migration Plan

Inventory and prove the replacement first. Reconcile only installer-owned state and restore the prior verified configuration and binary if migration fails.

## Dependencies / Cross-issue Impact

Required for **v0.6.0-rc2**. Use the published RC1 assets and installed inventory recorded in #493 as the migration baseline. Preserve task 2.5 and carry its outstanding npm proof into RC2 under #493. Start the inventory and the #859 cross-host test together. Reconcile OpenSpec ownership with #751 and #767 before migration. Complete replacement, regression and rollback checks before retiring legacy entry points. #857 verifies the final installed candidate.

Issue #797 supplies evidence to #493 through #857.

## Open Questions

None.

## Implementation and verification detail

Audit the installed RC1 CLI and MCP inventories and record the CLI route for each user-facing workflow. Reuse an existing command when it delivers the same result. Add a short, descriptive command or flag where an actual workflow needs one. Record a disposition for each MCP-only operation so the inventory makes intentional removals visible.

| Workflow | Proposed CLI |
| --- | --- |
| See registered worktrees | `atlas worktree list` |
| Register or retire an Atlas alias for an existing Git worktree | `atlas worktree register <selector> --as <alias>` and `atlas worktree retire <alias>` |
| Route a command or initialize an absent index in an exact worktree | `atlas --worktree <alias> next <task>` and `atlas --worktree <alias> init` |
| Follow dependencies across registered worktrees | Extend `atlas symbols relations` with an ordered `--worktrees <aliases>` selector |
| Resume an agent’s work | Use `atlas next` and `atlas memory read`. Extend the existing commands if the compact brief provides recovery information those commands lack. |
| Check or cancel work that continues after a CLI invocation | Use the existing foreground commands and interrupt behavior where sufficient. Add `atlas task status` and `atlas task cancel` if a supported background workflow still needs a durable handle. |

Validate names in real agent sessions. Use the shared Rust services so CLI output preserves exact selectors, typed errors, bounds, continuations, source evidence, and JSON/TOON behavior. After the replacement workflows pass, retire only the legacy general-purpose entry points, registrations, generated configuration and obsolete guidance. Adapt the existing Rust MCP transport and registration code for the restricted Center profile. Reuse shared dependencies. Avoid a second server implementation. Give the Center profile a distinct installer identity and explicit opt-in. Never convert a legacy installation into authorization for a new host. Migrate installer-owned entries safely on upgrade. Preserve user-managed integrations and unrelated MCP servers.

### Capabilities

- Exact checkout selection, Atlas alias registration, safe hydration, and read-only cross-worktree navigation. Git owns worktree creation and deletion.
- Per-agent Memory Atlas checkpoints, parent-owned assignments, scoped handoffs, current index recovery, and repository/worktree token accounting.
- CLI-based host readiness, installation, upgrade, and removal. Reuse the same graph and worktree services for the Architecture Steering Center where it consumes these workflows.

#### Shared operations and review timing

#860 owns the shared Rust use cases. This issue owns their command routing and host guidance. Start with the installed command inventory. Extend existing commands before adding names. Proposed routes below describe workflows, not a requirement to add a new verb for every event.

| Moment | Command or integration | Required behavior |
| --- | --- | --- |
| Startup, resume, compaction, subagent admission | Existing readiness hook and skill, then `atlas next` and scoped memory reads | Keep readiness read-only. Offer compact references to relevant pending reviews. Bind the correct assignment and checkout. |
| Before changing a boundary | Existing relation impact queries and #859 architecture inspection | Retrieve intended constraints, affected APIs, prior decisions and verified evidence. Avoid repeating a full inventory. |
| Edits | Existing checkout observer and optional host hints | Coalesce file events. A host hook is a hint, never a second indexer or a model invocation. Retain the existing explicit refresh path when needed. |
| Material checkpoint or handoff | Proposed `atlas architecture pending` and scoped review request | Read dirty scopes and outstanding reviews. Offer `atlas opportunities review` for explicit scoped or project review. Requesting review does not certify completion or wake an idle agent. |
| Agent assessment | Proposed `atlas opportunities list`, `report` and `verify`, or equivalent shared commands | Reuse existing health findings and architecture updates. Supply stable ID, provenance, assignment, evidence references, expected revision and check results. Avoid parallel finding or memory records. |
| Usage and reporting | Existing eligible Atlas calls and `atlas token` | Reuse #860 accounting. No periodic CLI subprocess, model calculation or user command required to keep an open report current. |

Document supported hook events by host and version. Do not rely on complete tool coverage. At a safe checkpoint an agent can consume pending work without hooks. Avoid recursive hooks, repeated stop attempts and per-turn prompts when nothing relevant changed. Review outdated plugin guidance that still sends local agents to the retiring MCP catalog.

#### Interface boundaries

| Operation | Local route | AtlasArchitect MCP |
| --- | --- | --- |
| Indexing, general lint, alias administration, raw memory management and general code navigation | Short Atlas commands | Excluded |
| Architecture, evidence, decisions and findings | Headless Atlas commands | Scoped Center queries |
| Agent task, worktree and published handoff | Existing assignment, graph and memory queries | Authorized summaries only |
| Selection, navigation, Explain and reviewed steering | Named Center session or scoped request | Equivalent operations with the same permissions and checks |

Use `atlas` directly wherever a host can execute it, including ChatGPT Desktop local and worktree sessions. The right column is a permission ceiling. Register only the subset required by an embedded view or an authorized host without local command execution. Record the need for each tool and its equivalent CLI operation. Reuse existing Rust services and typed results. Match IDs, errors, evidence and revisions for shared operations. Keep the CLI broader. Never expose a shell or a generic command proxy through Center MCP.

### Architecture Diagrams

Update the interface diagram to show CLI ownership and the worktree diagram to show shared target selection, revalidation, private databases, and read-only graph traversal. [Interface strategy](https://github.com/styler-ai/ProjectAtlas/blob/main/docs/projectatlas-3-architecture.md#interface-strategy-core-first-cli-and-mcp-as-adapters) · [Worktree navigation](https://github.com/styler-ai/ProjectAtlas/blob/main/docs/projectatlas-3-architecture.md#classified-documentation-and-worktree-navigation)

### Affected surface

Agent workflow, CLI, ProjectAtlas MCP tools, plugin and installer, documentation, and token telemetry.

### Agent workflow

A parent agent starts in its control checkout, registers existing worktrees, and selects their aliases as needed. A subagent uses `atlas next`, summaries, graph queries, exact slices, and `atlas memory` from its assigned worktree. The parent can inspect relationships across worktrees and recover assignments and handoffs through the CLI.

### Acceptance criteria

- The disposition inventory covers every released MCP tool and shows the CLI entry point or reason for retirement. Help and agent guidance use the final short command names.
- With both the legacy server and Center MCP disabled, run real Codex and Claude Code sessions on a parent checkout and linked worktrees. Verify alias routing, hydration, cross-worktree graph paths, scoped memory and handoffs, refresh/recovery, cancellation where applicable, and token accounting. Include stale aliases, wrong roots, and simultaneous sibling activity.
- Verify a clean install and an upgrade from the MCP-enabled predecessor on the supported release platform matrix. Existing SQLite databases, project identities, approved purposes, checkpoints, aliases, and telemetry remain usable. User-managed host config stays intact. See the same CLI readiness from the local ChatGPT/Codex workspace.
- Audit the packaged binary, plugins, installers, hooks, and documentation for the retired general ProjectAtlas MCP surface. Require independent code review and installed CLI evidence before removing the compatibility entry points.
- Repeat with only AtlasArchitect MCP enabled. Exercise #859 selection, Explain and navigation from the same authorized worktree. Verify legacy tools are absent, opt-out restores CLI-only operation and upgrade or rollback preserves unrelated settings. Include a live predecessor process in #846. Keep regression evidence for #849, #854 and #858 under #857.
