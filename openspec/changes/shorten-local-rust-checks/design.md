# Candidate checks and runner ownership

## Context

The [planner](../../../.github/scripts/affected-ci-proof.py) already binds each PR to an accepted base and exact head. The [hook](../../../.githooks/pre-push) also checks the entire branch. The five CLI end-to-end binaries took about 29 minutes locally on the final #864 push. Windows native smoke tests exercise selected scenarios with special settings and cannot stand in for all five binaries.

## Goals / Non-Goals

Reduce the time until a developer can open a PR. Retain all integration targets, supported platforms, privileged cases and release checks. No change to branch protection, dependency caches or release publishing.

## Decisions

- Keep validation, formatting, compilation, Clippy, unit and binary tests, documentation, short integration checks, the custom parser harness and Atlas checks local. For candidate branches, defer only the five `e2e_*` suites. Direct main pushes still run the complete workspace because a push alone does not start PR checks.
- Use the existing trusted test target list for Windows even when the platform matrix lacks a Windows entry. Run navigation independently of delivery, lifecycle, maintenance and worktrees. Their measured totals were roughly equal. Build once per selected group. Run each selected binary without a filter and require a positive test count. The Linux Rust job keeps the same targets. Keep the platform matrix for native, privileged and installed tests.
- Validate the grouping against the accepted selection before accepting the Windows result. Reject an empty required group, duplicates, omissions and unexpected execution. Keep the final base, head, event and job checks in the existing aggregate.
- Prepare Chromium on plugin rows immediately after Node setup. Preserve the package lock, time limit and Windows npm checks. Keep the installed exercise in the same job. Capture the native attribution test once and omit it from the overlapping broad run.
- Retain the current risk-based platform mapping. Portable changes use affected crates and contracts. Browser and installer changes need native host checks on all four systems. Mixed and unknown changes cannot remove coverage. Moving a test requires an identified consumer on a required job.

## Risks / Trade-offs

A branch can exist before a PR. The hook must report the outstanding suites. Separate Windows builds use additional runner time, so compare actual first and follow-up pushes with the [baseline](https://github.com/styler-ai/ProjectAtlas/actions/runs/50777878711). Measure the first failure or useful result, total wall time and runner minutes. Stop after the selected checks and real failure paths are verified.

## Migration Plan

This workflow change requires a full run with the accepted base planner. Check its selected and skipped jobs before merge. Revert the hook and workflow together if Windows verification fails to cover deferred work. No data migration is needed.

## Dependencies / Cross-Issue Impact

The planner and scheduling changes in #862 are merged. #865 has no open prerequisite. [#493](https://github.com/styler-ai/ProjectAtlas/issues/493) owns release verification. The [CI diagram](../../../docs/projectatlas-3-architecture.md#affected-ci-proof-routing-and-release-backstop) owns the job flow.

## Open Questions

None.
