## ADDED Requirements

### Requirement: Return actionable recovery for default symbol relations on the RC1 MCP handler

Symbol relations SHALL distinguish valid requests exceeding the decode budget from malformed caller limits.

#### Scenario: Expected path

- **WHEN** the RC1 handler symbol is requested at default limits or one row
- **THEN** return bounded evidence with a valid continuation or an explicit terminal reason and tested safe recovery, preserving direction and selector.

#### Scenario: Failure control

- **WHEN** a caller supplies invalid limits or a long identity exceeds a safe page
- **THEN** distinguish invalid inputs from budget exhaustion without increasing ceilings, silently skipping rows or repeating a non-progressing cursor.

#### Scenario: Wrong root

- **WHEN** an explicit project_path conflicts with the checkout or grant
- **THEN** fail closed without falling back to the process directory or reading a sibling store.

#### Scenario: Missing index

- **WHEN** a read targets an uninitialized worktree
- **THEN** return an actionable missing-index result for that exact worktree without creating an index or scanning.

#### Scenario: No implicit mutation

- **WHEN** a caller inspects selection, status or evidence without write authority
- **THEN** leave project files, decisions, tasks, indexes and host grants unchanged. Require an explicit authorized operation for changes.
