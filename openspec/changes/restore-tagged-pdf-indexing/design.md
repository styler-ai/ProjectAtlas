# Restore tagged PDF indexing

## Goals / Non-Goals

Allow ordinary tagged PDFs to publish with exact text or truthful incomplete coverage when safe admission has completed. Preserve source, document, cancellation and atomic publication boundaries. Keep DOCX behavior, existing selected-content validation and the resource envelope governed by their current contracts.

## Decisions

Use paired Chromium fixtures with the same rendered text. The 150-row pair has four pages and matches rendered text byte for byte. The untagged document has 17 indirect objects and 37,127 bytes of decoded page content. The tagged document has 1,075 indirect objects and 51,616 bytes of decoded page content. The tagged one-row control passes, and the tagged 150- and 200-row cases stop before the guest's admission notification. These observations prioritize object loading, structure traversal and page-content validation for measurement.

The committed and instrumented guests agree on the result for all five controls at the production 500 million fuel limit. With the same 10-second ceiling and a separate diagnostic-only 2 billion fuel allowance, the tagged and untagged documents produce byte-identical page records for each row count. The probe records fuel at the end of each stage, including the input allocation. Values below are rounded to the nearest million.

| Fixture | After object load | At admission | After extraction |
| --- | ---: | ---: | ---: |
| 150 rows, untagged | 7 M | 84 M | 242 M |
| 150 rows, tagged | 421 M | 544 M | 755 M |
| 200 rows, untagged | 8 M | 111 M | 317 M |
| 200 rows, tagged | 559 M | 722 M | 999 M |

Eager object loading accounts for about 77% of the fuel before admission in both tagged cases. The 150-row input runs out after validating the second page and before completing the third. The 200-row input runs out inside object loading. The comparison used the pinned guest and Wasmi versions, production memory and resumable slice limits, and a release-mode native probe. The diagnostic allowance does not change the shipped parser ceiling.

An independent LibreOffice Writer export reproduced the failure. Its 150- and 200-row tagged tables both fail before admission at 500 million fuel. Their untagged counterparts finish and render identical visible text. The 45-row tagged control finishes at about 306 million fuel. The exact published v0.5.1 Linux package and the later held RC1 baseline both reproduce the Chromium 150-row and Writer 200-row failures through native initialization. Both report `parser_fuel` without the relative document path and leave the initial generation unpublished. The untagged versions succeed on both builds.

An isolated release build using speed optimization and full link-time optimization reduced the cost without changing guest source semantics. Speed optimization alone took about 559 and 739 million fuel for the tagged Chromium inputs. Adding link-time optimization reduced those figures to 507 and 670 million. The same combined profile took 645 and 851 million fuel for the larger tagged Writer inputs. At 500 million fuel it still left both larger Chromium inputs and the 150-row Writer input incomplete after admission, while the 200-row Writer input failed before admission. A provisional 1 billion fuel cap completed all eight named probe cases with matching page records, the same time and memory limits, and the same 10,000-fuel checkpoint granularity. This is diagnostic evidence for a candidate, pending native validation.

Use speed optimization without cross-crate link-time optimization. The initial full-LTO guest matched two local checkout paths but failed the hosted byte check. Moving the same locked Cargo registry sources locally reproduced the exact hosted binary. The two builds assigned different offsets to panic location records from the standalone and Rust standard library copies of hashbrown, and their references changed with them. A thin-LTO trial also differed across checkout paths. The speed-optimized guest without LTO produced the same 1,310,962 bytes at two clean checkout paths and with the relocated Cargo registry. Under the 1 billion fuel cap it completed all eight named cases, including the 200-row Writer example at about 940 million fuel. The 600-row control still ran out during rendering after safe admission. The existing 10-second deadline, 64 MiB guest memory ceiling, and 10,000-fuel checkpoints apply. Task 2.3 requires protected source and installer verification on Linux, Windows, Intel macOS, and Apple Silicon.

The repository's required pre-push scan with the initial full-LTO guest exposed a separate host build cost. On Linux, an isolated scan with the rendering control hit the execution deadline in 10.681 seconds with the unoptimized development interpreter. The release runtime published the same input in 1.340 seconds with an execution-fuel gap. Development optimization level 2 for Wasmi published the isolated input in 3.993 seconds and completed the full repository scan. Use the same admitted 600-row rendering control in native tests for both profiles. The earlier synthetic debug control reached fuel exhaustion before admission once interpreter execution was faster. Keep the fixture in normal source discovery and preserve fatal handling for the parser's execution deadline and for shared operation cancellation and deadlines.

