## Context

#310, #314, and #388 are the accepted v0.6 implementation issues. #314 is directly blocked by #310 because its public adapters must target the accepted installed surface. #388 owns verified npm distribution; its native forwarding prerequisite #491 is already complete on main, so it has no outstanding direct blocker. #493 is the release-acceptance root and the direct native parent of every accepted child, is directly blocked by every child, and closes last. Later accepted milestone issues join the same hierarchy and blocker graph. Hierarchy expresses scope/progress; dependency edges express execution order.

The v0.6 release boundary is a packaged command-line product with CLI, MCP, generated host, plugin/skill, SQLite, installer, npm distribution, and hosted release contracts. Unit tests and schema/help inventories cannot prove their integration.

## Goals / Non-Goals

**Goals:**

- Maintain one visible native release hierarchy and an acyclic direct-blocker graph.
- Freeze and build one exact revision/artifact set only after all child issues and reviews are accepted.
- Safely execute every supported CLI command/nested command and MCP tool, including unchanged routes.
- Prove one installed workflow across #310, #314, and #388 positive, negative, failure, recovery, compatibility, privacy, concurrency, pressure, and platform boundaries.
- Independently read back prerelease and stable hosted truth and close #493 last.

**Non-goals:**

- Feature, bug, migration, or compatibility implementation.
- Duplicate owning tests or a second release/test framework.
- Unisolated mutation, direct stable publication, or carrying a confirmed defect as release-owned remediation.

## Decisions

