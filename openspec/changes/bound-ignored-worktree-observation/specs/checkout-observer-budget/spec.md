## ADDED Requirements

### Requirement: Bound Center observer traversal and watch cost in ignored worktree directories

The observer SHALL bound traversal and watcher cost for excluded siblings while retaining included changes.

#### Scenario: Expected path

- **WHEN** the same checkout has zero, one or one hundred ignored sibling trees with nested dependencies
- **THEN** avoid recursive work on excluded subtrees, isolate sibling events and record startup, watchers, steady CPU and marker latency without requiring deletion.

#### Scenario: Failure control

- **WHEN** tracked content, negations, branch or ignore rules change or verification becomes uncertain
- **THEN** observe included edits, reconcile the watch set, expire stale activity and withhold Current until verified.
