## ADDED Requirements

### Requirement: Session brief returns an optional Memory Atlas recovery view
The existing `atlas_session_brief` SHALL accept an additive recovery request that returns bounded Memory Atlas orientation in the same read-only startup call. Requests that omit recovery SHALL preserve existing fields, defaults, behavior, and discovery budget.

#### Scenario: Existing client requests a normal brief
- **WHEN** a pre-change client calls session brief without Memory Atlas recovery
- **THEN** ProjectAtlas preserves the compatible response and requires no new mandatory call

#### Scenario: Agent resumes after compaction
- **WHEN** an agent calls session brief with recovery and its current task query
- **THEN** the response includes the highest-value project goal, scope, architecture, patterns, technical context, checkpoint, decisions, workflows, skills/plugins, blockers, and next calls within one bounded result

### Requirement: Recovery is a deterministic bird's-eye projection
Recovery SHALL return one coherent read snapshot in deterministic order. It starts with identity, freshness and pressure, then project goal and scope, ordered skill routes, architecture, patterns and technical context, current checkpoint, blockers and next action, decisions, workflows, plugin routes, and reusable selectors and next calls. Recovery SHALL exclude unbounded history, full skill bodies, transcripts, host memory, and arbitrary documents.

#### Scenario: Long-running issue resumes
- **WHEN** the selected project contains a durable project goal and an active issue checkpoint
- **THEN** recovery shows both the overarching outcome and the issue-level next action so the issue does not replace the project goal in the agent's orientation

#### Scenario: Memory Atlas is empty
- **WHEN** a compatible project has no reviewed Memory Atlas rows
- **THEN** recovery reports an empty capability and continues with the normal purpose-led overview/folder/file/summary/slice path without inventing context

#### Scenario: Repeated recovery reads use unchanged state
- **WHEN** request parameters, database sequence, structural generation, and the effective lifecycle evaluation instant are unchanged
- **THEN** normalized output is byte-identical and performs no write

### Requirement: Recovery references current skills, plugins, and source selectors
Recovery SHALL preserve project-goal routes when issue routes change and direct the harness to obtain complete current instructions through its trusted registry and policy. Skill and plugin routes SHALL contain portable logical references, with no copied bodies, commands, installation directives, or machine-local paths. Source references SHALL use exact reusable project-relative folder, file, symbol/span, issue, OpenSpec change/task, or public documentation selectors.

#### Scenario: Project goal requires governing skills
- **WHEN** recovery finds required skill routes scoped to the overarching project goal
- **THEN** it returns them before issue-only routes with closed scope, logical identifier and selector, read order, rationale, requirement status, resolution state, and an optional fingerprint or capability identity

#### Scenario: Active issue requires additional skills
- **WHEN** the current checkpoint names an active issue with additional required or recommended skill routes
- **THEN** recovery returns those routes after governing project-level requirements and before implementation-oriented next calls

#### Scenario: Project and issue share a skill
- **WHEN** the same logical skill applies to both the project goal and active issue
- **THEN** recovery returns one deduplicated route with both scopes, the strongest requirement, and the earliest deterministic read order

#### Scenario: Active issue changes
- **WHEN** one agent changes its assigned issue while another agent still works on the previous issue
- **THEN** each agent receives the routes for its own issue or task and both keep the project-goal routes
- **AND** changing an assignment or checkpoint does not retire shared route records

#### Scenario: An operator recovers shared context for one issue
- **WHEN** a shared-context read selects an exact issue or specification task
- **THEN** recovery includes project-wide facts and facts for that initiative using the same scope in ranked, list, kind, and exact reads
- **AND** an agent read derives the initiative from its assignment

#### Scenario: Rust architecture task resumes
- **WHEN** the task query matches Rust architecture and OpenSpec routes
- **THEN** recovery ranks those routes, returns their current selectors, and omits unrelated routes within the default budget

#### Scenario: Skill source changed or disappeared
- **WHEN** a stored route fingerprint or selector no longer resolves
- **THEN** recovery marks it stale or unavailable, preserves the logical route and required-read ordering, and does not return cached skill instructions as current truth

#### Scenario: Memory record points into source
- **WHEN** an architecture or checkpoint record references a file and symbol
- **THEN** the response includes an exact selector and next summary/slice call rather than only a display label

#### Scenario: Durable decision points to changed local source
- **WHEN** a referenced file or symbol is stale, ambiguous, or missing in the current structural generation
- **THEN** recovery preserves the reviewed decision, labels the selector unresolved, and directs the agent through current purpose/graph navigation instead of deleting or rewriting the decision

