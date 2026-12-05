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
