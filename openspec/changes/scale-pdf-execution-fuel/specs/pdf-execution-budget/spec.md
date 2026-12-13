## ADDED Requirements

### Requirement: Single bounded execution allowance per PDF

The native runtime SHALL meter allocation, validation, extraction and output against one budget equal to 4096 units per input byte clamped to one through three billion units. Resumption SHALL preserve remaining work and all existing cancellation, deadline and admission checks.

#### Scenario: Larger tagged reports

- **WHEN** a checkout contains source and a generated tagged Writer inventory of 300, 450 or 600 rows within the execution deadline
- **THEN** CLI and MCP expose complete text, page locators and companion source
- **AND** a previous derived gap is reconsidered on upgrade and reused after successful recovery

#### Scenario: Bounded exhaustion

- **WHEN** the parser exhausts fuel before admission
- **THEN** publication fails atomically with the path and the original full document ceiling
- **AND** exhaustion after admission leaves explicit incomplete coverage without partial text, unless cancellation or a deadline requires failure

### Requirement: Reuse verified document extraction during refresh

Full and incremental publication SHALL share matching document facts across text and symbol staging within an 8 MiB temporary allowance and the aggregate publication budget.

#### Scenario: Matching PDF or DOCX

- **WHEN** a symbol job has retained evidence matching path, content hash and parser format
- **THEN** it projects the same summary, graph, locators and coverage without another document parse
- **AND** cancellation and final source verification remain mandatory

#### Scenario: Unavailable evidence or insufficient space

- **WHEN** evidence is absent, mismatched or cannot be retained within the allowance
- **THEN** the bounded source path remains available and extracted text alone never substitutes for the original document
