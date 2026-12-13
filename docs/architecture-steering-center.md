# Architecture Steering Center

Open Overview to see every admitted agent and subagent, their current task, state, and open-task count. Click an agent to open its task and assignment details. Follow a verified task or work focus into Architecture, then explore related source and documentation in the Code & Docs Graph. Token Savings is a separate view. The selected worktree and agent carry across navigation.

## Explore a local graph

Run `atlas center` from the exact indexed checkout. Open the full printed link in a browser on the same machine and keep it private. The link authorizes access to local project evidence. The session ends after an hour or when you stop the foreground process. To reconnect, open the printed link again.

Search for a path or purpose, select a result and choose a direction and depth. Select an edge to inspect its evidence and occurrence. Select a symbol to open its declaration. Use **Documentation backlinks** to find authored links to a file. Choose **List view** for a linear reading order. An empty page with a continuation can still have later matches.

Select **Find communities** on a file or symbol to see candidate groups from the current two-hop neighborhood. A group describes the admitted relationships in this checkout. It does not establish architectural ownership. Incomplete evidence or a failure to converge leaves membership unavailable. Choose a member to inspect its graph, then use **Back** to return to the analysis.

The graph shares the runtime’s source observer and reads one verified publication at a time. A changed publication invalidates any retained cursor. If the read-only browser reports pending files, run `atlas watch --once` in the same checkout and select the file again. A new checkout identity requires a new session. See the [performance protocol](design/architecture-steering/performance.md) for the frozen acceptance limits.

## Workspace design references

These workspace views show sample data from the clickable local design prototype. The independent screenshots describe layout and interaction intent. Packaged verification uses live task, source, telemetry, and steering evidence.

### Overview

![Agent overview with clickable rows, current tasks, worktrees and an open-task inspector](design/architecture-steering/workspace-overview.png)

### Architecture

![System architecture with a diagram switcher, active work and a linked platform boundary](design/architecture-steering/workspace-architecture.png)

<details>
<summary>Flow, UML, and platform views</summary>

![Checkpoint write flow with the currently active revision check highlighted](design/architecture-steering/workspace-architecture-flow.png)

![UML view with the matching storage boundary highlighted](design/architecture-steering/workspace-architecture-uml.png)

![Platform view linking Terraform infrastructure to Kubernetes resources and declaring its evidence scope](design/architecture-steering/workspace-architecture-platform.png)

</details>

### Code & Docs Graph

![Focused code and documentation graph with content filters, local depth, and clickable documentation backlinks](design/architecture-steering/workspace-code-docs.png)

### Token Savings

![Worktree token-savings estimates, timeline, observed compression and modeled navigation breakdown](design/architecture-steering/workspace-tokens.png)

The earlier [landscape](design/architecture-steering/enterprise-landscape.png), [system](design/architecture-steering/system-overview.png), [adapter flow](design/architecture-steering/component-detail.png), [shared checkpoint](design/architecture-steering/agent-checkpoint.png), and [graph](design/architecture-steering/code-graph.png) studies remain references for palette, scale, and detail hierarchy. Use the current visual references for navigation and view boundaries.

## Architecture navigation and activity

The app renders versioned structured views on its own interactive canvas. Mermaid remains an optional import format. The diagrams on this page document the design.

The following planning diagram describes the ownership boundaries. The authored catalog controls the views and their links. Current source evidence verifies a mapping. The viewer presents admitted activity over that map. Switch between System, Flow, Sequence, UML, and Platform without leaving Architecture. The overview brings the software and platform boundaries together through verified links.

```mermaid
flowchart LR
    Catalog["Authored view catalog"] --> Canvas["Architecture canvas"]
    Current["Current checkout source"] --> Mapping["Typed architecture mapping"]
    Infra["Terraform and Kubernetes declarations"] --> Mapping
    Mapping --> Canvas
    Canvas --> Detail["Linked detail view"]
    Detail --> Selector["Exact source selector"]
    Selector --> Evidence["ProjectAtlas source evidence"]
    Memory["Memory Atlas assignments"] --> Overlay["Activity projection"]
    Host["Supported host activity"] --> Overlay
    Worktree["Scoped worktree changes"] --> Overlay
    Catalog --> Overlay
    Evidence --> Overlay
    Overlay --> Canvas
    Overlay --> Overview["Agent overview and current tasks"]
    Evidence --> Graph["Code and documentation graph"]
    Telemetry["Scoped token report"] --> Savings["Token Savings"]
```

## Following live work in Architecture

