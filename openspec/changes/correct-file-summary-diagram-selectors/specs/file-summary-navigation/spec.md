## ADDED Requirements

### Requirement: Link the file summary diagrams to the service entry point actually called by MCP

Flow and Sequence SHALL identify the selected-source entry point used by the file summary handler.

#### Scenario: Expected path

- **WHEN** the handler uses build_file_summary_from_source_with_selection
- **THEN** Resolve checkout and file opens the resolver called by the handler. Both Build file summary and Summary service open the matching source and explain selection, with consistent Follow markers on the same checkout.

#### Scenario: Failure control

- **WHEN** an existing but unrelated compatibility wrapper is substituted
- **THEN** fail the navigation check despite declaration validity and retain the compatibility API.
