## Context

The [service graph read](../../../docs/projectatlas-3-architecture.md#bounded-graph-read-with-purpose-projection) owns direction, purposes and coverage. The browser shares a session and inspector with the [Architecture Steering Center](../../../docs/architecture-steering-center.md). A static file could preserve a snapshot but cannot safely revalidate a changing checkout or a generation-bound continuation.

## Goals / Non-Goals

An architect can start from a known file or declaration, inspect a bounded neighborhood and verify the evidence behind each link. A human can reach the same source and documentation targets as an agent in the same checkout. Global layout, authored editing, remote hosting and a second graph index are outside this scope.

## Dependencies / Cross-Issue Impact

[Source-link acceptance](https://github.com/styler-ai/ProjectAtlas/pull/817) closed #751 on the tested tree at `681b3980`. The [implementation run](https://github.com/styler-ai/ProjectAtlas/actions/runs/49115173925) verified native CLI and MCP links on all four platforms. Use the [graph read diagram](../../../docs/projectatlas-3-architecture.md#bounded-graph-read-with-purpose-projection) to follow the evidence from one database snapshot to the service response.

#466 owns graph requests, evidence selection, the session and the graph inspector. #767 integrates the inspector into the live workspace, owns activity and steering, and refreshes the selected checkout. Its [acceptance fixture](../../../docs/design/architecture-steering/browser-fixture.json) supplies shared limits. #493 requires the combined installed workflow before publication. None of these consumers acquire authority to create graph facts through a browser read.

## Decisions

Use a short-lived loopback session with an unpredictable capability and no remote resources. Render repository strings as text. Admit only exact project-scoped evidence selectors. Stop serving on expiry or shutdown. The graph routes remain read-only. Steering actions are separately authorized under #767.

Resolve an explicit file or symbol in the selected checkout. Purpose and available community selections first resolve to a bounded list of verified anchors. Never invent community membership. Reuse typed graph pages and the same generation for a neighborhood. Surface partial and unresolved results with their reasons. On invalidation, discard outstanding pages and reconcile the anchor before requesting more.

Start with one hop and permit at most two. Limit a view to 50 nodes, 100 edges and 256 KiB serialized. Apply tighter service limits first. Stop within the underlying read deadline or a two-second request budget, whichever comes first. Cancel superseded work, keep one active neighborhood per view and never retain an unbounded page history. Test the service and browser together with the workloads and additional limits in #767.

## Risks / Trade-offs

A concurrent save can invalidate a page. An obsolete cursor or result is discarded even when that interrupts navigation. A high-degree node may exceed the display budget. Show why traversal stopped, preserve the anchor and offer narrower navigation. Source verification can cost more than drawing the neighborhood. Measure service and layout separately on both fixtures and compare write time with and without viewers.

## Open Questions

None.

## Migration Plan

Verify #751 first. Reconcile CLI, MCP and browser identities against the same checkout and revision. Package local assets with the native product. Retain all existing agent commands and graph storage. Removal requires no database migration. Only #493 can accept the resulting RC.

## Implementation boundaries

The foreground Center captures the selected database and project identity. Two session workers accept individual HTTP connections. Each owns at most one scoped read and shares the checkout’s source observer. A read may reuse a valid observed epoch. An observed delta returns refresh guidance and leaves publication to its owner. The stronger exact check remains in place for one-shot refresh admission. The graph and file routes never repair an index.

Search retains at most twelve classified results and a lookahead. A request selects one direction and at most two hops. The service examines at most 100 edges and retains at most 50 traversal nodes. A 24-row page also bounds unresolved endpoints on the canvas. The service fits its complete response, including the snapshot and continuation, to 256 KiB. Only one graph page is displayed. The browser retains at most twelve prior requests for Back. A revision mismatch invalidates both graph and source actions.

Cancellation is cooperative. A disconnected browser cancels the scoped control. The worker sends a deadline response before joining a timed-out read. The SQLite ranking guard interrupts query execution, and traversal retains its own controls. An operating-system file read already in progress must return before cleanup can finish. No thread is detached and no further result from that request can reach the browser. The timeout alone does not measure resource release. Check snapshot release with a concurrent writer and WAL checkpoint, then verify subsequent reads.

The graph uses local assets, a one-hour foreground lifetime, one canonical loopback origin and a session capability in the printed fragment. The page removes the fragment from history and keeps the capability only in memory. The browser does not open external graph targets. MCP evidence carries the selected checkout explicitly. See the [shared performance controls](../../../docs/design/architecture-steering/performance.md).

## Neighborhood verification

In the Linux installer workflow, Chromium ranked the approved purpose, opened a community from the verified two-hop service analysis and returned from a selected member. A Fortran import with two providers retained both ambiguity and partial coverage across the inspector, JSON CLI and MCP running from another root. Inconclusive membership gave no navigable group. On the 201-import fixture the second nonempty page matched the browser’s CLI and MCP selectors. Two pages supplied 48 distinct links before the explicit terminal limit. An intervening publication invalidated continuation history. These checks cover graph navigation. They do not establish combined workspace or platform acceptance.

## Session verification

The packaged Linux graph and fan-out checks covered keyboard navigation, safe label rendering, external and missing targets, stale publication and explicit limits. The session controls verified expiry, cancellation, SQLite checkpoint progress and subsequent worker reuse. The separate integrated #767 preview supplied checkout-switch coverage. Chromium compared graph and source identity for the same relative path across feature, main and feature again. Switching cleared previous history and a delayed source response did not replace the new selection. Repeat the combined check on the installed release matrix.

## Acceptance checks

The [local browser sequence](../../../docs/projectatlas-3-architecture.md#local-browser-session) connects the HTTP adapter to the observed checkout and existing graph service. The MCP sequence remains specific to agent requests. The [measurements](../../../docs/design/architecture-steering/performance.md#graph-cancellation-and-retention) cover both fixture sizes and separate the preliminary read deadline from completed runs. The combined live workspace and final release installers have separate gates.
