## Context

The installed RC1 audit reproduced ordinary MCP watch, missing-file and invalid-relation errors inside success envelopes; `as_mcp_text` treats most `CliError` values as `Ok`. Its typed body is useful, but the outer status is incorrect. Parser stderr is read in 32-byte protocol-fence blocks; the first non-fence returns immediately, confusing framing width with the human diagnostic bound. A non-root Linux host with only inheritable CAP_WAKE_ALARM fails deliberate zero-capability worker admission because the supervisor preserves that set across exec.

## Goals / Non-Goals

Repair actual failure results, retain actionable bounded causes and support the ordinary unprivileged inherited-only launch. Preserve successful navigation, typed root/index/schema recovery, parser framing, cancellation, deadlines, resource caps, cleanup, Windows broker admission, parent state and the zero-capability worker invariant. Do not broaden privilege support or change persistence.

## Decisions

Use the existing typed MCP result conversion once, rather than per-tool wrappers. Preserve special legacy relation bodies while consistently marking actual errors. Successful typed reports are still successful; do not infer failure merely from diagnostic-looking text.

Keep protocol fences exact. Signal failure immediately when bytes diverge from the fence prefix, never waiting for newline or EOF before signaling. The typed supervisor failure retains shared bounded diagnostic capture; the reader continues draining under the existing owned termination and cleanup deadlines, retaining at most the existing prefix cap plus saturating observed-byte and truncation metadata. Render the error after cleanup from that capture so later actionable bytes survive. Use a short synchronous lock only while appending or taking a bounded snapshot; never hold it across a read, channel send or wait. Account for UTF-8 output boundaries. Test short/long/fragmented diagnostics, full fences, partial fences, invalid admission, output floods, stalled streams and cleanup. Retention and event delivery must avoid a capacity-one channel deadlock.

Use the existing native process-launch boundary to clear only the forked worker's inheritable capability set before exec. Use the existing rustix 1.1.4 safe capability wrappers, enabling only the thread feature on the Linux optional dependency. In child pre_exec, verify non-root consistent real/effective/saved/filesystem identity and reject nonzero permitted/effective sets before clearing only inheritable capabilities; any read or capset failure refuses launch. Ambient capabilities are constrained by the kernel permitted/inheritable subset invariant and independently checked after exec. Nonzero permitted/effective/ambient sets and root/mixed identity remain unsupported and refused; the worker independently verifies zero capabilities after exec. The parent and concurrent unrelated children retain their original state. Prove real host parser verify/enable/scan/watch and MCP behavior without a setpriv wrapper around ProjectAtlas.

Pattern fit: closed concrete results and owned bounded I/O state in the existing adapter/supervisor; no named pattern or new abstraction is required. Main risks are recovery-body compatibility, delayed failure/reader cleanup, and inadvertently relaxing privilege admission. Retained memory is O(the existing diagnostic cap); launch work is constant and outside source indexing. No database change is involved.

## Architecture Diagrams

N/A: existing adapter, supervisor, process and containment ownership are unchanged; these corrections enforce their already-declared error and unprivileged-worker boundaries.

## Risks / Trade-offs

MCP clients that mistakenly relied on isError=false will now receive the standard failure flag while retaining the same payload. Diagnostic reads must remain cancellable through the owned process lifecycle. Platform-specific capability normalization must run only on supported Linux targets; Windows/macOS contracts remain unchanged.

## Migration Plan

No state migration. Deploy through ordinary native packaging and matched plugin/runtime release, preserving the original RC tag and authored project state. Stable installed acceptance repeats affected runtime proof on the corrected artifacts.

## Dependencies / Cross-Issue Impact

This repair is a stable 0.5.1 acceptance dependency for #715. It updates the shared MCP conversion and optional parser supervisor without changing the existing tool inventory or state formats.

## Open Questions

None.