Use Wasmi optimization level 1 in the development profile. With both the initial and reproducible guest, the protected Windows cold test crashed after module translation at level 2. A comparison on one Windows runner using the reproducible guest repeated the native access violation at level 2 in the original and traced tests. The traced run reached the first guest extraction after fixture construction, instantiation, allocation, and input write. Levels 0 and 1 completed the same minimal and opaque-image fixtures with exact text. All four runs used portable dispatch, and level 2 enabled Wasmi's speed configuration. On Linux, level 1 passed the native development CLI and MCP document tests. It published the 600-row rendering control and both 43-page prose inputs with companion source and checked fuel gaps. Protected CI reruns the original cold test with the selected workspace profile. The release profile retains its existing interpreter settings.

Preserve the existing structure-tree and marked-content checks for rendering replacements. Before adopting a finite fuel adjustment, verify representative native resource ceilings, cancellation and existing negative controls. Keep the existing safe admission checkpoint after required structure and invoked Form validation. Preserve the typed distinction between a document parser limit, detected malformed content and shared operation cancellation.

Use valid diagnostic controls that vary structure-tree size, ordinary marked-content operations and eager object loading independently when comparing a loader optimization. Keep diagnostic instrumentation out of the shipped guest. Record the last completed stage, consumed fuel, peak guest memory and cold module translation separately.

The named tagged reproductions and an independently generated ordinary tagged fixture should retain exact expected extracted text, page locators and complete coverage. Reuse existing incomplete document coverage for a separate admitted resource-stop control. Improve failure reporting at the native adapter where the extractor still has the repository-relative path, preserving the original typed work and parser errors. Check native init, scan and watch results together because they share the parser and publication owner.

Carry the original document resource limit alongside the path when CLI or MCP reporting translates it into an indexing resource. Preserve the underlying shared work error as the cancellation source so task status still recognizes cooperative cancellation. Check synchronous structured results and background task status for usable path and reason, including a bounded message for consumers that render the existing string.

The Linux adapter trial identified two places that dropped the path. Early input-size admission produced a generic source-byte error, and fatal extraction translated the parser error after the path had left scope. The isolated native build reported the exact path and reason through CLI initialization, scan, and watch, synchronous MCP scan and watch, and a failed MCP background task. An oversized input reported its document byte limit and retained the previous publication. A corrected tagged PDF published on the next watch. A path longer than the task's message limit reproduced loss of both the reason and the filename. The revised task response kept both in the bounded string and the exact path in structured detail.

A separate untagged 250-row Writer fixture established the compatible predecessor state through the published v0.5.1 Linux package and the held release baseline. Both published the companion source and recorded the PDF as incomplete after safe admission, with no PDF page facts or retained text. The same bytes complete under the optimized guest in the probe. Retain the published database and its approved document purpose for the upgrade check.

The Linux trial verified complete persisted text and exact locators for the named Chromium and Writer inputs through native CLI initialization and refresh. MCP retrieved the new text and the separate large document's typed coverage gap. On a copied compatible predecessor database, the same parser trial preserved project identity and the approved purpose but parsed zero documents on refresh and reused the older PDF gap. Advancing the existing derivation version in a second trial triggered one full reconciliation and restored all 256 text facts and the fifth-page locators from the unchanged PDF. The project identity and approved purpose survived, and the next refresh indexed zero text and parsed zero symbols.

A larger ordinary Writer export supplies a separate control for an accepted resource stop. At the provisional cap, the full-LTO trial guest finished the 450-row table at about 797 million fuel. It admitted the 600-row table at about 330 million fuel and ran out during rendering. A measurement-only allowance ran that same table to completion at about 1.058 billion fuel. Use the larger fixture to verify that the product still reports file-local incomplete coverage at the configured cap.

A separate eight-page Writer report verified compatibility outside the table
fixtures. The published Linux runtime and the trial each indexed the same
complete text and all eight page locators in tagged and untagged exports.

