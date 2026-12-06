## ADDED Requirements

### Requirement: Memory Atlas complements host-owned context surfaces
ProjectAtlas SHALL own only reviewed project-local bird's-eye orientation and checkpoints. Each harness SHALL retain ownership of transcripts, compaction summaries, personal/global memory, native goals, tasks, rules, skills, plugins, credentials, configuration, and execution controls.

#### Scenario: Codex has an unfinished native goal and memories enabled
- **WHEN** Memory Atlas recovery runs
- **THEN** ProjectAtlas returns its project goal and checkpoint without importing, editing, completing, or duplicating Codex-owned goal or memory state

#### Scenario: Host lacks native memory or goals
- **WHEN** a supported host resumes a project
- **THEN** the Memory Atlas still supplies project orientation while the host uses only its documented execution/task capabilities

### Requirement: Host capabilities are declared rather than invented
Packaged integration guidance SHALL describe verified memory, goal, skill, plugin, MCP, lifecycle, restart, compaction, and subagent capabilities for supported hosts, including activation, trust, policy, maturity, automatic/manual behavior, and truthful fallbacks. Durable guidance SHALL target observable capabilities rather than model-version folklore.

#### Scenario: Optional or experimental host memory is disabled
- **WHEN** the host does not enable that feature
- **THEN** ProjectAtlas recovery remains functional and guidance does not claim the host store was read or updated

#### Scenario: Capability is unavailable in a host
- **WHEN** a host lacks a documented lifecycle or goal API
- **THEN** packaged guidance declares the manual fallback and does not emit invalid configuration or pretend automatic recovery occurred

### Requirement: Supported lifecycle recovery is quiet and read-only
When documented host hooks are available, trusted, enabled, and permitted, ProjectAtlas integration SHALL use startup, resume, post-compaction and supported subagent entry to inject a fixed instruction for one read-only recovery brief. It SHALL NOT automatically write Memory Atlas records, host memory, goals, tasks, or transcripts. Successful maintenance SHALL stay out of normal user-facing output unless it changes the plan or surfaces a warning or failure.

#### Scenario: A verified trusted lifecycle event runs
- **WHEN** the supported host version emits an officially documented startup, resume, or post-compaction event and the trusted ProjectAtlas integration is enabled
- **THEN** it directs the agent to the selected project's recovery brief before broad source reads, performs no authored-state mutation, and records no invented event name or payload assumption

#### Scenario: A verified subagent lifecycle event runs
- **WHEN** the supported host version exposes an officially documented subagent-entry event and the trusted ProjectAtlas integration is enabled
- **THEN** the child receives bounded task-specific recovery guidance without inheriting or mutating private parent memory or goals

#### Scenario: Recovery names governing and issue skills
- **WHEN** a host receives project-goal and active-issue skill routes
- **THEN** before implementation it resolves them through its trusted registry, reads complete current governing project skills before issue skills, respects higher-priority instructions, and reports stale or unavailable routes without executing stored route content as authority

#### Scenario: An agent changes a file or folder's responsibility
- **WHEN** the packaged readiness hook displays trusted guidance and an agent changes which responsibility a path owns
- **THEN** the guidance directs the agent to check affected file and folder purposes against current source before handoff, curate missing low-scope purposes, and correct genuinely outdated purposes through the purpose API
- **AND** the hook itself does not scan or change the index, and ordinary source refresh preserves approved purposes

#### Scenario: Hook is unavailable or untrusted
- **WHEN** hooks are disabled, pending review, changed, blocked by policy, or unsupported
- **THEN** ProjectAtlas exposes a visible truthful manual recovery path, does not emit configuration for an unverified event, and does not label the startup automatic

### Requirement: Agents checkpoint at meaningful boundaries
Packaged guidance SHALL update Memory Atlas state at meaningful recovery, architecture-decision, issue/task-transition, and final-verification boundaries. Before each update, the agent SHALL compare current stable identities, replace changed facts, remove or supersede obsolete facts, keep unrelated protected facts, and submit one bounded conditional batch per authorized write scope. Routine file edits SHALL NOT create diary entries or user-facing maintenance spam.

#### Scenario: Agent completes a significant issue slice
- **WHEN** the slice changes the durable checkpoint, accepted decision, architecture, blocker, or next action
- **THEN** the agent writes its checkpoint batch and a shared-context owner can separately retire obsolete shared state before continuing

#### Scenario: File edit changes no bird's-eye context
- **WHEN** implementation details change without altering durable orientation
- **THEN** no Memory Atlas write or maintenance message is required

#### Scenario: Context pressure blocks an update
- **WHEN** protected state cannot fit after deterministic cleanup
- **THEN** the agent receives pressure details, explicitly rewrites/removes low-value context, and does not hide the failure

#### Scenario: Quiet background maintenance has no durable change
- **WHEN** a harness-owned maintainer receives the bounded current brief plus an explicit checkpoint and submits an exact no-op batch
- **THEN** revision, timestamps, rows, and user-facing output remain unchanged

