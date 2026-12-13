## ADDED Requirements

### Requirement: RC1 reconciles the Cargo and installer updates

The workspace SHALL retain the existing locked dependency policy across the Cargo update proposed in #813. All CI and release uses of taiki-e/install-action SHALL resolve to the reviewed v2.90.19 commit from #795.

#### Scenario: Locked resolution changes a duplicate version

- **WHEN** the updated workspace resolves both syn 2 and syn 3
- **THEN** the all-feature dependency check admits only the reviewed duplicate version and rejects stale exceptions or unreviewed duplicates

#### Scenario: Release and CI use the same installer

- **WHEN** the protected jobs run with the updated workflow files
- **THEN** every installer action reference uses the same full upstream commit and preserves the existing tool selection and permissions

#### Scenario: Accept the new baseline

- **WHEN** the release owner evaluates the dependency change
- **THEN** locked checks on Linux, Windows and both macOS architectures preserve the CLI, MCP, parser and installer contracts and the reviewer reconciles outstanding Dependabot alerts and proposals
