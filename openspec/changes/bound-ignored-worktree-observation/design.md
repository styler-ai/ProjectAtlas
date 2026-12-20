# Bound Center observer traversal and watch cost in ignored worktree directories

## Goals / Non-Goals

The observer SHALL bound traversal and watcher cost for excluded siblings while retaining included changes.

Do not exclude tracked sources or relax verification.

## Decisions

Separate registration, descent, admission and invalidation. Respect tracked files and ignore exceptions. Measure registration count independently from physical directory contents and notification churn.

Implementers may adapt internal boundaries, command spelling and test harnesses to repository evidence. Record the reason and verify equivalent behavior. Escalate changes to authority, privacy, user-visible scope or acceptance criteria for review.

## Risks / Trade-offs

Over-pruning can miss newly included source. Exercise re-inclusion and parent ignore changes with a continuous browser session.

## Migration Plan

Capture the published RC1 failure in isolation, then rerun the same control and negative case against the installed candidate. Revert the affected change on regression and retain the evidence. Preserve existing project data.

## Dependencies / Cross-issue Impact

v0.6.0-rc2 candidate under #493. Coordinate with #847, which owns recovering the operator UI and reporting failures. This issue owns measuring and bounding directory traversal and watcher cost even when the UI reaches Current. Separate from #845's simulated participant lifetime.

Issue #848 supplies evidence to #493 through #857.

## Open Questions

None.

## Implementation and verification detail

## Reproduction steps

Use the published plugin, an initialized main checkout with roughly 98 Git worktrees below ignored /.worktrees/ and nested dependency directories. Admit an assignment with the packaged host adapter. Observe Overview with Playwright, compare a standalone linked checkout, and sample the Center process directory descriptors. Compare with and without ignored dependencies and with a clean browser output directory.

## Expected behavior

Unrelated excluded siblings should not prevent a verified current selection or consume a core continuously.

## Actual behavior

The primary API repeatedly returned HTTP 200 with a Reconciling checkout. The native process averaged over 80% of a core at two minutes. Open directories included ignored sibling node_modules. A separate watch --once after removing browser artifacts reported zero indexed and parsed. Both checkouts had 1,223 files. The traversal was observed directly. Isolate notification churn, directory registration and refresh work before attributing the full delay to one cause.

A separate single-host control used plain atlas center on the clean primary checkout after cleanup with 72 worktrees, no browser artifacts inside the checkout and one visible tab. The browser still showed Reconciling after 47 seconds. The process averaged 91.5% of one core at 47 seconds. Five directory samples 150 ms apart showed ignored worktree content, including sibling node_modules. A concurrent watch --once indexed and parsed zero files. This reproduces the delay without a second Center or activity reporting.

After retiring all 71 linked worktrees and moving their saved files outside the repository, Git and Atlas both reported only the primary checkout. With the same installed RC1, commit and primary database, watch --once indexed and parsed zero files. Three fresh plain Center processes reached Current in 933, 880 and 399 ms from Playwright navigation. Each showed seven System elements and all five view choices. The prior 72-worktree control was still reconciling after 47 seconds. This comparison removes both registrations and directory contents. Separate those variables in a regression test. Removing worktrees is not an acceptable product requirement.

## Acceptance criteria

Compare startup, steady CPU, watcher counts and marker latency at 0, 1 and 100 ignored siblings. Verify included edits, ignore changes, negations, branch changes, and sibling isolation. Retain stale-marker expiry and fail closed on uncertain freshness.
