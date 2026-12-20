## ADDED Requirements

### Requirement: Explain incremental refresh limits and restore Follow after large source edits

The Center SHALL surface incremental closure limits and restore Follow only on verified recovery.

#### Scenario: Expected path

- **WHEN** a high-fanout edit returns dependency_closure_limit
- **THEN** label the last frame historical, pause Follow, explain the full scan cost and distinguish active refresh from manual action and absent catalog.

#### Scenario: Failure control

- **WHEN** refresh is slow, refused or succeeds after deletion and restore
- **THEN** bound retries and remain stale on failure. After verification restore the surviving marker and camera without reload or explain a missing target.
