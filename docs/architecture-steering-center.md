# Architecture Steering Center

Open the architecture overview the team authored. Select a system, component or flow step to open its next view. Continue until the evidence answers the question, then return to the same place in the overview.

![Home view with an authored system architecture and a selected component](design/architecture-steering/system-overview.png)

The details panel explains the selected boundary and shows its current work. You can switch to the assigned task or the agent's shared checkpoint without changing diagram focus.

![Concept for a component detail view showing an adapter flow and a draft note to an agent](design/architecture-steering/component-detail.png)

The simplified adapter flow in this concept illustrates navigation and inspection. Formal UML views will preserve their own notation. The three images use sample activity and relationships.

![Companion code graph showing a selected neighborhood and separate assignment, edit and review markers](design/architecture-steering/code-graph.png)

The visual direction draws on the spacing, petrol surfaces, and restrained orange of [SwipingGale](https://swipinggale.app/). Search, local neighborhoods, and zoom draw on [Obsidian’s Graph view](https://obsidian.md/help/plugins/graph).

## Architecture navigation and activity

The following planning diagram describes the ownership boundaries. The authored catalog controls the views and their links. Current source evidence verifies a mapping. The viewer presents admitted activity over that map.

```mermaid
flowchart LR
    Catalog["Authored view catalog"] --> Canvas["Architecture canvas"]
    Canvas --> Detail["Linked detail view"]
    Detail --> Selector["Exact source selector"]
    Selector --> Evidence["ProjectAtlas source evidence"]
    Memory["Memory Atlas assignments"] --> Overlay["Activity projection"]
    Host["Supported host activity"] --> Overlay
    Worktree["Scoped worktree changes"] --> Overlay
    Catalog --> Overlay
    Evidence --> Overlay
    Overlay --> Canvas
```

## Explicit steering delivery

A note has one destination. The inspector shows the selected agent, assignment and worktree before sending. A recipient acknowledgment changes state only when it matches the submitted direction.

```mermaid
sequenceDiagram
    actor Architect
    participant Viewer
    participant ProjectAtlas
    participant Host
    participant Agent
    Architect->>Viewer: Preview direction for selected agent
    Viewer->>ProjectAtlas: Submit direction with assignment revision
    alt Current assignment and supported host
        ProjectAtlas->>Host: Deliver one scoped direction
        Host->>Agent: Present direction
        Agent-->>Host: Acknowledge direction
        Host-->>ProjectAtlas: Return correlated acknowledgment
        ProjectAtlas-->>Viewer: Update delivery and acknowledgment
    else Destination changed or unavailable
        ProjectAtlas-->>Viewer: Preserve draft and provide recovery
    end
```

## Browser acceptance fixture

The [structured browser fixture](design/architecture-steering/browser-fixture.json) records the view IDs, drill-down links and source selector the browser tests should load. Its data describes the test setup. The product catalog format will follow the accepted implementation. The diagrams below show the same views for design review.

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
| Use the keyboard to select the same path from the canvas or its list | Both routes reach the same view and source. Focus stays on the selected item when the inspector opens. |
| Give a child agent the file summary assignment and report focus on the type | The system view marks **Local MCP reader** and the type view marks `FileSummaryReport`. The inspector shows the assignment revision and reported focus. A watcher edit in that checkout retains its own provenance. |
| Switch between the parent and child while the diagram is zoomed | The assignment and checkpoint change. The viewport stays fixed with Follow agent off. |
| Submit a note for the live child assignment and wait for its correlated response | The viewer distinguishes delivery from acknowledgment. Replaying the same request returns its recorded state. If the assignment changes before send, the viewer preserves the draft. |

The first three checks use the pinned checkout and a local fixture revision. Exercise the live checks separately with a real parent and child in an installed supported host. Fixture activity can cover reconnect and rendering states without claiming host delivery.
