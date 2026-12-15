## Purpose

Give a software architect a focused view of the authored architecture, current agent work, and the evidence and controls needed to steer it.

## ADDED Requirements

### Requirement: The workspace provides distinct linked views

The workspace SHALL open the agent Overview and provide separate clickable destinations for Architecture, Code & Docs Graph, and Token Savings. It SHALL preserve the selected worktree and agent across views and restore prior canvas focus and viewport when returning.

#### Scenario: The database is replaced during an interactive session
- **WHEN** a selected control or sibling database is replaced with a copy carrying the same project identity
- **THEN** the existing session rejects that database even at the original path
- **AND** ordinary commits on the admitted file remain visible without reopening the Center
- **AND** a new session can admit the replacement after verifying its checkout and file identity

#### Scenario: An architect needs more canvas space
- **WHEN** an architect uses the keyboard to hide and show the contextual inspector
- **THEN** the active selection and manually positioned diagram survive the round trip
- **AND** a passive refresh keeps the inspector collapsed while an explicit evidence selection reveals it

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
- **THEN** the Architecture view offers the available source-derived system overview with its coverage or explains how to select an authored view. The independent Code & Docs Graph remains available

### Requirement: The canvas renders architecture in a consistent visual language

The workspace SHALL render a readable, interactive representation of admitted architecture views with a consistent layout and visual system across diagram formats. It SHALL support system and component views, flow and sequence views, class or type views, and infrastructure and deployment views. The initial renderer SHALL accept versioned structured architecture views and compose its own interactive canvas. Additional diagram importers are optional.

#### Scenario: Architecture is stored in different formats
- **WHEN** a repository provides a supported versioned diagram or a structured architecture view
- **THEN** the canvas retains its meaningful nodes, connectors, labels and direction while using ProjectAtlas styling
- **AND** unsupported elements or formats have an explicit state and a link to the original

#### Scenario: The architect inspects dense architecture
- **WHEN** the architect zooms, pans, searches, filters or focuses a connected neighborhood
- **THEN** the view shows useful labels at the current detail level, keeps the selected item findable and avoids moving the viewport on routine activity updates
- **AND** keyboard controls and a navigable list provide access to the same items

#### Scenario: An architect explores the diagram directly
- **WHEN** the architect rolls the wheel over a diagram or drags the background
- **THEN** zoom preserves the point under the pointer and panning moves the diagram
- **AND** Fit resumes automatic sizing, keyboard controls remain available and a manual camera survives routine activity updates
- **AND** hover or keyboard focus traces connections, while the selected location remains identifiable in the path and diagram independently of agent activity

#### Scenario: An agent update arrives during source inspection
- **WHEN** a source read is pending and another agent updates activity
- **THEN** the result remains available for the same selected element, checkout and confirmed revision
- **AND** a change of followed target, checkout or revision discards the previous response

#### Scenario: An architect switches diagrams within Architecture
- **WHEN** an architect selects System, Flow, Sequence, UML, or Platform from the Architecture switcher, or follows a link from the system view
- **THEN** the browser opens the selected diagram at its last viewport and preserves the exact checkout, agent and any verified equivalent selection
- **AND** the current agent is highlighted only where a verified element mapping exists

#### Scenario: An architect investigates related components in the Code & Docs Graph
- **WHEN** an architect focuses a node and expands its local graph depth
- **THEN** its selected neighborhood stands out against dimmed surrounding edges and each depth reveals one additional level
- **AND** selecting a graph node opens its linked architecture or source detail while Back restores the previous focus

#### Scenario: An architect moves between code and documentation
- **WHEN** an architect switches the graph among code, documentation or both and opens a connected node
- **THEN** the graph preserves cross-view context and shows the applicable authored reference or reverse relationship with provenance
- **AND** exact source and versioned documents remain clickable, and unmatched or stale links carry their observed state

### Requirement: Current architecture is mapped from repository evidence

