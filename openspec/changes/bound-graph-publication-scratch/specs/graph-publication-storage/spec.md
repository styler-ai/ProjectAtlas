## ADDED Requirements

### Requirement: Full graph publication owns its rollback boundary

When replacing a complete graph during a generation change, Atlas SHALL use the enclosing generation transaction without an additional graph-wide savepoint. Both typed staging and in-memory input SHALL validate identities, constraints and evidence before publication. A failing writer SHALL lose its ability to commit partial work. A borrowed replacement SHALL retain its existing local rollback semantics.

#### Scenario: Populated upgrade

- **WHEN** a policy change rederives a populated checkout
- **THEN** the complete graph, resolution keys, source evidence and original indexes publish together
- **AND** unchanged subsequent refreshes reuse the new publication

#### Scenario: Cancellation or late failure

- **WHEN** cancellation, an expired deadline or SQL failure occurs after destructive graph work
- **THEN** an independent reader retains the previous generation, indexes and authored state
- **AND** a retry can publish successfully without a reset

#### Scenario: Resource regression

- **WHEN** the same representative populated fixture is upgraded
- **THEN** compare peak temporary storage, write volume, elapsed time and retained generation with the failing control
- **AND** complete the large refresh within the existing automatic budget without moving the rollback journal into unbounded memory
