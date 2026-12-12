## ADDED Requirements

### Requirement: Compiler configuration without a root uses defaults

The configured ECMAScript resolver SHALL treat a repository-local `tsconfig.json` or `jsconfig.json` without a JSONC root as an empty configuration object through both initial and incremental indexing.

#### Scenario: An empty nested configuration is applicable

- **WHEN** a recognized compiler configuration contains no JSONC root, including empty, whitespace-only, and comment-only input with or without a supported UTF-8 byte order mark
- **THEN** indexing can publish using the default compiler configuration, and that nearest configuration supplies no parent aliases or base URL of its own

#### Scenario: A present invalid configuration remains an error

- **WHEN** a recognized compiler configuration contains a present non-object root, malformed syntax, invalid UTF-8, an invalid target, or work beyond the configured resource bounds
- **THEN** the existing typed failure applies and no partial graph publication replaces the last complete generation

#### Scenario: The applicable configuration changes

- **WHEN** a nested config changes between an empty configuration and an applicable parent by adding or removing the nested file
- **THEN** the next complete graph generation reflects the changed scope and normal CLI and MCP queries agree
