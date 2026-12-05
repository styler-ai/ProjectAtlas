## Why

An architect coordinating several agents needs to see where each assignment touches the system, inspect the evidence, and give direction without switching among terminal sessions, worktrees, issue pages, and diagrams.

## What Changes

- Open a local browser workspace at the project's authored architecture overview. Drill into linked views down to services, crates, files, classes, and symbols.
- Overlay current agent work with visible provenance. Inspect the selected agent's parent assignment, todos, worktree, GitHub issue, and shared Memory Atlas checkpoint.
- Explain the purpose, pattern, rationale, and source evidence for the selected architectural boundary.
- Send a scoped architect instruction through a supported host route and show whether the intended agent acknowledged it.
- Reuse the repository graph projection for a separate, focusable code graph. Share selection and navigation with the authored views.

## Capabilities

### New Capabilities

- `architecture-steering-center`: hierarchical architecture browsing, source-linked activity, and explicit human direction.

## Impact

Depends on Memory Atlas #314 and consumes the source and document selectors from ProjectAtlas. Coordinate with #466 on the browser graph projection and #751 on specification and source links. Target the next release roadmap after stable 0.5.1. Complete dependency and milestone admission before implementation.

## Non-Goals

Cloud hosting, remote agent execution, automatic diagram publication, private host transcript collection, runtime tracing from static edges, and enterprise portfolio management.
