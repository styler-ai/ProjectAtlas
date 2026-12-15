## ADDED Requirements

### Requirement: Bounded startup and recovery instructions

The packaged skill SHALL remain within 30,000 UTF-8 bytes with LF line endings and preserve exact checkout selection, safe recovery, bounded navigation, evidence limits and trusted skill resolution. The skill and command guide together SHALL stay within 37,500 normalized bytes. Consolidation SHALL NOT shift the removed text into the short CLI guide.

#### Scenario: Parent or child resumes

- **WHEN** a parent or child agent resumes after compaction
- **THEN** the complete skill directs it to recover its own checkout and current assignment, follow the applicable CLI or MCP route and verify exact evidence without resetting or indexing a fresh checkout

#### Scenario: The package is rebuilt

- **WHEN** the packaged skill is checked
- **THEN** the routing checks and byte limit apply to the same asset the installer verifies and the command guide remains available
