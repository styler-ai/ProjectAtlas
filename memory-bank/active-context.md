# ProjectAtlas v0.6.0 RC2

## Release goal

Ship RC2 as one working release. Complete the original 14 issues and accepted additions, integrate the changes and verify the same candidate from a fresh install and an upgrade. Follow a real change from code to AtlasArchitect, agent review, a scoped decision and a verified result across windows. Exercise Codex CLI, the Codex app, local and embedded ChatGPT, Claude Code and OpenCode. Review V3 usability, accessibility, hooks, plugin installation and recovery. Remove duplicate rules and unnecessary moving parts. Finish with independent checks of the published prerelease and installed behavior.

## Current boundary

[RC1](https://github.com/styler-ai/ProjectAtlas/releases/tag/v0.6.0-rc1) is published. [RC1 development notes](rc1.md) describe that historical build. Keep v0.5.1 as GitHub Latest. [#493](https://github.com/styler-ai/ProjectAtlas/issues/493) owns the release and closes last.

[PR #861](https://github.com/styler-ai/ProjectAtlas/pull/861) merged the original 14 RC2 specifications and 106 OpenSpec tasks. All 14 issues joined [the release milestone](https://github.com/styler-ai/ProjectAtlas/milestone/41). [PR #863](https://github.com/styler-ai/ProjectAtlas/pull/863) updated [test selection](../docs/workflow.md) and required native checks to reject empty selections. Check [the issue map](../openspec/issue-map.json), each change and the live release hierarchy before moving a task. Capture the installed RC1 regressions before retiring any commands.

[#860](../openspec/changes/share-rust-review-and-freshness-services/design.md#operation-owners) merged the shared Rust and SQLite services. The Orders and Payments test verified a redirected decision and the corrected result in two windows and CLI history. The [Architecture Monitor](../openspec/changes/deliver-live-atlasarchitect-steering/design.md#4-architecture-monitor) is specified under #859. Its live charts and installed workflow remain open. Source evidence, agent assessment, architect decisions and verification have independent lifetimes. A passing test alone cannot accept intent. A reassigned agent cannot overwrite a current decision.

## Product decisions

- [#878](../openspec/changes/measure-agent-task-progress-and-outcomes/design.md) is required for RC2. Keep the selected agent’s live, foldable task list beside Follow in Architecture. Keep the all-agent overview and separate Task Monitor in Agents & Tasks. Show task timing and model advice only when the evidence supports them. Code & Docs Graph and Architecture Monitor remain distinct.

- An agent builds a proposal from code, documented contracts, decisions and tests even when the checkout has no prepared catalog. Rust verifies the references. Preserve uncertainty and the last confirmed map during reconciliation. Keep outstanding reviews recoverable with the Center closed.
- Use the existing Rust services and each checkout’s SQLite store. Share one web UI and keep selection, camera, inspector and drafts local to each window. [#797](../openspec/changes/migrate-local-atlas-workflows-to-cli/tasks.md) covers local commands. [#823](../openspec/changes/connect-atlasarchitect-to-desktop-and-embedded-hosts/tasks.md) covers explicit pairing and the restricted embedded profile.
- Use the [V3 mockup linked in #859](https://github.com/styler-ai/ProjectAtlas/issues/859) for interaction. Keep the map dominant. Show one activity count per component, details on demand and a clear distinction between selection and Follow. Track agents with Follow off. Use real events and evidence throughout. Preserve user-controlled themes and accessible keyboard navigation.
- Keep startup and recovery hooks read-only. Check each host’s real startup, resume, compaction, subagent and handoff behavior. Reuse normal commands at checkpoints. A missed hook must leave a path to recovery. A save or timer must never start model work.

## Local verification and remaining work

On Windows the [parser launcher](../docs/projectatlas-3-architecture.md#parser-launch-lifetime) owns its child from creation through shutdown. Use the shared [handle guard](../crates/projectatlas-core/src/process_creation.rs) when starting another child that inherits handles. The [outside observer](../crates/projectatlas-cli/src/parser_supervisor/windows_tests.rs) caught a leaked child and two open pipes before the fix. With the published RC1 pack inside a Windows job, [all three fault cases](../crates/projectatlas-cli/tests/optional_parser_worker_failure.rs) preserved the previous index. Repeat on the integrated candidate.

On Windows, RC1 missed a sibling usage event until a manual token report. Two Playwright windows using the development build saw the update within five seconds, before the CLI read. The terminal dashboard agreed. Losing the sibling showed partial coverage until recovery. The [worktree check](../docs/design/architecture-steering/check_worktrees.cjs) covers issue access, conditional reads, conflicting local progress and withdrawal. Keep temporary browser projects isolated from an enclosing Git checkout.

The [review walkthrough](../docs/design/architecture-steering/check_reviews.cjs) covers a project without a catalog and a lost decision receipt. With hooks disabled, Codex CLI identified the Orders to Payments relationship from the HTTP calls, contract and tests. The control worktree retained its exception. After a burst of saves in a sibling, the agent diagnosed and corrected a blank reference check. Both windows showed the verified decision. The local CLI recovered the history after shutdown. Two Codex desktop chats exercised an approved highlight and revocation, then a failed check, redirect, correction and verification. A local test host supplied the grants. Verify native host pairing separately.

With Atlas MCP and hooks disabled, Codex CLI received a rendered acknowledgment on a second display. Swapping worktrees retained their separate decisions and cameras. The Codex in-app browser also handled an approved highlight and revocation. The [embedded check](../docs/design/architecture-steering/embedded.cjs) uses a test host and the restricted stdio server. Keep that evidence separate from a real ChatGPT run.

Windows browser tests use private checkouts under the repository to keep unrelated system temporary files out of the selected source tree. A queued watcher event can still interrupt a review. Keep [#847](../openspec/changes/bound-center-reconciliation-and-recovery/tasks.md) open for real checkout behavior.

Use the [V3 reference](https://github.com/styler-ai/ProjectAtlas/issues/859) to keep selection actions in reach. At 884 × 884 the development inspector started below the screen. On a portrait monitor, long labels shrank into a single row. Distinguish checkouts even when both local aliases say `main`. On installed RC1, Follow left an open source preview on the previous file. A late preview could also open after selecting another node or About. Cover both transitions alongside the reading position checks in #853.

Finish the model and host integrations. [#857](../openspec/changes/verify-installed-rc2-architecture-workflows/tasks.md) requires one installed candidate across the actual hosts, browser, platforms and upgrade paths. Verify package contents, npm distribution, installation and the non-draft RC2 prerelease independently.
