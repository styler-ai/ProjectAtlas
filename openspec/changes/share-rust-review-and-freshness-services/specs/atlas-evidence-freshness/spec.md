## ADDED Requirements

### Requirement: Share Rust services and coordinate architecture reviews, live updates and token reporting across ProjectAtlas and AtlasArchitect

Rust services SHALL coordinate evidence, assessments, accepted intent and usage independently across ProjectAtlas and AtlasArchitect.

#### Scenario: Agent builds the model from project evidence

- **WHEN** an indexed application has no prepared catalog
- **THEN** expose its entry points, boundaries, reviewed purposes, contracts and evidence gaps to the assigned agent. The agent can propose responsibilities and relationships with scoped references and a rationale. Check those references against the current checkout and keep interpretation distinct from reviewed decisions. Without an agent retain the verified evidence and show pending interpretation.

#### Scenario: Cross-application edit

- **WHEN** Orders changes the API used by Payments without an import edge
- **THEN** invalidate both endpoints, affected ancestors and removed edges once, keep the prior map labeled until verified, and queue the affected review even without an existing finding.

#### Scenario: Assessment at a safe checkpoint

- **WHEN** a material change survives coalescing through the next checkpoint or an authorized review is requested
- **THEN** an assigned agent assesses evidence and alternatives once per current scope. With no agent retain pending work. A timer, save, passing build or lint result cannot accept intent or resolve a finding.

#### Scenario: Overlapping claims

- **WHEN** a claim expires, a session resumes or an old worker replies after reassignment
- **THEN** revalidate identity and revision, deduplicate retries, retain stale work as a draft and keep current work outstanding without holding a transaction across the wait.

#### Scenario: Accepted exception

- **WHEN** new evidence affects a deferred, accepted or resolved finding
- **THEN** retain its ID, history and reasons, flag reassessment and require review and successful verification before resolution.

#### Scenario: Task-only input

- **WHEN** a published checkpoint or OpenSpec row changes while GitHub is offline
- **THEN** update only the affected task projection, retain last successful issue sync and show conflicts without remote writes or graph rebuilds.

#### Scenario: Subscribed issue metadata

- **WHEN** two clients watch the same authorized issue
- **THEN** coalesce conditional requests initially at 60 seconds, honor rate limits and back off toward five minutes or longer, with explicit refresh available.

#### Scenario: Repository totals

- **WHEN** a sibling records eligible usage before any CLI report and two windows are visible
- **THEN** synchronize each changed origin once, target visible refresh within five seconds and match CLI and TUI for identical scope and range. Separate signed estimates, deduplicated overview and gross trends.

#### Scenario: Partial coverage

- **WHEN** an origin becomes unavailable or retired across midnight or resume
- **THEN** preserve attribution, show missing origins and last successful sync, keep exact checkout reads local and never count reading the report as savings or billing.

#### Scenario: No UI or hooks

- **WHEN** the Center is closed and hooks are unavailable
- **THEN** recover outstanding reviews through bounded read-only commands without an agent invocation or an always-on server.

#### Scenario: Wrong root

- **WHEN** an explicit project_path conflicts with the checkout or grant
- **THEN** fail closed without falling back to the process directory or reading a sibling store.

#### Scenario: Missing index

- **WHEN** a read targets an uninitialized worktree
- **THEN** return an actionable missing-index result for that exact worktree without creating an index or scanning.

#### Scenario: No implicit mutation

- **WHEN** a caller inspects selection, status or evidence without write authority
- **THEN** leave project files, decisions, tasks, indexes and host grants unchanged. Require an explicit authorized operation for changes.
