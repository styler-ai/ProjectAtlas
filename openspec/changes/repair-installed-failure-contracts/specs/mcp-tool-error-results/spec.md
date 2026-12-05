## Purpose

Keep MCP operation status truthful while preserving typed recovery content and successful report compatibility.

## ADDED Requirements

### Requirement: Actual tool errors use the MCP error result
The shared MCP conversion SHALL return isError=true for every actual command error and SHALL preserve the existing typed recovery content, legacy relation details and standard tool-error transport. It SHALL preserve successful command reports without interpreting their text as an error.

#### Scenario: Ordinary execution or validation failure
- **WHEN** a missing-file summary, invalid relation view or failed refresh reaches the shared command conversion
- **THEN** the real stdio result has isError=true, retains its actionable typed body and leaves the server available for a later successful request

#### Scenario: Root and index recovery
- **WHEN** wrong-root, missing-index, stale-index or schema recovery produces a command error
- **THEN** the error flag agrees with the failed operation, the existing typed next-call data is preserved, and no implicit root substitution, scan, migration or authored-state mutation occurs

#### Scenario: Successful typed status
- **WHEN** a successful command returns a report containing warnings or typed recovery/status information without a command error
- **THEN** its result remains successful with unchanged body semantics

#### Scenario: Legacy bounded relation refusal
- **WHEN** the existing legacy relation bound rejects a request
- **THEN** its accepted detailed-navigation guidance and error result remain compatible
