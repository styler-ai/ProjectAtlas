# Bound Center polling and explain recovery when Reconciling persists

## Why

On Linux, open atlas center --host-stdin on the existing main checkout. With two Center hosts on the same checkout, the workspace alternated between Reconciling and Refresh required for more than 90 seconds. A four-second Playwright MCP sample returned 68 workspace replies reporting Reconciling with heldMs 0. No diagrams, assignments or graph were usable. Architecture suggested publishing a catalog even though atlas summary atlas.architecture.json read the tracked 394-line file. A single refresh indexed zero candidates in 0.31 seconds. The same code in a newly initialized linked worktree reached Current. #848 owns the cost of traversing ignored directories. This issue covers UI polling, diagnostics and recovery even when the underlying delay has a different cause.

## What Changes

Trace observer invalidation, Git metadata and ignored worktree events, SQLite commit notifications and the verified frame lifetime. Expose a safe reason and actionable recovery when verification cannot finish. Bound retries and distinguish a pending check from an absent catalog.

## Capabilities

- `center-reconciliation` adds requirements to bound retries and distinguish pending verification from a missing catalog.

## Impact

Installed ProjectAtlas on a populated checkout with a private SQLite database.

Owner [#847](https://github.com/styler-ai/ProjectAtlas/issues/847) under #493. RC2 planning proposal. Ready for implementation after planning review and acceptance of the mapping. Implementation and installed verification remain open.

## Non-Goals

No index reset, automatic trust of unverified content or change to the RC1 tag.