Keep a compact list beside the diagram. Each agent row shows its task, checkout, last confirmed activity and map status. Two agents at the same component share a marker with a count that opens both names, tasks and verification times. The selected agent remains identifiable on the canvas. Select an agent in a different checkout to see that checkout’s map. Only Follow moves the camera automatically. A background refresh never changes the selected agent.

For example, a child is reviewing a file summary while the parent moves to another task. The child’s task can remain current even as a saved change makes its source link uncertain. Show **Change detected**, **Refreshing**, then **Verified** as evidence arrives. On failure show **Stale** with the last successful verification and reason. Show observed work counts only when the runtime supplies them. The inspector explains which source or catalog link changed. If the declaration disappears, keep the authored component visible and mark its binding missing. Do not follow a same-named declaration in a sibling checkout.

## Explicit steering delivery

A note has one destination. The inspector shows the selected agent, assignment and worktree before sending. A recipient acknowledgment changes state only when it matches the submitted direction.

```mermaid
sequenceDiagram
    actor Architect
    participant Viewer
    participant ProjectAtlas
    participant Inbox as Local inbox
    participant Agent as Bound recipient
    Architect->>Viewer: Preview direction for selected agent
    Viewer->>ProjectAtlas: Submit exact scope and request ID
    ProjectAtlas->>Inbox: Validate assignment and enqueue
    Agent->>Inbox: Request direction using bound identity
    alt Assignment and target are still current
        Inbox->>Inbox: Revalidate and commit first claim atomically
        Inbox-->>Agent: Return one direction ID and note
        alt Recipient confirms receipt
            Agent->>Inbox: Confirm receipt of the direction ID
            Inbox-->>ProjectAtlas: Record delivery
            Agent->>Inbox: Acknowledge the direction ID
            Inbox-->>ProjectAtlas: Record recipient acknowledgment
            ProjectAtlas-->>Viewer: Show acknowledgment
        else Receipt does not arrive
            Inbox-->>ProjectAtlas: Leave delivery unconfirmed
            ProjectAtlas-->>Viewer: Show unconfirmed delivery
            Agent->>Inbox: Retrieve the same direction ID
        end
    else Destination changed or became unavailable
        Inbox-->>ProjectAtlas: Refuse handoff
        ProjectAtlas-->>Viewer: Preserve draft and provide recovery
    end
```

## Browser acceptance fixture

The [structured browser fixture](design/architecture-steering/browser-fixture.json) records the view IDs, drill-down links and source selector the browser tests should load. Its data describes the test setup. The product catalog format will follow the accepted implementation. The diagrams below show the same views for design review.

Run the [native mapping check](design/architecture-steering/check_live_mapping.py) with a candidate executable and an existing local scratch directory. It creates two temporary Git worktrees at the same commit with different saved imports. It checks project identity, a changed dependency, an unchanged sibling, an identical save and a target rename and restoration without editing the importer. This covers the graph inputs only. The live browser checks below still require the installed viewer.

```bash
python3 docs/design/architecture-steering/check_live_mapping.py "$ATLAS_RUNTIME" "$SCRATCH_PARENT"
```

Run the source checks in two isolated ProjectAtlas checkouts. Open the first at the fixture's base revision. In the second, rename the `FileSummaryReport` declaration and its references to `RenamedFileSummaryReport`, commit the fixture change, and capture that checkout's revision before loading the same views. Bind source resolution to each checkout individually. The first should resolve `FileSummaryReport`. The second should report it missing.

### Application landscape

Select **ProjectAtlas** to open the system view. **Agent host** represents the application running the agents. **Worktree** represents the exact checkout each accepted request selects.

```mermaid
flowchart LR
    Host["Agent host"] --> Atlas["ProjectAtlas"]
    Atlas --> Worktree["Active worktree"]
```

### ProjectAtlas system

Select **Local MCP reader** to open the request flow. The CLI and MCP can both read the selected checkout. The request flow follows the stdio MCP route.

```mermaid
flowchart LR
    Agent["Coding agent"] --> Cli["Atlas CLI"]
    Agent --> Reader["Local MCP reader"]
    Cli --> Checkout["Selected checkout and local index"]
    Reader --> Checkout
```

### File summary flow

Select **Build file summary** to open the sequence view. The refusal branch stays visible in the flow alongside the successful route.

```mermaid
flowchart LR
    Request["File summary request"] --> Resolve["Resolve checkout and file"]
    Resolve --> Ready{"Target admitted and index current?"}
    Ready -->|Yes| Build["Build file summary"]
    Ready -->|No| Refusal["Report refusal and recovery"]
    Build --> Reply["Return TOON response"]
```