### Requirement: Recovery is bounded and independently versioned
Recovery SHALL bound rows, bytes and query work, use stable tie-breakers, and report returned count and remaining coverage. A continuation SHALL have a bounded lifetime and bind the exact scope, filter, database sequence, fixed lifecycle instant and any structural generation. Omitted counts remain unknown unless the bounded query establishes them.

#### Scenario: Relevant context exceeds the default budget
- **WHEN** more applicable records exist than fit
- **THEN** ProjectAtlas returns the highest-priority rows, bounded truncation status and a scoped next read through `atlas_memory`

#### Scenario: An agent page cannot fit its assignment, checkpoint and pageable context
- **WHEN** the effective row limit cannot include the assignment, any current checkpoint, and one context row
- **THEN** recovery reports the minimum row limit without silently omitting the assignment or checkpoint
- **AND** recovery reports an insufficient output budget if the required assignment or checkpoint cannot fit the configured byte limit

#### Scenario: A caller continues an ageing recovery snapshot
- **WHEN** a caller requests another page with an existing cursor
- **THEN** the cursor keeps its original absolute expiry and lifecycle time, and the request verifies current admission and publication access
- **AND** an expired or revoked read cannot be renewed through pagination

#### Scenario: An agent's terminal assignment expires between pages
- **WHEN** a caller uses an otherwise valid continuation after the assignment reaches its terminal retention cutoff
- **THEN** live private access is refused even when the shared-context sequence and fixed pagination time still match

#### Scenario: Memory changes between pages
- **WHEN** a context update commits after page one
- **THEN** the old cursor fails with typed stale-context state instead of mixing revisions

#### Scenario: Structural generation changes independently
- **WHEN** source publication advances without a Memory Atlas update
- **THEN** authored context remains available under its current database sequence while stale structural selectors are reported independently

### Requirement: Recovery rejoins the purpose-led source funnel
Memory Atlas recovery SHALL provide orientation and candidate-reducing references, then direct the agent through folder purpose plus graph role, file purpose plus relevant connections, summary plus trust/coverage, and exact slice. It SHALL NOT replace current-source freshness, purpose navigation, graph retrieval, summaries, or slices.

#### Scenario: Agent needs implementation details
- **WHEN** recovery identifies the owning architecture area and checkpoint
- **THEN** the next call narrows folders/files through purpose and graph evidence before source summary or slice

### Requirement: Recovery performs no implicit mutation
Memory Atlas recovery SHALL NOT initialize, scan, refresh, migrate, compact, update timestamps, write telemetry, advance revisions, change active project state, create SQLite sidecars, read host-private memory/transcripts, or access the network.

#### Scenario: Read-only recovery against stable state
- **WHEN** the database and selected root are captured before and after recovery
- **THEN** database bytes, sidecars, timestamps, revisions, telemetry, root selection, and private host state are unchanged

#### Scenario: Recovery detects pressure or conflict
- **WHEN** the Memory Atlas is pressured, a checkpoint is stale, or a route is unresolved
- **THEN** the response returns a typed warning/blocker and explicit next action rather than silently mutating or guessing

### Requirement: Recovery composes project, worktree and agent context

A requested agent recovery SHALL return a bounded projection of applicable project context, exact worktree context, the current assignment and that agent's latest checkpoint. It SHALL differentiate authorship, age, status and source provenance. Ordinary recovery SHALL preserve its default projection.

#### Scenario: A subagent resumes after compaction
- **WHEN** the admitted agent requests recovery by its instance and worktree identities
- **THEN** its assignment shows purpose, scoped references, constraints and completion criteria
- **AND** its checkpoint shows progress, blockers and next action without including other agent lanes in the scoped response

#### Scenario: An authorized consumer opens the assignment view
- **WHEN** an adapter requests assignments for one explicitly admitted worktree and permitted scope
- **THEN** it receives a bounded projection of verified agent and worktree identities, parent relationship, assignment identity and revision, shareable scope, and permitted issue or source references
- **AND** it does not fetch private instructions, checkpoints or host activity from the assignment view

#### Scenario: An architect opens a shared checkpoint
- **WHEN** a browser adapter requests an explicitly published handoff by exact worktree and assignment lifecycle identities
- **THEN** it receives only the explicitly shared projection with its root, revision and freshness
- **AND** it may follow/source-verify references without changing that agent's state

#### Scenario: A browser asks for an unpublished or withdrawn handoff
- **WHEN** the adapter requests a handoff without a current publication for that assignment revision
- **THEN** the route reports unavailable and exposes neither the checkpoint nor any other scope

#### Scenario: A parent reviews a final handoff
- **WHEN** an agent publishes its final summary while the assignment is current
- **THEN** the parent can review it before completing the assignment and preserve accepted evidence in a separate shared-context update
- **AND** a completed or withdrawn assignment does not retain a live publication