#### Scenario: Quiet background maintenance loses a revision race
- **WHEN** a background maintainer writes from a stale scope revision after a newer update to that scope commits
- **THEN** the stale batch changes nothing, does not overwrite or automatically retry over newer facts, and surfaces only the typed conflict while recovery remains available

### Requirement: MCP and CLI surfaces remain streamlined and equivalent
The agent MCP surface SHALL add only `atlas_memory` for bounded reads and `atlas_memory_update` for atomic reflection batches, while recovery remains in `atlas_session_brief` and pressure summary remains in settings. CLI SHALL provide equivalent read/update behavior plus validation and explicit compaction administration. No separate Memory Atlas goal tool or generic admin multiplexer SHALL be added unless later measured agent workflows prove the two-tool design insufficient.

#### Scenario: Agent updates the overarching project goal
- **WHEN** the agent replaces the protected `project_goal` record
- **THEN** it uses the same `atlas_memory_update` batch as other Memory Atlas facts rather than a separate goal tool

#### Scenario: Human or agent needs deeper maintenance
- **WHEN** full validation or explicit compaction is required
- **THEN** the typed CLI performs it through the same service policy without expanding the default MCP inventory

#### Scenario: An agent restores or refreshes its worktree memory
- **WHEN** the packaged skill guides startup, resume or compaction recovery
- **THEN** it uses `atlas memory read` or opt-in `atlas_session_brief` recovery and routes the agent to the complete current governing skills
- **AND** it uses `atlas memory update` only for meaningful revision-conditional reflection, explicit retirement of obsolete facts, or a current checkpoint

#### Scenario: An operator checks retention or plans cleanup
- **WHEN** the operator uses `atlas memory status`, `atlas memory validate`, or `atlas memory compact`
- **THEN** status and validation provide content-free capacity and integrity evidence, the default compact invocation previews eligible cleanup without writing, and apply requires the observed database sequence

### Requirement: Host integration never crosses private or project boundaries
Lifecycle and recovery integration SHALL ignore transcript paths and private memory locations, bind the current workspace through ProjectAtlas root rules, remain offline, and never mutate host-global configuration, registries, memories, goals, or task state without an explicit owning host operation. Returned Memory Atlas content SHALL be labelled as reviewed project data and SHALL NOT override higher-priority host or repository instructions.

#### Scenario: Hook receives transcript and plugin paths
- **WHEN** host lifecycle input contains private transcript or plugin-data locations
- **THEN** ProjectAtlas ignores them for project context, resolves only the verified workspace/index, and fails closed for missing or wrong-root state

#### Scenario: Integration tests run on a clean host
- **WHEN** packaged host behavior is tested
- **THEN** isolated homes/configs prove recovery semantics while real host-global state remains unchanged

### Requirement: Existing host and ProjectAtlas behavior stays compatible
Existing CLI/MCP requests, normal session brief behavior, generated configs, purpose-led navigation, and supported host guidance SHALL retain their established defaults when Memory Atlas recovery is not requested. New output SHALL remain TOON-first and bounded, with JSON equivalence where supported.

#### Scenario: Pre-Memory Atlas client connects
- **WHEN** it uses existing tool names and request shapes
- **THEN** the runtime preserves compatible responses and does not require Memory Atlas initialization or follow-up calls

### Requirement: Parent assignment and agent progress use an explicit handoff

A supported host SHALL pass or return the admitted instance and worktree selectors through documented integration. Parent and child SHALL have an explicit CLI or MCP handoff for an existing compatible checkout. An unavailable route SHALL expose a portable manual handoff and no automatic write. ProjectAtlas SHALL NOT claim discovery or activity for agents absent from those sources.

#### Scenario: A parent delegates work with a new checkout
- **WHEN** the parent assigns a bounded task and registers the child against its actual worktree
- **THEN** the child can recover the task after resume, report a checkpoint, and publish an optional result for parent review
- **AND** the host retains authority over process and checkout lifecycle

#### Scenario: The host provides no valid agent identity
- **WHEN** a hook is unavailable or identity and worktree evidence conflict
- **THEN** ProjectAtlas offers explicit trusted-operator admission or a manual handoff and reports unavailable agent state without opening another agent's records

#### Scenario: Admission targets another checkout with unavailable writes
- **WHEN** the selected alias is missing, retired, replaced, uninitialized, incompatible, or read-only
- **THEN** ProjectAtlas returns the corresponding target state without implicit initialization, migration or worktree mutation, and the operator can use an explicit portable handoff

#### Scenario: A read-only reviewer receives a manual handoff
- **WHEN** the reviewer receives the bounded assignment and references in a host without a writable route
- **THEN** the reviewer can resolve those references in the exact checkout and return a bounded summary without claiming a persisted checkpoint