### File summary sequence

Select the report return message to inspect the type view. Check that the canvas preserves participant order, message direction and return arrows.

```mermaid
sequenceDiagram
    participant Agent
    participant Reader as Local MCP reader
    participant Summary as Summary service
    Agent->>Reader: Request a file summary for the selected checkout
    Reader->>Reader: Resolve the target and read current source
    Reader->>Summary: Build the selected file summary
    Summary-->>Reader: Return FileSummaryReport
    Reader-->>Agent: Return TOON response
```

### File summary types

Open `FileSummaryReport` at its declaration in [`crates/projectatlas-service/src/lib.rs`](../crates/projectatlas-service/src/lib.rs). The class view shows selected Rust fields and a usage relationship. The inspector explains that the MCP adapter resolves the request, delegates summary construction to the service, and renders the report for the agent.

```mermaid
classDiagram
    ProjectAtlasMcpServer ..> FileSummaryReport : renders
    class ProjectAtlasMcpServer {
        atlas_file_summary_response()
    }
    class FileSummaryReport {
        +String file_path
        +String source_status
        +usize symbol_count
    }
```

### Interaction checks

| Action | Expected result |
| --- | --- |
| Open the landscape, follow the linked views to `FileSummaryReport`, then go Back | The source opens on the pinned revision and exact symbol. Back restores the previous selection and zoom. |
| Switch to the second registered fixture checkout and open the same type | The authored type remains visible. Show the binding as unverified while the source check is pending, then report that the symbol is missing. Switching back to the first checkout restores the valid source binding. |
| Verify focus on the pinned checkout, hold a later source response and focus event, switch checkouts, then release both | The browser discards the old results. The historical item stays labeled and affected highlighting, Follow and steering stay unavailable until a matching assignment and verified source binding arrive. |
| Use the keyboard to select the same path from the canvas or its list | Both routes reach the same view and source. Focus stays on the selected item when the inspector opens. |
| Give a child agent the file summary assignment and report focus on the type | The system view marks **Local MCP reader** and the type view marks `FileSummaryReport`. The inspector shows the assignment revision and reported focus. A watcher edit in that checkout retains its own provenance. |
| Switch System, Flow, Sequence, UML and Platform | The selected checkout and agent carry across diagrams. Each view retains zoom and highlights only a verified linked target. |
| Open Platform from the system overview | Terraform modules and Kubernetes declarations open their exact sources. Declared and observed state carry separate evidence. An unresolved template or absent runtime feed stays visible. |
| Switch between the parent and child while the diagram is zoomed | The assignment and checkpoint change. The viewport stays fixed with Follow agent off. |
| Leave the viewer open in Follow agent while a real agent advances through multiple tasks and verified architecture locations | The current task, pending tasks, activity status and highlight update without clicks or a page reload. Turn Follow off and confirm data still advances while the camera stays put. Check source, documentation and token updates in their scoped views as evidence arrives. |
| Leave Architecture open with two agents on the same element and another in a sibling checkout. Change tasks without saving files. | Every row updates. Inspect both agents at the shared marker. Switch to the sibling and verify the source revision. Confirm no graph rebuild or camera jump from background activity. |
| Save an edit that changes a real dependency, then edit the catalog alone. Repeat a no-op save and publish from another process. | Verify the changed derived edge and its source, then the new binding. Confirm unchanged work is reused and another publisher is detected. Measure save-to-visible and task-to-highlight p50 and p95 separately. |
| Delay one refresh, save again, then exercise failure and recovery. | The older result cannot restore a stale highlight. Other checkouts advance. Record work counts, peak memory, database growth and recovery time with multiple tabs open. |
| Interrupt the live feed during that walkthrough and reconnect | The viewer shows when the data stopped advancing, then resumes from a verified snapshot for the same selected agent and checkout. Measure event-to-visible lag and recovery under concurrent activity. |
| Submit a note for the live child assignment and wait for its correlated response | The viewer distinguishes delivery from acknowledgment. Replaying the same request returns its recorded state. If the assignment changes before enqueue or after queueing but before first handoff, the viewer preserves the draft and the new assignee receives nothing. |

The source and keyboard checks use the pinned checkout and a local fixture revision. Exercise the live checks separately with a real parent and child in an installed supported host. Fixture activity can cover reconnect and rendering states without claiming host delivery.
