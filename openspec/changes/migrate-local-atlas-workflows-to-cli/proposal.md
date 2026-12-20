# Use short Atlas commands locally and retire the general ProjectAtlas MCP tool catalog

## Why

Codex, Claude Code, and the local ChatGPT/Codex workspace can run `atlas` directly. Agents already use the short CLI for navigation and Memory Atlas. Several parent-agent workflows still rely on ProjectAtlas MCP, which adds a second interface to install, configure, test, and maintain. Make the CLI sufficient for the full local workflow before retiring the **general-purpose ProjectAtlas MCP tool catalog**.

## What Changes

Compare a complete predecessor tool inventory to installed replacements before removal. Maintain a separate allowlist for host operations that actually require the Center profile. Reuse typed service results and existing transport. Preserve installer ownership records for rollback.

## Capabilities

- `atlas-cli-migration` adds requirements to use the installed short Atlas CLI without requiring MCP, including recovery and worktree routing.

## Impact

Required for **v0.6.0-rc2**. Use the published RC1 assets and installed inventory recorded in #493 as the migration baseline. Preserve task 2.5 and carry its outstanding npm proof into RC2 under #493. Start the inventory and the #859 cross-host test together. Reconcile OpenSpec ownership with #751 and #767 before migration. Complete replacement, regression and rollback checks before retiring legacy entry points. #857 verifies the final installed candidate.

Owner [#797](https://github.com/styler-ai/ProjectAtlas/issues/797) under #493. RC2 planning proposal. Ready for implementation after planning review and acceptance of the mapping. Implementation and installed verification remain open.

## Non-Goals

- The ChatGPT integration belongs to #823 and #859. It requires no general ProjectAtlas server.
- Changes to SQLite storage or a new workspace server just to mirror MCP transport behavior.
- Retiring other vendors’ MCP integrations, including Playwright MCP used for browser testing.