The Architecture overview SHALL combine authored views with bounded mappings from the selected checkout. It SHALL verify explicit associations among system boundaries, flows, types and deployment elements with versioned source selectors, retaining evidence, scope, revision and coverage for each generated element and edge. It SHALL preserve authored diagrams, distinguish authored, source-derived and observed facts, and show unmatched, ambiguous, stale and unsupported states.

#### Scenario: An architect follows a boundary across multiple diagrams
- **WHEN** a checkout contains authored diagrams and source evidence for the same boundary
- **THEN** the viewer preserves the authored diagrams and uses verified associations to follow the boundary across System, Flow, Sequence, UML and Platform where applicable
- **AND** authored, source-derived and observed facts remain distinguishable, with explicit unmatched, ambiguous, stale and unsupported states

#### Scenario: A checkout contains Terraform and Kubernetes definitions
- **WHEN** selected source declares supported Terraform modules or resources and Kubernetes resources
- **THEN** the Platform view groups admitted infrastructure, workloads, services and storage by environment, cluster, and namespace where those boundaries are evidenced
- **AND** the Architecture overview links corresponding platform and software boundaries only through explicit or verified relationships
- **AND** each admitting edge opens its exact Terraform or Kubernetes declaration or an approved versioned architecture link
- **AND** planned or declared resources do not acquire a runtime health claim. A deployed or running state requires separately admitted, scoped runtime evidence

#### Scenario: A supported infrastructure relationship cannot be resolved
- **WHEN** a module is external or unevaluated, a template depends on unknown values, or a reference is missing or ambiguous
- **THEN** the viewer identifies the unresolved boundary, retains its source, and explains the observed coverage
- **AND** repository mapping uses existing analyzed source. The viewer does not run Terraform plan or apply, fetch external modules, contact a Kubernetes cluster, or ingest raw Terraform state by default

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
- **AND** an issue link uses the explicitly assigned owner, repository and number, while an unqualified issue shows its number and missing authority
- **AND** opening an OpenSpec task identifies its change, task number, checkout and checklist without inferring completion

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

#### Scenario: A private edit briefly interrupts checkout verification
- **WHEN** an explicitly opened public handoff is unchanged and its checkout enters reconciliation
- **THEN** the viewer hides its body and retains only the selected subscription and its unexpired public evidence
- **AND** after checkout verification it confirms the same assignment and publication before restoring text, without downloading an unchanged body again
- **AND** a reply from before reconciliation cannot clear or restore the resumed detail

### Requirement: The open workspace stays current and can follow an agent

The open workspace SHALL automatically refresh admitted agent, task, architecture and worktree state when the source changes. It SHALL show newly published code, documentation and architecture mappings and refresh token metrics as scoped telemetry becomes available. Each view SHALL retain its source, revision and freshness.

#### Scenario: An architect leaves Follow agent open on a second monitor
- **WHEN** a selected main agent or subagent advances through verified tasks and focus locations in its admitted worktree while the browser remains open
- **THEN** the current task, open tasks, activity status and verified architecture highlight advance automatically without a reload or manual refresh
- **AND** Follow agent keeps the latest verified focus in view, while turning Follow off preserves the viewport and continues updating the data
- **AND** newer source, documentation and telemetry appear in their scoped views when that evidence is published
- **AND** if a target is missing or the subscription is stale, the viewer shows that state and resumes following only after verification

### Requirement: Architecture stays current for each admitted agent

Architecture SHALL keep a visible, compact agent list with current task, checkout, verified focus or mapping status, and separate activity and graph freshness for each admitted parent and child. It SHALL automatically revalidate mappings after saved changes or publication and update agent overlays independently. Only the selected agent’s verified focus may move the viewport with Follow enabled.

#### Scenario: A checkout stops meeting its freshness budget
- **WHEN** a checkout exceeds the confirmation interval fixed before implementation in the reviewed browser workload
- **THEN** its rows and map visibly lose current status and affected Follow and steering pause until reverified
- **AND** installed acceptance compares latency, recovery and resource use with the frozen limits, including failures and delayed samples

