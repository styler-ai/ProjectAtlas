## ADDED Requirements

### Requirement: The locked candidate passes current dependency policy
ProjectAtlas SHALL ship dependency versions accepted by the current advisory and registry policy on supported targets. Any duplicate-version exclusion SHALL name the exact dependency line and its owning paths. Advisory triage SHALL distinguish selected features, supported builds and reachable callers from package-level matches.

#### Scenario: Locked candidate uses updated registry packages
- **WHEN** the current all-feature supported-target audit runs on the candidate lockfile
- **THEN** the advisory, registry, license, source and duplicate-version gates pass under the repository policy

#### Scenario: The repository validates authored diagrams
- **WHEN** a locked installer restores the Mermaid validator dependencies and IssueOps checks an authored diagram
- **THEN** the existing npm advisory policy passes and the same bounded parser accepts valid diagrams and rejects invalid syntax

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

### Requirement: Windows release extraction works across PowerShell editions
The Windows installer SHALL extract the checksum-verified release ZIP in its private staging directory using the host runtime's supported ZIP API, independently of inherited PowerShell archive modules. It SHALL preserve runtime version validation and release-only refusal.

#### Scenario: An inherited module is incompatible with Desktop PowerShell
- **WHEN** Desktop PowerShell starts the installer with an inherited module path that selects an incompatible archive cmdlet and the downloaded release ZIP passes checksum validation
- **THEN** the installer extracts the archive and validates the packaged runtime through the existing installation path

#### Scenario: The archive checksum is wrong
- **WHEN** the downloaded archive fails checksum validation in release-only mode
- **THEN** the installer reports the checksum mismatch and refuses to extract the archive or fall back to an ambient runtime

#### Scenario: The extracted executable is invalid
- **WHEN** extraction succeeds and the executable fails runtime validation in release-only mode
- **THEN** the installer reports an invalid release runtime and refuses ambient runtime fallback
