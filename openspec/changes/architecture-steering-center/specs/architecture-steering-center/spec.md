## Purpose

Give a software architect a focused view of the authored architecture, current agent work, and the evidence and controls needed to steer it.

## ADDED Requirements

### Requirement: The workspace provides distinct linked views

The workspace SHALL open the agent Overview and provide separate clickable destinations for Architecture, Code & Docs Graph, and Token Savings. It SHALL preserve the selected worktree and agent across views and restore prior canvas focus and viewport when returning.

#### Scenario: An architect investigates a boundary
- **WHEN** an architect opens an admitted project and follows an agent's current task or selects Architecture
- **THEN** the authored architecture opens in its own canvas, and choosing a component, class or flow step opens its linked detailed view or source
- **AND** stepping back restores the previous focus and viewport

#### Scenario: A workspace covers more than one system
- **WHEN** a team explicitly registers a domain or system landscape with authorized project links
- **THEN** the architect can open one application, service or repository at a time
- **AND** each view identifies its project and evidence scope

#### Scenario: No architecture overview exists
- **WHEN** no architecture overview is registered
- **THEN** the Architecture view explains how to select one and links to the independent Code & Docs Graph

### Requirement: The canvas renders architecture in a consistent visual language

The workspace SHALL render a readable, interactive representation of admitted architecture views with a consistent layout and visual system across diagram formats. It SHALL support system and component views, flow and sequence views, and class or type views. The initial renderer SHALL accept versioned structured architecture views and compose its own interactive canvas. Additional diagram importers are optional.

#### Scenario: Architecture is stored in different formats
- **WHEN** a repository provides a supported versioned diagram or a structured architecture view
- **THEN** the canvas retains its meaningful nodes, connectors, labels and direction while using ProjectAtlas styling
- **AND** unsupported elements or formats have an explicit state and a link to the original

#### Scenario: The architect inspects dense architecture
- **WHEN** the architect zooms, pans, searches, filters or focuses a connected neighborhood
- **THEN** the view shows useful labels at the current detail level, keeps the selected item findable and avoids moving the viewport on routine activity updates
- **AND** keyboard controls and a navigable list provide access to the same items

#### Scenario: An architect investigates related components in the Code & Docs Graph
- **WHEN** an architect focuses a node and expands its local graph depth
- **THEN** its selected neighborhood stands out against dimmed surrounding edges and each depth reveals one additional level
- **AND** selecting a graph node opens its linked architecture or source detail while Back restores the previous focus

#### Scenario: An architect moves between code and documentation
- **WHEN** an architect switches the graph among code, documentation or both and opens a connected node
- **THEN** the graph preserves cross-view context and shows the applicable authored reference or reverse relationship with provenance
- **AND** exact source and versioned documents remain clickable, and unmatched or stale links carry their observed state

### Requirement: Architecture explanations carry evidence

The selected view SHALL provide its purpose, diagram type, responsibility, and any documented pattern, rationale and decisions. The explanation SHALL link to the applicable OpenSpec, GitHub version and current source where available.

#### Scenario: Diagram and source have changed independently
- **WHEN** the current checkout or diagram revision invalidates a mapping
- **THEN** the interface distinguishes verified, stale, ambiguous, missing and unsupported mappings
- **AND** opens current source only via a verified selector or an explicit source-navigation recovery step

### Requirement: Agent activity is visible at the appropriate level

The Overview SHALL show admitted agents with their current host task, open-task count, worktree and freshness. Agent details SHALL use bounded Memory Atlas assignment relationships, show host-observed tasks, and open a shared checkpoint on request. Activity SHALL carry its origin, age, confidence and exact scope, and map to the most specific verified architecture element.

#### Scenario: The architect opens an agent’s current work
- **WHEN** the architect selects an agent from the Overview
- **THEN** the inspector opens the current task and open tasks with their source, status, and age
- **AND** permitted links open the parent assignment, issue, shared checkpoint, or exact verified architecture location
- **AND** the viewer distinguishes a host-confirmed idle state from stale or unavailable task data

#### Scenario: Agents work on different parts of the architecture
- **WHEN** admitted agents report work, or an authorized source reports a worktree change
- **THEN** the overview indicates the relevant areas and deeper views show the exact mapped items
- **AND** assigned scope, self-reported focus, observed file change and review target are labeled separately
- **AND** a worktree observation by itself does not attribute authorship to an agent

#### Scenario: An agent goes away or the mapping is incomplete
- **WHEN** an agent disconnects, a stream gap occurs, or no exact architecture element resolves
- **THEN** the workspace keeps the last known state with a clear freshness or coverage label
- **AND** can resynchronize through a bounded snapshot without inventing a live highlight

#### Scenario: An earlier response arrives after the selected checkout changes
- **WHEN** an earlier source answer or activity event arrives after a worktree switch, reassignment, source publication or stream gap
- **THEN** the viewer discards it unless its scope, revisions and request or stream position match the current subscription and verified snapshot
- **AND** the viewer labels retained historical state and suspends the affected live highlight, Follow and target-dependent steering until source and assignment are verified

### Requirement: Token Savings uses scoped ProjectAtlas accounting

The dedicated view SHALL show estimated tokens saved over the selected scope and range using the existing ProjectAtlas accounting. It SHALL provide a clickable breakdown, provenance and freshness, and disclose per-agent totals only when evidence binds them to the exact agent instance.

#### Scenario: The architect opens a savings breakdown
- **WHEN** the architect switches from the selected worktree to repository totals or opens the estimated total
- **THEN** the report shows the selected range and separates observed compression from modeled navigation, retaining the current estimate policy and coverage
- **AND** the displayed totals reconcile with the matching ProjectAtlas report without counting a registered worktree twice

#### Scenario: Token evidence is partial or unavailable
- **WHEN** retained aggregates omit detail or the host lacks exact agent attribution
- **THEN** the viewer reports the actual coverage or unavailable state and reserves zero for a zero reported value

### Requirement: Architects can send and verify scoped direction

The workspace SHALL let an authorized architect preview and submit a bounded instruction identifying the exact agent, assignment revision, worktree lifecycle and verified architecture target. The local inbox SHALL revalidate that binding in the atomic enqueue and first-claim operations. Only a recipient with an independently bound host identity or admission-scoped capability may read and acknowledge that direction. Acknowledgment SHALL correlate the original direction and bound recipient.

#### Scenario: The architect sends review direction
- **WHEN** the architect sends a note to the selected agent
- **THEN** a supported route persists the request once and retains deduplication for the supported retry window
- **AND** the interface distinguishes drafted, queued, delivered, acknowledged, failed, and expired state using the available evidence

#### Scenario: A local claim succeeds but the recipient response is lost
- **WHEN** the current recipient's claim commits but no bound receipt returns
- **THEN** delivery remains unconfirmed and the still-admitted recipient can retrieve the same direction ID
- **AND** the viewer marks delivery only on recipient receipt or a correlated acknowledgment

#### Scenario: An external route loses confirmation
- **WHEN** the external host may have received the instruction but delivery cannot be confirmed
- **THEN** the viewer shows Delivery unknown, preserves the local details for recovery, and refuses automatic resend

#### Scenario: The architect retries a direction
- **WHEN** a caller reuses the same request ID within the supported retry window
- **THEN** an identical request returns the recorded state and changed content is refused
- **AND** a retry after the supported window cannot create another direction

#### Scenario: Another local agent claims the recipient's identity
- **WHEN** an agent supplies a matching name or claimed instance ID without the bound actor or recipient capability
- **THEN** the inbox reveals no direction and records neither delivery nor acknowledgment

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