A representative Chromium report with 400 short sections across 43 pages
exercised the prose volume in the issue. Both exports stopped at admission in
the previous held Linux package. The canonical Linux candidate published the
repository for both exports and retained the companion source. A search for
the last section returned zero persisted matches and an explicit file-local
execution-fuel gap for the selected PDF in each publication.

The existing optimized fuel-limit end-to-end fixture now completes at the provisional cap, and its assertion for missing text correctly fails. In the native Linux trial, replacing only that resource-stop fixture with the 600-row table made the end-to-end test pass, including the existing valid path-heavy control and the later malformed-input, atomic retention and repair checks. The separate end-to-end test for the rendering resource limit also passed with the provisional guest.

Extend the existing optimized document navigation contract so it runs the same regressions in protected source CI and the native installer rehearsal. Compare the paired Chromium documents' complete indexed text and final page-local locator, then add a tagged Writer export through MCP and verify its searchable text and locator. The test also checks that both lexical search paths report the selected document's extraction gap even when persisted text yields zero matches. Verify the pinned fixture inputs from their recorded source recipes and exporter settings.

The uninstrumented full-LTO trial guest built from the pinned source reproduced byte-identically from two clean Linux checkout paths that shared a Cargo registry. It emitted the same complete page records for nine fixtures and retained the 600-row rendering limit in the release-mode probe. The isolated native symbols crate passed its 41 PDF tests and the separately run cold-start test with that guest and cap. The full-LTO trial Linux CLI also met the existing resource ceilings across three runs of the 64-PDF and 64-DOCX suite. Use exact page text and locator records and the explicit document gap reason for extraction verification. Structural relationship coverage describes a different contract.

The same native fixture shows that lexical and FTS search can exhaustively count persisted matches while leaving the document coverage gap invisible through both CLI and MCP. The source of a match count and coverage of the selected documents are separate facts. Expose bounded document coverage from the same published snapshot, using the existing classification and path filters for both lexical routes. An empty result over unexamined text needs visible incomplete coverage. Keep the existing persisted-text count and query bounds, and reuse the stored coverage facts without reparsing PDFs on a search.

Use the existing graph coverage reason index for a bounded metadata query for document text gaps. A shared search-service projection can apply the compiled file filter and content selection after either text search route. Report when the coverage read reaches its own row or byte ceiling so omitted metadata cannot appear complete. Verify that a search with no matching FTS terms still sees an included document gap and that the metadata query uses the reason index on a representative repository.

A read-only query trial with bundled SQLite 3.54.1 found that combining project, scope and reason filters could choose a less selective project or scope index and sort the result. A bounded reason-range read before classification used the reason index on the actual predecessor database and on a synthetic corpus of 80,000 source paths and up to 12,000 document gaps. Exact and directory-prefix cases can use the existing path indexes. Validate identity and path-scoped coverage in the same snapshot and keep classification lookups bounded by the selected metadata page.

The held native baseline confirms a shared search selection error. File discovery finds all three instances of a bare filename at the root and two nested levels. FTS and fallback search with the same filter find only the root file, while an explicit recursive glob finds all three. The matcher already accepts nested basenames. Only apply a database prefix when it can contain every match defined by the compiled filter, and use that same rule for text and coverage discovery.

Removing the incorrect prefix alone made a literal basename share the whole
term candidate limit. In a Linux trial with 4,511 ordinary Markdown files, the
bare filename hit the 4,096-candidate ceiling and fell back to persisted text
even though only one file matched. The explicit path returned the same match
using one candidate. Apply the literal basename to FTS before the candidate
limit and keep exact post-query matching for both FTS and fallback.
In an alternating native comparison on the same publication, the corrected
basename query returned one FTS candidate every time. Its median took 55 ms,
compared with 67 ms before this change and 55 ms for the explicit path.

The read-only review found two boundary cases. Coverage is available only when the caller holds the same pinned snapshot used for text search. Direct service callers without that snapshot continue to receive persisted text results and an unavailable coverage status. Apply an exact bare-filename filter to coverage metadata before its row limit so unrelated document gaps cannot hide a selected filename. General glob coverage can report a bounded read when the query reaches its limits.

The isolated search build passed native Linux CLI JSON, CLI TOON and MCP checks for complete and incomplete PDF text, retained text in a partial DOCX, and nested basename selection. A trial with 70 other document gaps reproduced the review finding: the selected DOCX still had a match, but the bounded metadata read returned none of its coverage reasons. The scoped candidate filter recovered the selected reason through both adapters while a broad glob correctly reported a bounded metadata read. A direct-service check confirmed that a caller without a pinned snapshot receives unavailable coverage alongside the original persisted-text count.

