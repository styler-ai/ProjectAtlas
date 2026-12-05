## Purpose

Give a software architect a focused view of the authored architecture, current agent work, and the evidence and controls needed to steer it.

## ADDED Requirements

### Requirement: The authored architecture is the home view

The workspace SHALL open the project's selected overview and allow progressive drill-down through explicit linked diagram elements. It SHALL preserve the selected element, breadcrumb and view history when moving between a diagram, code graph and source.

#### Scenario: An architect investigates a boundary
- **WHEN** an architect opens the workspace with a registered architecture overview
- **THEN** the overview is the primary canvas, and choosing a component, class or flow step opens its linked detailed view or source
- **AND** stepping back restores the previous focus and viewport

#### Scenario: A workspace covers more than one system
- **WHEN** a team explicitly registers a domain or system landscape with authorized project links
- **THEN** the architect can open one application, service or repository at a time
- **AND** each view identifies its project and evidence scope

#### Scenario: No overview exists
- **WHEN** no architecture overview is registered
- **THEN** the workspace explains how to select one and offers the bounded code graph as a separate view

### Requirement: The canvas renders architecture in a consistent visual language

The workspace SHALL render a readable, interactive representation of admitted architecture views with a consistent layout and visual system across diagram formats. It SHALL support system and component views, flow and sequence views, and class or type views. Diagram input format SHALL be independent of the display style.

#### Scenario: Architecture is stored in different formats
- **WHEN** a repository provides a supported versioned diagram or a structured architecture view
- **THEN** the canvas retains its meaningful nodes, connectors, labels and direction while using ProjectAtlas styling
- **AND** unsupported elements or formats have an explicit state and a link to the original

#### Scenario: The architect inspects dense architecture
- **WHEN** the architect zooms, pans, searches, filters or focuses a connected neighborhood
- **THEN** the view shows useful labels at the current detail level, keeps the selected item findable and avoids moving the viewport on routine activity updates
- **AND** keyboard controls and a navigable list provide access to the same items

### Requirement: Architecture explanations carry evidence

The selected view SHALL provide its purpose, diagram type, responsibility, and any documented pattern, rationale and decisions. The explanation SHALL link to the applicable OpenSpec, GitHub version and current source where available.

#### Scenario: Diagram and source have changed independently
- **WHEN** the current checkout or diagram revision invalidates a mapping
- **THEN** the interface distinguishes verified, stale, ambiguous, missing and unsupported mappings
- **AND** opens current source only via a verified selector or an explicit source-navigation recovery step

### Requirement: Agent activity is visible at the appropriate level

The workspace SHALL show the parent and child relationships and active assignment of registered agents. On selection it SHALL offer the agent's todos, issue, worktree and shared checkpoint. Activity SHALL identify its origin, age, confidence and scope, and map to the most specific verified architecture element.

#### Scenario: Agents work on different parts of the architecture
- **WHEN** admitted agents report work, or an authorized source reports a worktree change
- **THEN** the overview indicates the relevant areas and deeper views show the exact mapped items
- **AND** assigned scope, self-reported focus, observed file change and review target are labeled separately
- **AND** a worktree observation by itself does not attribute authorship to an agent

#### Scenario: An agent goes away or the mapping is incomplete
- **WHEN** an agent disconnects, a stream gap occurs, or no exact architecture element resolves
- **THEN** the workspace keeps the last known state with a clear freshness or coverage label
- **AND** can resynchronize through a bounded snapshot without inventing a live highlight

### Requirement: Architects can send and verify scoped direction

The workspace SHALL let an authorized architect preview and submit a bounded instruction identifying the agent, assignment revision, worktree and architecture target. It SHALL display the delivery outcome and acknowledge it only on evidence from the intended recipient.

#### Scenario: The architect sends review direction
- **WHEN** the architect sends a note to the selected agent
- **THEN** an authorized host route accepts it once or reports why it could not
- **AND** the interface distinguishes drafted, queued, delivered, acknowledged and failed or expired states

#### Scenario: The selected assignment changes
- **WHEN** the destination has been reassigned, retired or become unavailable
- **THEN** the operation preserves the draft and prompts a fresh selection or offers a copyable handoff
- **AND** the browser never silently redirects it to another agent

### Requirement: The local workspace has a bounded and testable runtime

The viewer SHALL use explicit project admission, stable selector identities, bounded queries and event delivery, and local packaged dependencies. The release SHALL verify real agent input, navigation and steering in a supported browser.

#### Scenario: The workspace is idle, disconnected or exceeds a limit
- **WHEN** the view is idle, the browser reconnects or its requested projection exceeds a supported limit
- **THEN** updates stop when no longer needed, reconnect is bounded, and the interface describes any truncation or unavailable state
- **AND** the last coherent view remains usable

#### Scenario: The architect uses a second monitor
- **WHEN** the installed product opens on standard and large desktop viewports and at increased browser zoom
- **THEN** the canvas, search, breadcrumbs and selection remain usable with mouse and keyboard
- **AND** collapsed details stay reachable without crowding the canvas
