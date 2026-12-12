## ADDED Requirements

### Requirement: Git's null-device token disables the selected direct configuration level

ProjectAtlas SHALL interpret the exact Git-documented `/dev/null` value of `GIT_CONFIG_GLOBAL` or `GIT_CONFIG_SYSTEM` as an explicit disable of that configuration level. It SHALL retain the original value as policy evidence and exclude the disabled selection from content reads and watch scopes. The existing supported path, precedence, default excludes, and regular-file admission rules SHALL continue to apply to all other selected inputs.

#### Scenario: Either level is disabled independently

- **WHEN** an operator uses the exact token for one level and supplies an ordinary applicable input for the other level
- **THEN** initialization, source selection, and documentation resolution apply the remaining level and the existing local rules
- **AND** a disabled global level does not fall back to ordinary XDG or home global configuration, while the existing default excludes behavior still applies when no remaining value configures an excludes file

#### Scenario: Ordinary names and unsupported content paths

- **WHEN** a selected input is a supported regular file with a similar name, a regular alias, or an unsupported device or stream supplied as an actual content path
- **THEN** regular files retain existing behavior and the non-regular content inputs retain typed refusal without publishing partial policy results

#### Scenario: Reconciliation across supported policy selection changes

- **WHEN** a compatible project refreshes with a direct level switched between an ordinary config path and the explicit disable token across process starts
- **THEN** CLI and MCP full and incremental reconciliation agree on source membership and document outcomes, preserve project identity and approved purposes, and reach a verified unchanged refresh under repeated settings
- **AND** continuous observation retains coverage for the remaining ordinary policy inputs and omits the disabled selection
