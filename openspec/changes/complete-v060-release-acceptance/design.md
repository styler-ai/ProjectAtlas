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

### Native hierarchy and dependency graph have different jobs

#493 is the sole native parent for every other accepted `v0.6.0-00` issue. Each child has exactly one parent and #493 has none. Direct `blocked by` edges remain the execution authority: #310 has no blocker, #314 is blocked by #310, and #493 is blocked by #310, #314, and #388. No duplicated children list is stored in OpenSpec; `release_issue` plus the graph issue keys imply the hierarchy.

### The release owner is feature-free

#493 may add or maintain acceptance harness/workflow proof, manifests, release metadata, and architecture documentation, but it SHALL NOT fix a product defect. A confirmed failure is returned to its owning sanitized IssueOps/OpenSpec issue, reviewed there, merged to `main`, and the complete candidate proof restarts on the new exact input.

### Public-surface regression executes behavior

The candidate manifest is derived from the installed runtime and accepted specs, then reconciled with CLI help/nested commands, MCP discovery schemas, aliases, generated hosts, formats, and compatibility fixtures. Every executable route is invoked safely. Mutating and administrative routes use disposable fixtures; deliberate removals must match #310. Root/worktree selection, freshness, JSON/TOON, stdout/stderr, exit/error schemas, source evidence, task status/cancellation, concurrency, and compatibility are all observable.

### Holistic proof uses the installed product

On every supported release OS/architecture tuple, the E2E begins from isolated homes/config/cache/repository state and exact candidate artifacts. It covers installation or upgrade, init, scan, purpose-led navigation, graph/source evidence, #388 verified npm installation/materialization/forwarding, #310 routing, #314 typed storage, conditional atomic writes, bounded recovery after resume/compaction, documented host-hook or manual fallback, pressure/conflict/privacy, failure recovery, uninstall, and compatible rollback. It never substitutes checkout binaries or a developer database.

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

The deliberately deferred #490 evidence cycle is admitted through the existing #490 slice in `complete-v050-release-readiness`, with task IDs 24.1–24.4 re-scoped for v0.6 and every execution/review row unchecked. It has sole parent #493, directly blocks release acceptance, and is directly blocked by #310 and #563. Planning can proceed alongside product work; candidate execution uses the accepted prerequisites and freezes rules before observation. #493 verifies the accepted bounded result before its final candidate freeze without rerunning or owning the experiment. This adds no dependency to RC1 and does not serialize #314 or #388 behind evaluation work.
