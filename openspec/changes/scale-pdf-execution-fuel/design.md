## Context

A Linux release probe using the committed guest on generated tagged Writer inventories measured the following complete extraction costs. The measurement harness used a separate diagnostic ceiling.

| Rows | Input bytes | Fuel | Guest memory bytes | Baseline watch |
| --- | ---: | ---: | ---: | --- |
| 300 | 362591 | 1385915493 | 7012352 | Incomplete |
| 450 | 535031 | 2067207822 | 9175040 | Fatal |
| 600 | 707478 | 2752675850 | 11403264 | Fatal |
| 900 | 1052365 | 4111590280 | 15794176 | Fatal |
| 1200 | 1397276 | 5500434306 | 20250624 | Fatal |

## Goals / Non-Goals

Admit larger tagged reports within predictable per-document work and memory limits. Preserve page locators, companion code and atomic publication. No unlimited execution, page-local reparse or change to the bundled guest is required.

## Dependencies / Cross-Issue Impact

#796 established tagged extraction and publication behavior. #819 changes the host allowance and reuses verified extraction for summaries and symbols. #493 must repeat installed indexing, upgrade and rollback checks with the new derivation policy. The frozen #490 evaluation remains historical evidence.

## Decisions

These inputs cost roughly 3822–3937 units per byte. Use 4096 units per byte with a floor of one billion and a hard ceiling of three billion. The floor keeps the existing small compressed rendering control and protects ordinary short inputs. The ceiling covers the 600-row case with bounded headroom and fits the public 32-bit count including the first disallowed unit. Compute from actual input bytes using saturating arithmetic. Large opaque images may receive extra headroom but never incur prepaid work.

Reuse the same suspended call and remaining balance across 10000-unit grants, including larger single-operation requests. Never restart parsing, independently split cross-referenced objects or replenish per page. Retain the ten-second execution deadline, shared cancellation, 64 MiB guest memory and decoded stream limits. Preserve fatal pre-admission stops and explicit incomplete coverage after admission. The 900-row report tests the latter boundary. Inputs whose structure alone exceeds the hard limit can still refuse publication.

## Risks / Trade-offs

Input size is an imperfect estimate of decoded work. A compressed report can exhaust the allowance even at a modest size. The existing ceiling, deadline and cancellation checks stay in force. Reusing an extraction can retain extra memory during publication. Charge it to the shared staging budget and discard it before graph processing. If the cache cannot retain a result, perform the ordinary extraction.

## Open Questions

None.

## Migration Plan

Policy 31 invalidates older derived evidence once. Preserve authored state, project identity and the last usable generation until the replacement publishes. A rollback to a compatible earlier runtime must rebuild under that runtime's own policy before relying on derived results.

### Upgrade and verification

Advance the existing derivation policy once. Compare unchanged recovery with cold indexing and subsequent no-op refresh. Check companion code, page locators, the small rendering-gap fixture and malformed input. No new storage or architecture component is needed.

## Reproduction and performance controls

The first diagnostic table repeated the first inventory row. For the independent positive controls, run the [Writer generator](../../../crates/projectatlas-cli/tests/fixtures/document-fixture-provenance.md) in a disposable directory with sizes 300, 450, 600, 900, 1200 and 1500. Enable tagging on each export. Verify every numbered item, the final page locator, companion source, coverage and unchanged reuse. At 538600 bytes the numbered 450-row report failed during text indexing with a reported limit of 999980785. The 300-row report published a fuel gap and the 600-row report failed before admission. A measurement-only run spent approximately 1.40, 2.09 and 2.79 billion units respectively on complete extraction.

Increasing grants from 10000 to 200000 did little for throughput and delayed cancellation checkpoints. Keep the smaller grant. In an isolated Linux development interpreter comparison with the same committed guest, the 200-row fixture took 8.42 seconds with the current profile and 8.25 seconds with larger grants. The numbered 600-row control took 9.70 seconds with assertions disabled only in Wasmi, leaving little margin. Level 1 with debug assertions off in Wasmi, wasmi_core and wasmi_ir completed it in 3.86 seconds and the 200-row control in 1.29 seconds. Keep ProjectAtlas assertions and overflow checks. Avoid level 2 because of the recorded Windows development failure in #796. Release interpreter settings are unchanged.

