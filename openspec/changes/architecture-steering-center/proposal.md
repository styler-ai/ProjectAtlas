## Why

An architect coordinating several agents needs to see where each assignment touches the system, inspect the evidence, and give direction without switching among terminal sessions, worktrees, issue pages, and diagrams.

## What Changes

- Open the local workspace at the agent Overview, with the system diagram one click away in Architecture. Switch among system, flow, sequence, UML and platform diagrams and drill down to exact sources. Map current code, documentation, Terraform and Kubernetes declarations with explicit evidence and coverage.
- Overlay current agent work with visible provenance. Inspect the selected agent's parent assignment, todos, worktree, GitHub issue, and shared Memory Atlas checkpoint.
- Keep Architecture current for every admitted agent. Refresh local mappings automatically from each worktree’s verified ProjectAtlas graph. Show agent focus and index freshness separately.
- Explain the purpose, pattern, rationale, and source evidence for the selected architectural boundary.
- Send a scoped architect instruction through a supported host route and show whether the intended agent acknowledged it.
- Reuse the repository graph projection for a separate, focusable code graph. Share selection and navigation with the authored views.

## Capabilities

### New Capabilities

- `architecture-steering-center`: hierarchical architecture browsing, source-linked activity, and explicit human direction.

## Impact

The complete Architecture Steering Center is the main deliverable of [v0.6.0-rc1](https://github.com/styler-ai/ProjectAtlas/milestone/41). #751 verifies specification and source links. #466 delivers the bounded graph browser shared by the Center. #767 integrates the five architecture diagrams, live per-agent activity, worktree switching, token savings and acknowledged direction. All three are direct children and blockers of #493.

## Non-Goals

Cloud hosting, remote agent execution, automatic rewriting or external publication of authored diagrams, private host transcript collection, runtime tracing from static edges, and enterprise portfolio management.