On a private copy of the held predecessor's index, the service kept an active
reader at generation 2 while a native watch published generation 3. The old
reader continued to report zero exact persisted matches and the former gap.
A concurrent new reader found the recovered text and checked coverage with no
gap. Both readers used the same repository and document selector.

## Risks / Trade-offs

The tagged fixture has more objects and larger decoded page streams. Isolate their effects before attributing the failure. Cover references needed only during rendering and malformed content detected late, so changes to admission work retain existing validation. Bound allocation and processing when the same structures are referenced from several pages. Use a second tagged producer or an independently authored valid fixture to establish that the fix handles ordinary documents beyond the first sample.

## Migration Plan

Rebuild the committed guest and regenerate its checked artifacts when guest inputs change. Use existing derivation and publication mechanisms for changes to accepted document facts or coverage. Verify cold publication, a refresh with an unchanged PDF already published as incomplete by a compatible predecessor, repeat no-op behavior and the retained last valid generation on typed fatal failure. Check persisted search text and symbol coverage after reopening. Preserve project identity and reviewed purposes.

The combined Linux trial completed cold publication and incremental refresh with exact stored page facts, then left the generation unchanged on repeat. A separate copy of the held predecessor's index refreshed the unchanged PDF in one publication. Search reopened with complete text and no stale document gap, the approved purpose and project identity stayed intact, and the next watch parsed zero files. The trial also passed both lexical paths through CLI and MCP with a genuine PDF gap and a separate DOCX coverage gap.

The same native upgrade preserved an approved shared Memory Atlas entry, two
independently authored agent checkpoints, and their assignment revisions.
An independent run against the published Linux v0.5.1 runtime upgraded a copy
of its schema 23 index to schema 24 through ordinary watch. It recovered the
unchanged PDF's text and fifth-page locators, retained the project and approved
purpose, opened Memory Atlas at the same project identity, and left the next
refresh unchanged.

A local Linux installer rehearsal used the sealed trial archive and its
checksum in an isolated home. The installed short `atlas` command indexed
the tagged table and reported the exact expected text. The MCP server started
from the generated configuration reported a separate PDF's incomplete coverage.
A fatal document error through the installed command retained the last publication.

## Hosted verification

The protected source workflow ran the fixed-PDF platform proof on Linux,
Windows, Intel macOS, and Apple Silicon. The original uninstrumented Windows
cold check passed with Wasmi development optimization level 1. Native parser
tests cover cancellation, deadlines, and resource limits. The four-platform
installer rehearsal covers installed CLI and MCP publication, file-local
coverage, fatal error retention, and repair. It also checks 15 pinned projects
on each platform. The four staged npm installs passed and publication was
skipped.
[Protected source](https://github.com/styler-ai/ProjectAtlas/actions/runs/48932524686)
[Clean parser](https://github.com/styler-ai/ProjectAtlas/actions/runs/48932526373)
[Installer rehearsal](https://github.com/styler-ai/ProjectAtlas/actions/runs/48936421250)

On all four native platforms, an ordinary watch from the published v0.5.1
predecessor migrates schema 23 to 24 and recovers the unchanged PDF. The
separate Memory Atlas-capable predecessor already uses schema 24 and retains
reviewed shared context and two independent assignments and checkpoints. Both
paths preserve the project identity and approved document purpose. An
unchanged repeat keeps the reconciled publication.
[Native predecessor proof](https://github.com/styler-ai/ProjectAtlas/actions/runs/48943117040)

A separate Linux SQLite service check built at the tested revision held a
reader open while the exact staged Linux executable published the recovery
from the Memory Atlas-capable predecessor. The original reader retained
generation 1 with zero matches and the known gap. A new reader resolved the
exact phrase and returned checked coverage with no gap in generation 2.

## Dependencies / Cross-Issue Impact

#625 and the existing RC3 document continuity specification own the safe admission contract. #796 follows #802 in the RC1 closeout sequence. #490 uses the accepted candidate after both fixes, and #493 owns the integrated release gates. Reconcile this change with the documented index and transactional publication flow.

## Open Questions

None.
