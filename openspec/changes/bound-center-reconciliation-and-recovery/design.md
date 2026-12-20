# Bound Center polling and explain recovery when Reconciling persists

## Goals / Non-Goals

Center clients SHALL bound retries and distinguish pending verification from a missing catalog.

No index reset, automatic trust of unverified content or change to the RC1 tag.

## Decisions

Trace invalidations against actual checkout and SQLite revisions. Coalesce equivalent pending reads and cap retry frequency with backoff and cancellation. Keep observer traversal costs separate under #848.

Implementers may adapt internal boundaries, command spelling and test harnesses to repository evidence. Record the reason and verify equivalent behavior. Escalate changes to authority, privacy, user-visible scope or acceptance criteria for review.

## Risks / Trade-offs

Small fixtures can hide the problem. Keep the populated Linux reproduction alongside isolated regression tests. Verify scope, freshness and private data isolation with independent review.

## Migration Plan

Capture the published RC1 failure in isolation, then rerun the same control and negative case against the installed candidate. Revert the affected change on regression and retain the evidence. Preserve existing project data.

## Dependencies / Cross-issue Impact

Planned for v0.6.0-rc2 under #493. Reproduce against v0.6.0-rc1 at 37c3b5a1 before implementation.

Issue #847 supplies evidence to #493 through #857.

## Open Questions

None.

## Implementation and verification detail

## Acceptance criteria

- Compare one and two hosts, single and multiple tabs, active idle MCP, many ignored worktrees and quiet controls. Measure time to Current, CPU and polling during failures.
- Require usable views on an unchanged, verified checkout. Preserve stale markers and recovery under real edits. Never suggest creating an existing catalog.
