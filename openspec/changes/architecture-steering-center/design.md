## Context

The home view is the architecture the team authored at system level: a landscape, system design, flow or UML view. The app renders its own interactive architecture canvas from a structured, versioned view. Mermaid import is optional. The browser owns typography, connectors, zoom, interaction and activity marks. A code graph answers a different question and is a companion view.

## Goals / Non-Goals

An architect can open the system view, find their bearings, follow a component to its next view, inspect source or an agent assignment, and send direction. Destination and result must be visible. Enterprise browsing uses explicitly registered domains and repository links. A single repository does not need enterprise metadata.

## Decisions

- A small versioned catalog selects the root view and maps stable view and element IDs to child views and source selectors. A binding keeps diagram identity and revision separate from the exact selected checkout lifecycle, source generation and typed source target. Evidence reflects the current saved checkout, including dirty source. If a target is missing or ambiguous, show the authored node and its unavailable mapping. Never join worktrees by display label.
- Each drill-down opens a focused view and keeps breadcrumbs and a back stack. Where domain and application models exist, they group related systems and applications. Lower levels can point to services, components, crates, flows, types, and code. Choose the next view from authored links, including when levels are skipped. Use the existing code graph as a separate evidence projection with search, local depth, relation filters, and backlinks.
- Use one inspectable canvas data contract with typed elements and edges. Use a repository-authored structured view as the first supported input. Support system and component relationships, flow actions and branches, ordered sequence messages, and type members and relationships. Optional format adapters, including a Mermaid flowchart importer, can map supported node and edge forms into the same representation after parser and renderer compatibility proof. Keep originals accessible in OpenSpec and GitHub. Escape labels and role descriptions. Treat diagram directives, embedded links and HTML as untrusted input.
- ProjectAtlas serves one explicitly opened local workspace. Reuse root bindings, read-only worktree routing and bounded source/graph queries. Start with a snapshot and stream only changes while the view is open. Reverify source and assignment bindings after a scope switch, assignment change, source publication, or stream gap. Keep the last coherent view labeled as historical while reloading. Suspend affected live highlighting, Follow and target-dependent sending until current evidence resolves. Discard delayed results whose scope, revision or stream position no longer matches the current subscription. After a gap, establish a new snapshot boundary before accepting events. Keep the viewport fixed unless the user enables Follow agent. Browser rendering and graph layout must not block request handling.
- Memory Atlas supplies the bounded #314 assignment projection for one admitted worktree and opens a published checkpoint only on request. The host supplies observed lifecycle and todos with provenance and age. Show unavailable when the supported host exposes no observation. A parent or operator admits each assignment. A cooperating agent reads and acknowledges messages through the local inbox using an independently bound host actor or a capability limited to that recipient and assignment. Keep that capability outside browser URLs, messages and logs. Prove the route with a real Codex main agent and subagent. Add direct host delivery after verifying its documented capability. A watcher reports worktree changes independently of agent authorship.
- Sending direction is a user action for one destination. Bind requests to the session, recipient, assignment revision, checkout lifecycle and verified architecture target. Check those bindings atomically with enqueue and the first recipient claim. A queued note is stored in the inbox. A claim or a sent response alone leaves delivery unconfirmed. Delivery requires a receipt from the bound recipient. An explicit correlated acknowledgment can also establish delivery. If a response is lost, the still-admitted recipient retrieves the same direction ID. Bind issued request IDs to the session and a bounded lifetime. Deduplicate identical requests until that expiry, reject reuse with different content, and refuse expired IDs even after their delivery records are removed. If an external host may have accepted a note before confirmation was lost, show Delivery unknown and require explicit recovery before retrying. ProjectAtlas never runs a shell command from direction text. Explicit links to GitHub open evidence; the workspace does not publish to GitHub.
- Use local packaged assets, an explicit loopback session, precise origin and host admission, and separate read and steering capabilities. Keep credentials, private checkpoints and message text outside unrelated views, logs and URLs. Closing the workspace ends the session. Multi-user remote hosting would require a separate design.

## Visual and interaction design

Use the clear lines, quiet petrol surfaces, readable type, restrained rounding and sparing warm orange of SwipingGale. Take the interaction cues from Obsidian's Graph and Local Graph: preview one neighborhood on hover or keyboard focus, dim unrelated edges, open a node on selection, and reveal one hop at a time in the local code graph. Keep the authored architecture as the opening canvas, composed with stable geometry and zoom-aware labels. Selection and live agent work use distinct marks. Flow, sequence and class views preserve their own notation. [Obsidian Graph view](https://obsidian.md/help/plugins/graph)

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
