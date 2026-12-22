## ADDED Requirements

### Requirement: Make strict untracked lint enforce its check without the report flag

Strict untracked lint SHALL enforce policy independently of optional reporting.

#### Scenario: Expected path

- **WHEN** a disallowed path exists and strict mode is selected with or without reporting
- **THEN** fail consistently in CLI JSON, CLI TOON and MCP. Show a diagnostic on failure. Include counts and disallowed paths only when reporting is requested.

#### Scenario: Failure control

- **WHEN** only reporting is enabled, neither flag is set or all paths are permitted
- **THEN** keep reporting advisory, preserve the inexpensive default and avoid false failures on permitted fixtures.

#### Scenario: Wrong root

- **WHEN** an explicit project_path conflicts with the checkout or grant
- **THEN** return the typed `project_mismatch` error before reading inventory purposes. Never fall back to the process directory or read a sibling store.

#### Scenario: Missing index

- **WHEN** a read targets an uninitialized worktree
- **THEN** return the documented missing-index result (`index: null`) for that exact worktree. Evaluate the requested filesystem checks without building or updating an index. Document how to initialize that checkout explicitly.

#### Scenario: No implicit mutation

- **WHEN** a caller inspects selection, status or evidence without write authority
- **THEN** leave project files, decisions, tasks, indexes and host grants unchanged. Require an explicit authorized operation for changes.
