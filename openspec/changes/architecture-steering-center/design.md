## Context

The home view is the architecture the team authored at system level: a landscape, system design, flow or UML view. Mermaid is one possible authoring input. The browser owns presentation, so formats can share typography, connectors, zoom, interaction and activity marks. A code graph answers a different question and is a companion view.

## Goals / Non-Goals

An architect can open the system view, find their bearings, follow a component to its next view, inspect source or an agent assignment, and send direction. Destination and result must be visible. Enterprise browsing uses explicitly registered domains and repository links. A single repository does not need enterprise metadata.

## Decisions

- A small versioned catalog selects the root view and maps stable view and element IDs to child views and source selectors. A binding records repository and revision, diagram identity, and typed source target. If a target is missing or ambiguous, show the authored node and its unavailable mapping. Never join worktrees by display label.
- Each drill-down opens a focused view and keeps breadcrumbs and a back stack. Where domain and application models exist, they group related systems and applications. Lower levels can point to services, components, crates, flows, types, and code. Choose the next view from authored links, including when levels are skipped. Use the existing code graph as a separate evidence projection with search, local depth, relation filters, and backlinks.
- Use one inspectable canvas data contract with typed elements and edges. Use a repository-authored structured view as the first supported input. Support system and component relationships, flow actions and branches, ordered sequence messages, and type members and relationships. An admitted Mermaid flowchart adapter can import documented node and edge forms into the same representation after parser and renderer compatibility proof. Keep originals accessible in OpenSpec and GitHub. Escape labels and role descriptions. Treat diagram directives, embedded links and HTML as untrusted input.
- ProjectAtlas serves one explicitly opened local workspace. Reuse root bindings, read-only worktree routing and bounded source/graph queries. Start with a snapshot and stream only changes while the view is open. If event continuity is lost, reload the bounded snapshot. Keep the viewport fixed unless the user enables Follow agent. Browser rendering and graph layout must not block request handling.
- Memory Atlas stores admitted assignments, scoped agent-instance identities and shareable checkpoints under the revised #314 contract. The host owns agent execution. Show the parent assignment and task state. Read the chosen checkpoint only on request. For the first working route, a cooperating agent registers the assignment, reports its scope, reads its local instruction inbox through a typed Atlas command or tool, and acknowledges the selected instruction from that same agent instance. Prove this route with a real Codex main agent and subagent. Add direct host delivery only after verifying its documented capability. A worktree watcher reports observed file changes independently.
- Sending direction is a user action for one destination. Bind requests to the session, agent, assignment revision and target identity. Persist the request ID before exposing a direction in the local inbox. Retrying an identical request returns its recorded state, and reusing an ID with different content fails. Acknowledgment requires a correlated response from the bound agent instance. If an external host may have accepted delivery before confirmation was lost, show Delivery unknown and require explicit recovery before retrying. ProjectAtlas never runs a shell command from direction text. Explicit links to GitHub open evidence; the workspace does not publish to GitHub.
- Use local packaged assets, an explicit loopback session, precise origin and host admission, and separate read and steering capabilities. Keep credentials, private checkpoints and message text outside unrelated views, logs and URLs. Closing the workspace ends the session. Multi-user remote hosting would require a separate design.

## Visual and interaction design

Use the clear lines, quiet petrol surfaces, readable type, restrained rounding and sparing warm orange of SwipingGale. Use Obsidian's graph interactions as the reference for focus, neighborhoods, zoom, filter and backtracking. The authored architecture remains the default canvas. Match the visual quality of the graph when rendering flow, sequence and class diagrams.

The shell contains a thin navigation rail, search and one optional inspector. The inspector switches among architecture, assignment and Memory Atlas as needed. Selecting a node reveals its purpose, pattern and active work. Recent activity and steering appear on demand. A selected component, an observed edit, and a review target have different shapes and labels. Focus indicators, layout and contrast must work without color or motion. Preserve the viewport on fresh activity and give an explicit Fit control.

Use the concepts under `docs/design/architecture-steering/` to review hierarchy and visual direction. They contain sample state. Functional acceptance exercises real inputs and recipients.

## Risks / Trade-offs

Incorrect agent attribution or stale architecture bindings can misdirect review. Carry origin, worktree and revision through every update and reject ambiguity. Limit default view density to one useful level and require explicit expansion. During implementation measure fixture cardinality, response size, update age and browser frame behavior, then publish the tested limits with reproducible conditions.

## Migration Plan

Ship the viewer as an opt-in command. Existing repositories can use the separate code graph before they author a root view. Adoption adds a catalog and links in normal source control. The existing atlas remains authoritative for code and approved purposes. Publish the feature only after a real packaged walkthrough and review.

## Dependencies / Cross-Issue Impact

#314 must establish the assignment, identity, and checkpoint contracts before the agent view can use them. #767 owns the bounded graph projection it needs. Keep #466 as a later consumer for standalone browsing and share the projection rather than implementing a second one. Use explicit authored links and current source selectors for the initial mapping. #751 can add richer source relations without blocking that fallback. Reconcile this ownership with the native release graph before implementation.

## Open Questions

None.
