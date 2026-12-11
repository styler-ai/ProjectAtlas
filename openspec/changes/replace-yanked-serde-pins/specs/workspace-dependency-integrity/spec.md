## ADDED Requirements

### Requirement: The locked workspaces use the admitted Serde releases

The root workspace and the standalone vendored ignore test workspace SHALL use admitted Serde-family versions at or above 1.0.230, with existing dependency edges and CLI and MCP behavior preserved.

#### Scenario: Locked validation uses the refreshed resolution

- **WHEN** the workspace runs the locked all-feature dependency policy and the vendored ignore crate runs its locked standalone test suite
- **THEN** both runs use the admitted versions and pass their existing checks

#### Scenario: Native commands and MCP retain the existing contracts

- **WHEN** the installed CLI and MCP exercise repository commands on the refreshed resolution
- **THEN** the established JSON and TOON output and scoped Memory Atlas effects pass their existing end-to-end checks