#### Scenario: Concurrent agents work in shared and separate checkouts
- **WHEN** two agents share a checkout and a third works on a different revision of the same file in another checkout
- **THEN** the shared diagram identifies the selected agent and groups coincident targets under a count that reveals each agent’s name, task and freshness, and the third agent’s status updates without projecting its marker onto that diagram
- **AND** selecting the third agent shows its own verified architecture or an explicit pending or unavailable state, without a frame showing the previous agent’s bindings as current
- **AND** a task change, agent switch or telemetry update alone causes no source scan or structural republication

#### Scenario: The graph changes while an agent stays focused
- **WHEN** a saved edit changes a mapped dependency while the agent’s task stays the same
- **THEN** the affected view indicates pending verification and updates the derived edge and agent binding after publication without a click or an agent command
- **AND** an unchanged verification reuses the existing map, and a catalog-only edit revalidates the affected links independently
- **AND** a deleted, renamed or ambiguous target loses its verified mark until exact evidence resolves it again

#### Scenario: A refresh races a save or another publisher
- **WHEN** a second save, external publication or observation gap invalidates an in-flight mapping
- **THEN** the stale result cannot clear the pending state or move Follow, and the viewer reconciles the latest admitted inputs
- **AND** failure or cancellation keeps the last verified map visibly historical, exposes the affected checkout and recovery state, and allows other checkouts to advance
- **AND** recovery verifies the graph, catalog and each assignment before restoring affected highlights and steering

### Requirement: Token Savings uses scoped ProjectAtlas accounting

The dedicated view SHALL show estimated tokens saved over the selected scope and range using the existing ProjectAtlas accounting. It SHALL provide a clickable breakdown, provenance and freshness, and disclose per-agent totals only when evidence binds them to the exact agent instance.

#### Scenario: A retained period has category evidence
- **WHEN** the architect selects a period in the checkout or repository trend
- **THEN** each retained category can be opened by keyboard or pointer to inspect its signed savings, baseline and confidence
- **AND** the underlying report fields remain available separately

#### Scenario: The architect opens a savings breakdown
- **WHEN** the architect switches from the selected worktree to repository totals or opens the estimated total
- **THEN** the report shows the selected range and separates observed compression from modeled navigation, retaining the current estimate policy and coverage
- **AND** the displayed totals reconcile with the matching ProjectAtlas report without counting a registered worktree twice
- **AND** the breakdown identifies the reported savings category and retains its baseline, confidence and signed estimate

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
- **WHEN** the last subscriber leaves a scope, the browser reconnects or its requested projection exceeds a supported limit
- **THEN** updates stop when no longer needed, reconnect is bounded, and the interface describes any truncation or unavailable state
- **AND** the last coherent view remains usable

#### Scenario: A browser tab is hidden or frozen
- **WHEN** a live tab becomes hidden
- **THEN** it stops renewing its workspace lease and refreshing token estimates, marks retained mappings historical and clears active highlights
- **AND** other visible tabs continue observing their own checkouts
- **WHEN** the tab becomes visible again
- **THEN** it requires a fresh workspace response before restoring current attribution and resumes the selected token range when applicable

#### Scenario: Valid agent reports exceed a single workspace response
- **WHEN** the current projections from multiple admitted checkouts exceed the response byte limit
- **THEN** the browser can recover all admitted rows through bounded pages without increasing the response limit
- **AND** an assignment, activity or source change during paging invalidates the affected continuation and the browser discards its partial result
- **AND** other checkouts remain usable and private assignment fields stay private

#### Scenario: The architect uses a second monitor
- **WHEN** the installed product opens on standard and large desktop viewports and at increased browser zoom
- **THEN** the canvas, search, breadcrumbs and selection remain usable with mouse and keyboard
- **AND** collapsed details stay reachable without crowding the canvas
- **AND** the canvas makes use of the available height and connector labels, the current task, Follow state and data freshness remain legible at the documented second-monitor viewing sizes
