## Why

ProjectAtlas already owns a typed, freshness-checked repository graph and a focused terminal view is planned, but humans also need a convenient browser-sized way to inspect a local neighborhood, backlinks, unresolved references, purposes, and exact source evidence. A bounded browser view can improve review and onboarding without creating a second graph product or source authority.

## What Changes

- Add a local read-only browser view over one captured ProjectAtlas generation.
- Start from an explicit file, symbol, community, or purpose focus with a small hop depth and hard node, edge, byte, deadline, and cancellation budgets.
- Reuse the existing service-owned traversal, typed relation filters, confidence, resolution, coverage, purposes, exact selectors, and continuation state.
- Show directional backlinks, unresolved and no-candidate documentation states, boundary edges, truncation, and stale-generation status.
- Serve a short-lived loopback session shared with the Steering Center.
- Escape all repository content, use a restrictive content-security policy, avoid remote assets, and never execute source or document content.
- Keep agent CLI/MCP navigation primary; the browser is an optional human projection.

## Capabilities

- `bounded-local-graph-browser`: focused repository graph inspection in a standard browser.
- `browser-to-exact-evidence`: safe repository-relative selectors that route back to existing summary, relation, and slice commands.

## Impact

The installed CLI serves the packaged browser assets. The existing graph service remains responsible for traversal, evidence and coverage. Browser checks use a locked Chromium test dependency. Users need only their installed Atlas executable and a local browser. Existing CLI and MCP selectors and database schemas remain compatible.

## Architecture Diagrams

- [Bounded graph read with purpose projection](https://github.com/styler-ai/ProjectAtlas/blob/main/docs/projectatlas-3-architecture.md#user-content-bounded-graph-read-with-purpose-projection)
- [MCP read communication sequence](https://github.com/styler-ai/ProjectAtlas/blob/main/docs/projectatlas-3-architecture.md#user-content-mcp-read-communication-sequence)

## Release Scope

Deliver the Code & Docs Graph for #767 in v0.6.0-rc1 under #493 after #751. Use available communities only when supported by verified service evidence. The browser view consumes the same service projection; it does not own partitioning, graph traversal, or persistence.

## Non-Goals

- Cloud hosting, remote access, collaboration, accounts, telemetry, or code upload.
- A long-running project daemon, global cross-repository graph, second graph database, persisted layout authority, or generic graph query language.
- A default whole-repository hairball, 3D visualization, source editor, wiki/vault export, or architecture-document replacement.
- New semantic/similarity edges merely to make the display dense.
- Active HTML from repository files, remote scripts/fonts/assets, or unrestricted file-system links.
