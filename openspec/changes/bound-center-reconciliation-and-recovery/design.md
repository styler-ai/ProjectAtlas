# Bound Center polling and explain recovery when Reconciling persists

## Goals / Non-Goals

Center clients SHALL bound retries and distinguish pending verification from a missing catalog.

No index reset, automatic trust of unverified content or change to the RC1 tag.

## Decisions

Trace invalidations against actual checkout and SQLite revisions. Coalesce equivalent pending reads and cap retry frequency with backoff and cancellation. Keep observer traversal costs separate under #848.

Implementers may adapt internal boundaries, command spelling and test harnesses to repository evidence. Record the reason and verify equivalent behavior. Escalate changes to authority, privacy, user-visible scope or acceptance criteria for review.

See [Checkout verification and recovery](../../../docs/architecture-steering-center.md#checkout-verification-and-recovery). The Rust observer owns verification. Waiting browsers reuse its bounded heartbeat. An ordinary parent modification can wait for the observer to classify it. Every decision still checks the exact frame and store. A later parent notification must never mask a real edit or lost event. No filesystem reads take place in the notification callback.

Initial reads and older clients remain immediate. A matching pending response can wait until the observer changes state, activity advances elsewhere or the existing deadline expires. Browsers back off to 800 ms when a busy or older host cannot hold requests. A standalone file search can make one fresh read on HTTP 408. This does not retry pinned queries, previews or decisions.

An open direction dialog follows the same verified checkout as the diagram. A paused or rejected preview retains the text and the in-memory key. Recovery never initiates a preview or send. A different assignment, session or model blocks use of the old draft. Receipt checks remain available for an uncertain send.

## Risks / Trade-offs

Small fixtures can hide the problem. Keep the populated Linux reproduction alongside isolated regression tests. Verify scope, freshness and private data isolation with independent review.

## Migration Plan

Capture the published RC1 failure in isolation, then rerun the same control and negative case against the installed candidate. Revert the affected change on regression and retain the evidence. Preserve existing project data.

## Dependencies / Cross-issue Impact

Planned for v0.6.0-rc2 under #493. Reproduce against v0.6.0-rc1 at 37c3b5a1 before implementation.

Issue #847 supplies evidence to #493 through #857.

## Open Questions

None.

## Published RC1 comparison

On Windows, the installed RC1 build opened the tracked 394-line catalog in a clean, populated checkout at `37c3b5a1`. Chromium recorded the workspace responses, their hold times and revisions. Each run sampled about six seconds after opening Architecture. CPU is native process time over elapsed sample time, where 100% is one logical core. The last two runs kept an initialized, idle MCP server open. Its CPU rounded to zero.

| Hosts | Tabs | Responses | Immediate Reconciling | First Current per tab | Center CPU per host |
| --- | --- | --- | --- | --- | --- |
| 1 | 1 | 23 | 18 | 1.32 s | 17% |
| 1 | 2 | 48 | 38 | 1.38 s, 1.40 s | 18% |
| 2 | 2 | 76 | 69 | 1.92 s, 3.10 s | 24%, 49% |

Every pending response reported zero hold time and no revision. All verified responses had the same revision prefix, `30bd5825fa71`. Every window reached seven cards and the catalog bytes stayed unchanged. This reproduced excessive polling. The installed Linux browser control uses a disposable Git repository populated from the entire committed source tree. It starts two independent hosts on the same checkout with 32 ignored linked worktrees and records time to a usable diagram and immediate pending replies per host. This exercises the reported topology without relying on or modifying an existing user checkout.

## Acceptance criteria

- Compare one and two hosts, single and multiple tabs, active idle MCP, many ignored worktrees and quiet controls. Measure time to Current, CPU and polling during failures.
- Require usable views on an unchanged, verified checkout. Preserve stale markers and recovery under real edits. Never suggest creating an existing catalog.
- Keep an unrelated sibling write from disrupting the current graph or moving keyboard focus. Recheck real root, source and ignore changes. Fail closed on ambiguous or lost notifications.
- On a graph-only connection, follow an external index publication with a first search and another edit. Verify a bounded result or a specific recovery action, and reject outdated evidence.
- Keep the review draft while verification is pending. Recheck its exact target on explicit retry. Never replay a decision.
- Check 20 successive import changes in two tabs on the large fixture. Separate invalidation, verified publication and drawing time. Compare immediate retries with the spaced workload in [the performance plan](../../../docs/design/architecture-steering/performance.md#matched-viewer-verification).