The global derivation contract advances from 30 to 31. This imposes one full refresh even for checkouts without PDFs. It uses the existing policy transition and preserves authored state.

## Reusing document facts

Both PDF and DOCX text extraction already produce exact symbol facts and completeness. The text stage keeps up to 8 MiB of those results as temporary scratch while assembling a batch. This is separate from the retained UTF-8 limit and from the guest heap. The aggregate publication check measures retained data at admission rather than process peak RSS. The full and incremental paths debit the temporary payload from symbol capacity, discard it if the remaining aggregate room is already tight and release it before graph staging. The estimate includes backing allocations, nested strings and partial coverage reasons.

Reuse requires matching path, source hash and parser format. The existing final source recheck remains mandatory. Missing evidence, symbol-only rebuilds and scratch overflow take the independent bounded path. A coverage gap remains a gap. Current-byte navigation still verifies the source separately. There is no process-global result cache or new persisted data.

## Linux native verification

The optimized CLI recovered a 300-row gap on unchanged input while retaining project identity and the approved purpose. A 450-row report produced 460 locators through page 9. A 600-row report produced 613 through page 12. All numbered items matched. MCP watch and search independently found each final item with checked coverage. A 900-row report yielded explicit incomplete coverage through both interfaces and no text or symbols. At 1200 and 1500 rows, pre-admission exhaustion identified report.pdf, maximum 3000000000 and observed 3000000001. The previous generation and content stayed intact.

A cold checkout with all four reports through 900 rows and a companion TypeScript file initialized in 8.94 seconds. The next watch took 37 ms, indexed zero texts and parsed zero files. The 900-row gap did not consume another PDF's allowance.

On this Linux host, three paired optimized CLI runs in fresh disposable directories compared the same size-aware policy before and after within-batch reuse. Add the numbered 600-row PDF to the initialized TypeScript checkout, time one watch, repeat without changes, then search for the final item. Alternate the order of the two executables. Other compilation ran concurrently. These local medians measure the observed end-to-end costs and do not establish platform guarantees.

| Operation | Two parser calls | Reused extraction |
| --- | ---: | ---: |
| Changed watch | 5178 ms | 2705 ms |
| Unchanged watch | 36 ms | 35 ms |
| Search | 32 ms | 34 ms |

The main benefit is avoiding the duplicate extraction. Unchanged refresh and search times stayed close in this sample. The 8 MiB scratch bound means a large mixed batch may still parse some documents twice. Standalone symbol builds still read the original bytes. Warm search uses stored evidence. Exact current-byte navigation can still incur an independent parse.

The ProjectAtlas checkout applied the derivation upgrade to 1158 text rows and parsed 926 files. A second watch reported zero indexed texts and zero parsed files. A separate CLI comparison used real DOCX packages containing plain text or a live page-number field. Both the former dual-extraction executable and the reuse executable produced matching symbols, summaries and checked coverage after initialization and after a standalone symbol rebuild. Only the live field reported an unevaluated-field gap. The unit test separately exercises partial projection with constructed facts.

## Native verification

[Protected CI](https://github.com/styler-ai/ProjectAtlas/actions/runs/49157324035) passed for the implementation merged in [the parser PR](https://github.com/styler-ai/ProjectAtlas/pull/825). Linux, Windows, Intel macOS and Apple Silicon each passed the fixed PDF parser and document resource steps. Those jobs exercise parser accounting, document extraction, CLI and MCP navigation, partial coverage and resource limits. The numbered 300–1500 row series and timings above are Linux experiments.

The implementation and merged trees matched. The one-time derivation refresh can still require substantial temporary storage on populated graphs. Verify the separate graph publication repair and the final integrated installers before release.
