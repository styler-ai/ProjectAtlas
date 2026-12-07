## ADDED Requirements

### Requirement: The locked workspace uses the patched serialization dependency

The supported workspace SHALL resolve `serde_json` at 1.0.157 or later and preserve the existing CLI and MCP serialization contracts under that resolution.

#### Scenario: Locked all-feature validation admits the patched dependency

- **WHEN** the workspace is audited with the repository's locked all-feature dependency check
- **THEN** the resolved `serde_json` version satisfies the patched floor and the audit passes without an exception for RUSTSEC-2026-0649

#### Scenario: Native commands and MCP retain their observable behavior

- **WHEN** the native CLI and MCP exercise repository commands using the patched workspace resolution
- **THEN** the established JSON and TOON output contracts and scoped SQLite effects pass their existing end-to-end checks
