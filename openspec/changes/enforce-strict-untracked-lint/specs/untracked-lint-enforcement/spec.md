## ADDED Requirements

### Requirement: Make strict untracked lint enforce its check without the report flag

Strict untracked lint SHALL enforce policy independently of optional reporting or explicitly reject an unsupported combination.

#### Scenario: Expected path

- **WHEN** a disallowed path exists and strict mode is selected with or without reporting
- **THEN** fail consistently with matching classification counts when reported, or explicitly reject an unsupported pairing. Strict alone cannot pass unchecked.

#### Scenario: Failure control

- **WHEN** only reporting is enabled, neither flag is set or all paths are permitted
- **THEN** keep reporting advisory, preserve the inexpensive default and avoid false failures on permitted fixtures.

#### Scenario: Wrong root

- **WHEN** an explicit project_path conflicts with the checkout or grant
- **THEN** fail closed without falling back to the process directory or reading a sibling store.

#### Scenario: Missing index

- **WHEN** a read targets an uninitialized worktree
- **THEN** return an actionable missing-index result for that exact worktree without creating an index or scanning.

#### Scenario: No implicit mutation

- **WHEN** a caller inspects selection, status or evidence without write authority
- **THEN** leave project files, decisions, tasks, indexes and host grants unchanged. Require an explicit authorized operation for changes.
