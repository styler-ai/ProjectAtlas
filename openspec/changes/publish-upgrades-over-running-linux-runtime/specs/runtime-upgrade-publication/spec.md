## ADDED Requirements

### Requirement: Upgrade the Linux plugin runtime while an MCP process is running

The installer SHALL safely replace an owned Linux executable while its previous process is running.

#### Scenario: Expected path

- **WHEN** a live stdio process holds the previous executable
- **THEN** allow it to finish or give restart instructions, use the verified new binary on fresh invocations and reconcile the forwarder, registry and generated configs.

#### Scenario: Failure control

- **WHEN** writers race, ownership changes, staging is interrupted or final verification fails
- **THEN** avoid overwriting an unrelated or newer destination, retain a usable installation and preserve user files and databases.
