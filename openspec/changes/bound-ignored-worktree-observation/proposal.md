# Bound Center observer traversal and watch cost in ignored worktree directories

## Why

On the installed Linux RC1 package at 37c3b5a1 the primary checkout stayed in Reconciling or Verification unavailable for more than two minutes. Overview could not show the admitted worker. A linked checkout of the same commit showed the same assignment and a mapped marker within the first two-second observation.

## What Changes

Bound the cost of observer setup and reconciliation for excluded directory trees. Separate watcher registration from graph admission and expose actionable recovery if verification fails.

## Capabilities

- `checkout-observer-budget` adds requirements to bound traversal and watcher cost for excluded siblings while retaining included changes.

## Impact

Live Architecture Steering Center, saved-source observation and Follow.

Owner [#848](https://github.com/styler-ai/ProjectAtlas/issues/848) under #493. RC2 planning proposal. Ready for implementation after planning review and acceptance of the mapping. Implementation and installed verification remain open.

## Non-Goals

Do not exclude tracked sources or relax verification.
