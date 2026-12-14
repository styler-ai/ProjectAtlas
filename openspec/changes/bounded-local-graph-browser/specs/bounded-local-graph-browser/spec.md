## ADDED Requirements

### Requirement: The graph browser preserves service-owned evidence
The browser SHALL open a bounded neighborhood for one explicit checkout and generation and preserve direction, confidence, resolution, coverage, purposes and exact source and documentation selectors.

#### Scenario: An architect follows a backlink
- **WHEN** a file, symbol, purpose or available community selects a verified anchor
- **THEN** the browser shows the focused neighborhood, inbound and outbound links, omitted boundaries and matching CLI and MCP evidence
- **AND** unresolved references, unavailable community membership and proven absence of documentation candidates remain distinguishable

#### Scenario: The architect asks for communities
- **WHEN** a file or symbol anchors a two-hop community request
- **THEN** the browser uses the existing bounded architecture analysis on the same verified snapshot and presents complete converged groups as candidates
- **AND** selecting a local member opens its exact graph, while inconclusive findings explain unavailable membership without treating the inspected nodes as a group

#### Scenario: A page no longer belongs to the displayed generation
- **WHEN** the selected checkout or publication changes during navigation
- **THEN** the browser invalidates old continuations, reports stale or wrong-root state and verifies the requested focus before displaying current evidence

### Requirement: Local browser sessions enforce resource and scope limits
The packaged browser SHALL restrict service to a short-lived loopback session with an unpredictable capability, a restrictive content security policy, safe text rendering and only admitted project-relative evidence.

#### Scenario: Session or selector is invalid
- **WHEN** the session expires or a request has no valid authority or admitted selector
- **THEN** no project data is returned and no arbitrary local path can be opened

#### Scenario: Work is limited or incomplete
- **WHEN** the request is cancelled, exceeds a depth, byte, time, node or edge limit, or the index is missing
- **THEN** the browser identifies the applicable limit or recovery state, releases superseded work and distinguishes partial results from an empty complete graph

#### Scenario: An architect uses a narrow window
- **WHEN** a graph exceeds the available width
- **THEN** the graph can scroll within its canvas while search, filters and the inspector fit the page
- **AND** keyboard navigation reveals the focused connection with a visible focus indicator
