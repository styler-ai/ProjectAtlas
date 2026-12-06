## Purpose

Preserve actionable bounded parser failure diagnostics and a supported unprivileged worker launch without weakening containment.

## ADDED Requirements

### Requirement: Worker diagnostics retain actionable bounded causes
The parser supervisor SHALL distinguish exact protocol fences from human diagnostics, retain a diagnostic prefix up to the existing stderr cap with truthful truncation context, and signal failure immediately on fence-prefix divergence, never waiting for newline or EOF. It SHALL preserve admission ordering, cancellation, original deadlines, bounded memory and process-tree cleanup.

#### Scenario: Cause extends beyond a fence block
- **WHEN** a worker emits a diagnostic whose actionable cause follows byte 32
- **THEN** CLI/MCP failure reporting retains that cause within the configured existing diagnostic bound, including fragmented reads, with the typed failure retaining shared bounded capture and rendering its current prefix plus saturating observed-byte/truncation metadata after cleanup

#### Scenario: Flood or stalled diagnostic
- **WHEN** a worker exceeds the diagnostic cap or leaves stderr open after partial output
- **THEN** retained memory remains bounded, failure and cancellation do not await unbounded EOF, truncation is identified, and owned termination/cleanup remain bounded

#### Scenario: Normal fences and Windows admission
- **WHEN** the worker emits accepted fences or the Windows broker admission prefix
- **THEN** normal request ordering and admission remain successful, while partial or wrong fences and invalid admission fail closed

### Requirement: Unprivileged Linux launch clears inherited-only capabilities in the worker
On supported Linux the supervisor SHALL clear an otherwise unprivileged worker's inherited-only capabilities before exec and independent admission. Parent and unrelated-child state SHALL remain unchanged. Root, mixed identities and nonzero permitted/effective/ambient sets SHALL remain refused; failed checks or clearing SHALL refuse launch, and the worker SHALL independently verify zero capabilities after exec.

#### Scenario: Ordinary inherited-only host
- **WHEN** a non-root consistent-identity host has nonzero inheritable capabilities and zero permitted, effective and ambient sets
- **THEN** parser verify, enable, scan and CLI/MCP watch use a zero-capability worker and succeed through the real optional-parser lifecycle without requiring a caller-side privilege-clearing wrapper

#### Scenario: Privileged or unsanitized state
- **WHEN** a privileged launch or direct unsanitized worker violates admission
- **THEN** it refuses before parser work without weakening sandbox restrictions or modifying parent state

#### Scenario: Unsupported or unaffected platform
- **WHEN** execution uses Windows broker containment or a platform without optional-pack activation
- **THEN** its accepted admission, capabilities and refusal behavior remain unchanged

#### Scenario: Failure preserves publication
- **WHEN** a worker fails after initialization or during refresh
- **THEN** the last complete publication, project identity and approved purposes survive, and supported retry after correcting the condition remains available
