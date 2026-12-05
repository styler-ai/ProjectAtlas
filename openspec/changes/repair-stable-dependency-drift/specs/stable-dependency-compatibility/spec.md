## ADDED Requirements

### Requirement: The locked candidate passes current dependency policy
ProjectAtlas SHALL ship dependency versions accepted by the current advisory and registry policy on supported targets. Any duplicate-version exclusion SHALL name the exact dependency line and its owning paths. Advisory triage SHALL distinguish selected features, supported builds and reachable callers from package-level matches.

#### Scenario: Locked candidate uses updated registry packages
- **WHEN** the current all-feature supported-target audit runs on the candidate lockfile
- **THEN** the advisory, registry, license, source and duplicate-version gates pass under the repository policy

### Requirement: Dependency updates preserve supported installed behavior
The updated MCP SDK, SQLite library, filesystem wrappers, signature library and Wasm runtime SHALL preserve the existing authority boundaries and supported public contracts.

#### Scenario: A stdio client starts and navigates
- **WHEN** a real stdio client initializes, discovers tools, and issues representative successful and refused requests
- **THEN** discovery and response contracts remain compatible with the supported adapter behavior

#### Scenario: A project uses existing SQLite state
- **WHEN** the candidate opens a supported existing database with authored state and active WAL data
- **THEN** normal reads, writes, reopen and backup preserve project identity and authored state without a dependency-driven schema change

#### Scenario: Existing document and filesystem operations run
- **WHEN** the candidate extracts bounded PDF evidence or performs supported filesystem metadata and repair operations
- **THEN** existing limits, successful results and fail-closed behavior are preserved

#### Scenario: A signed snapshot is exchanged
- **WHEN** a supported existing derived snapshot is signed and verified through the normal adapter
- **THEN** the accepted signature format and explicit trust policy still accept authorized content and refuse tampered or untrusted content