Require [#880](https://github.com/styler-ai/ProjectAtlas/issues/880) and [installed language checks](../localize-center-interface/design.md) for RC2. A coding agent must review and refine every translation in context. Missing coverage, misleading wording or a language change that affects project state blocks publication.

For RC2, include [#878](https://github.com/styler-ai/ProjectAtlas/issues/878) in the release hierarchy. Before publication require the same installed candidate to pass [the task outcomes contract](../measure-agent-task-progress-and-outcomes/design.md), including live tasks beside Follow, Task Monitor in Agents & Tasks, timing, evidence-based model advice and visual review. Missing evidence must remain visible. Missing required verification blocks release.

### Native hierarchy and dependency graph have different jobs

#493 is the sole native parent for every other accepted `v0.6.0-00` issue. Each child has exactly one parent and #493 has none. Direct `blocked by` edges remain the execution authority: #310 has no blocker, #314 is blocked by #310, and every accepted child directly blocks #493. No duplicated children list is stored in OpenSpec; `release_issue` plus the graph issue keys imply the hierarchy.

### The release owner is feature-free

#493 may add or maintain acceptance harness/workflow proof, manifests, release metadata, and architecture documentation, but it SHALL NOT fix a product defect. A confirmed failure is returned to its owning sanitized IssueOps/OpenSpec issue, reviewed there, merged to `main`, and the complete candidate proof restarts on the new exact input.

### Public-surface regression executes behavior

The candidate manifest is derived from the installed runtime and accepted specs, then reconciled with CLI help/nested commands, MCP discovery schemas, aliases, generated hosts, formats, and compatibility fixtures. Every executable route is invoked safely. Mutating and administrative routes use disposable fixtures; deliberate removals must match #310. Root/worktree selection, freshness, JSON/TOON, stdout/stderr, exit/error schemas, source evidence, task status/cancellation, concurrency, and compatibility are all observable.

### Holistic proof uses the installed product

On every supported release OS/architecture tuple, the E2E begins from isolated homes/config/cache/repository state and exact candidate artifacts. It covers installation or upgrade, init, scan, purpose-led navigation, graph/source evidence, #388 verified npm installation/materialization/forwarding, #310 routing, #314 typed storage, conditional atomic writes, bounded recovery after resume/compaction, documented host-hook or manual fallback, pressure/conflict/privacy, failure recovery, uninstall, and compatible rollback. It never substitutes checkout binaries or a developer database.

On Linux, Windows, Intel macOS, and Apple Silicon, the installer runs the holistic worktree contract against the installed executable. The Memory Atlas phase writes reviewed project context through MCP and reads it through the CLI. It verifies a private checkpoint and an explicit shared handoff in the selected worktree. An independent SQLite writer lease exercises the installed CLI's bounded contention refusal. Competing conditional writes use the same observed revision and preserve one winner. A reduced fixture budget makes a completed assignment eligible for previewed compaction while protecting the active lane and current guidance. A fresh MCP process recovers the checkpoint and follows the shared-context continuation one row at a time. The release runs the same contract during the installer rehearsal and publication.

During the RC1 stable transition, the installer also verifies the staged npm tarball digest and native archive, installs with scripts disabled, and materializes the runtime explicitly. The npm shim writes to the migrated project. The installed plugin reads that write before npm uninstall and again after backup recovery. The packaged worktree contract exercises the same materialized executable with its own disposable worktrees. SQLite backs up the small stable and candidate databases into independent in-memory connections. The refusal checks compare database bytes and any nonempty WAL. An absent and a zero-length WAL carry the same persistent state.

### Prerelease and stable truth are independently read back

`v0.6.0-rc1` is a non-draft prerelease. Capture the current stable Latest tag at the candidate freeze and verify that it remains Latest through publication and readback. Readback independently verifies tag/revision, metadata, assets, checksums, installers, npm registry-package version/provenance/native-asset mapping, runtime/plugin/skill/MCP identity, and acceptance results. Any changed revision or artifact invalidates prior proof. Stable v0.6.0 repeats installed and hosted verification, including npm installation/materialization/forwarding and registry-package version/provenance/native-asset mapping, before Latest/downstream/milestone finalization.

## Risks / Trade-offs

- Inventory drift could hide an unchanged route. Mitigation: derive and reconcile independent CLI, MCP, host, compatibility, and accepted-spec inventories, then execute behavior.
- A release harness could become a feature worktree. Mitigation: return defects to owners and permit only acceptance/release proof in #493.
- Mutating routes could damage ambient state. Mitigation: isolated homes, roots, databases, registries, caches, hosts, exact cleanup, and typed refusal.
- Hosted workflow success could be mistaken for product truth. Mitigation: independent installed and hosted readback at RC and stable boundaries.

## Migration Plan

1. Land and accept #310.
2. Refresh/rebase #314 onto the accepted #310 baseline, then land and accept #314.
3. Land and accept independent #388 npm distribution. Add any later accepted v0.6 issue as a direct #493 child/blocker and recompute the graph.
4. Freeze one exact revision after every child/review is complete; run gates, full public-surface execution, and holistic installed E2E.
5. Publish/read back RC1 only with explicit authorization. Return blockers to owners and restart on any changed input.
6. Repeat proof for stable, verify Latest/downstream/milestone state, and close #493 last.

Rollback preserves the captured stable Latest release, retains failed candidates as prereleases, and refuses incompatible runtime/database/plugin/host state without mutation.

## Dependencies / Cross-Issue Impact

- Foundation wave: #310 has no direct blocker.
- Authored-context wave: #314 is blocked by #310 and lands its SQLite boundary before service/adapters.
- Independent distribution work: #388 has no outstanding direct blocker and owns verified npm installation/materialization/forwarding.
- Release-acceptance wave: #493 is blocked by #310, #314, #388, and every future accepted v0.6 child; it has no parent and closes last.
- #493 creates no SQLite schema. It consumes migration, query-plan, concurrency, backup/restore, privacy, and compatibility proof owned by #314 and installed-surface proof owned by #310, and verified npm distribution proof owned by #388.

## Open Questions

None.


## Language and refresh scope

Issue #563 remains a required direct child for ABAP, COBOL, Fortran, Ruby, and SQL navigation, the major-language audit including Python, and a representative legacy-to-Rust planning example. Issue #708 now belongs to 0.5.1 under #715 and covers complete indexing and refresh performance. Version 0.6.0 consumes that accepted indexing baseline and checks compatibility; #708 is no longer a child or blocker of #493.

## Observed evaluation scope

[The reviewed evaluation](../../../docs/benchmarks/v0.6-agent-navigation.md) completed tasks 24.1–24.4 of `complete-v050-release-readiness`. The inputs include #310 and #563 and the accepted corrections in #796, #802 and #808. All 18 pairs are accounted for. The evidence applies to the preregistered runtime and workload. Release acceptance consumes the result without repeating the campaign.

## RC1 package continuity

The release jobs use the same [CLI inventory](../../../crates/projectatlas-cli/tests/fixtures/cli-surfaces.json), MCP schema and behavior contracts, and isolated host fixtures on Linux x64, Windows x64, Intel macOS and Apple Silicon. On each platform, both rehearsal and publication run the [stable transition check](../../../.github/scripts/verify-current-stable-roundtrip.py) on that run’s verified RC1 executable. The check installs v0.5.1 and RC1, verifies the forwarder and host bindings, exercises migration and authored state, and proves backup recovery. A successful rehearsal alone cannot establish the identity of a later build. Keep v0.5.1 as GitHub Latest through independent hosted and npm readback.

## npm registry acceptance

The prerelease job publishes the tested npm tarball only after the GitHub release and all hosted installer checks pass. The job checks the tarball digest and release asset mapping and uses `next` for prereleases. GitHub creation and repair and the npm publish step require the same GitHub Latest tag captured during release verification. The GitHub upload guard preserves the native bytes expected by a previously published npm version. A retry verifies existing registry bytes and provenance and preserves an advanced `next` tag. Successful readback independently verifies the installed registry package and the signed release workflow and commit.

The first real registry publication requires an authorized npm maintainer credential in the main-only `npm-release` environment. Future prereleases can use npm trusted publishing tied to that workflow and environment. Stable promotion and npm `latest` belong to task 2.6.

### Architecture Steering Center admission

The complete Architecture Steering Center is the main deliverable of [v0.6.0-rc1](https://github.com/styler-ai/ProjectAtlas/milestone/41). #751 verifies specification and source links. #466 delivers the bounded graph browser shared by the Center. #767 integrates the five architecture diagrams, live per-agent activity, worktree switching, token savings and acknowledged direction. #818 keeps Memory Atlas recovery, architecture navigation and published handoffs current for parents and subagents. All four are direct children and blockers of #493. #819 extends bounded PDF indexing to larger tagged reports and directly blocks #493 before task 2.5. #820 bounds repeated agent startup instructions before RC1.

Before task 2.5, verify the installed Center on Linux, Windows, Intel macOS and Apple Silicon. Use real parent and child sessions, shared and separate worktrees, and a continuous browser walkthrough. Verify task updates, automatic remapping even for silent agents, missing and stale evidence, recovery, verified cross-view selection, source and documentation, telemetry scope and acknowledged direction. Require Playwright automation, a Playwright MCP walkthrough and independent code and visual review. Keep v0.5.1 as GitHub Latest through RC1. Repeat installed and hosted verification for stable in task 2.6.
