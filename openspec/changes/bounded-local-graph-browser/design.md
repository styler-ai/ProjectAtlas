## Context

The [service graph read](../../../docs/projectatlas-3-architecture.md#bounded-graph-read-with-purpose-projection) owns direction, purposes and coverage. The browser shares a session and inspector with the [Architecture Steering Center](../../../docs/architecture-steering-center.md). A static file could preserve a snapshot but cannot safely revalidate a changing checkout or a generation-bound continuation.

## Decisions

Use a short-lived loopback session with an unpredictable capability and no remote resources. Render repository strings as text. Admit only exact project-scoped evidence selectors. Stop serving on expiry or shutdown. The graph routes remain read-only. Steering actions are separately authorized under #767.

Resolve an explicit file or symbol in the selected checkout. Purpose and available community selections first resolve to a bounded list of verified anchors. Never invent community membership. Reuse typed graph pages and the same generation for a neighborhood. Surface partial and unresolved results with their reasons. On invalidation, discard outstanding pages and reconcile the anchor before requesting more.

Start with one hop and permit at most two. Limit a view to 50 nodes, 100 edges and 256 KiB serialized. Apply tighter service limits first. Stop within the underlying read deadline or a two-second request budget, whichever comes first. Cancel superseded work, keep one active neighborhood per view and never retain an unbounded page history. Test the service and browser together with the workloads and additional limits in #767.

## Rollout

Verify #751 first. Reconcile CLI, MCP and browser identities against the same checkout and revision. Package local assets with the native product. Retain all existing agent commands and graph storage. Removal requires no database migration. Only #493 can accept the resulting RC.
