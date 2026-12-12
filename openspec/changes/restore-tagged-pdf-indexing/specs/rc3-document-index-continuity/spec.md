## ADDED Requirements

### Requirement: Ordinary tagged PDFs retain bounded publication

Ordinary tagged PDF tables within the extraction envelope SHALL pass structural admission under the existing validation and finite budgets. The published index SHALL retain exact extracted facts or explicit file-local incomplete coverage for a resource stop after safe admission.

#### Scenario: Tagged and untagged copies of a normal table

- **WHEN** a repository contains ordinary source and a supported valid tagged table, including the reproduced four- and five-page tables, and an equivalent untagged control
- **THEN** initialization and full refresh publish the ordinary source and expose verified extracted text, page locators and complete coverage for the named tagged fixtures through CLI and MCP
- **AND** an independent ordinary tagged fixture meets the same outcome, and a separate admitted resource-stop control still retains explicit incomplete coverage

#### Scenario: Incremental admission in a compatible project

- **WHEN** an ordinary tagged PDF is added to a project with an existing valid generation and approved purpose
- **THEN** incremental refresh converges with a full refresh, retains the project identity and approved purpose, and verifies a repeat unchanged refresh

#### Scenario: An unchanged PDF recovers after a parser upgrade

- **WHEN** a compatible project with an approved document purpose already published an incomplete PDF that the updated parser can now extract
- **THEN** the ordinary upgrade and freshness workflow re-extracts the unchanged PDF, persists complete coverage and page text, and retains the project identity and approved purpose
- **AND** authored project memory, agent checkpoints, and assignment revisions remain intact
- **AND** reopening exposes the updated text and page locators, and a repeat unchanged refresh reuses that publication

#### Scenario: A development scan includes the rendering-limit fixture

- **WHEN** the repository's pre-push source scan uses the default workspace development build and the admitted PDF rendering-limit fixture under native verification conditions
- **THEN** the scan publishes the repository and reports the fixture's document-local execution-fuel gap under the existing parser resource envelope
- **AND** an expired parser execution deadline, shared deadline, or shared cancellation still produces a fatal document diagnostic

### Requirement: Search exposes incomplete document coverage

CLI and MCP lexical search SHALL expose incomplete coverage when a selected document has a recorded text extraction gap. Search counts SHALL continue to describe the persisted text scanned for the query, with document coverage evaluated from the same publication and subject to the same selection and resource bounds.

#### Scenario: A search has no retained matches in an incomplete document

- **WHEN** a literal search selects a PDF with a retained extraction gap and returns zero matches from persisted text
- **THEN** the response identifies the incomplete document coverage alongside the observed count, including through both the exact lexical fallback and FTS candidate selection
- **AND** selecting only a complete companion source does not report the excluded document's coverage gap

#### Scenario: Bare filename selects documents at multiple levels

- **WHEN** a caller uses a bare filename as the file pattern and that filename occurs at the root and under nested directories
- **THEN** the text search routes and document coverage projection use the same path selection as file discovery
- **AND** unrelated paths do not consume the bounded FTS candidate limit for a literal basename
- **AND** an exact relative path with a directory selects only the matching path

#### Scenario: An index refresh finishes during an active read

- **WHEN** a refresh publishes recovered document text while a reader holds the preceding publication
- **THEN** the active reader sees its original text and coverage together, and a new read sees the recovered text and updated coverage together

### Requirement: Fatal document diagnostics name the affected file

A document admission or extraction failure that prevents publication SHALL identify the affected document by repository-relative path, stage and typed reason. Existing atomic publication retention and shared operation controls SHALL apply.

#### Scenario: A bounded stop or detected malformed content

- **WHEN** the parser detects a structural refusal, reaches its finite limit before safe admission, or encounters a shared cancellation or deadline
- **THEN** the existing typed failure and atomic retention rules apply, and a document-specific error identifies the affected path
- **AND** an admitted document-local resource stop reports incomplete coverage without fabricated text

#### Scenario: An indexed document exceeds its input byte limit

- **WHEN** a selected PDF or DOCX exceeds the extractor's input byte limit before decoding
- **THEN** the structured error identifies the document, the parser's input byte limit, and the known observed and maximum byte counts
- **AND** the limit is distinguishable from the operation's aggregate source-byte budget

#### Scenario: A failed background task names a long document path

- **WHEN** a fatal document error is exposed by CLI or synchronous MCP, or retained in an MCP background task status
- **THEN** the structured diagnostic includes the full repository-relative path and typed reason
- **AND** the existing bounded task error string keeps the reason and a recognizable path suffix when the full path does not fit
