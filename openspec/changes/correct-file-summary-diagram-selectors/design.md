# Link the file summary diagrams to the service entry point actually called by MCP

## Goals / Non-Goals

Flow and Sequence SHALL identify the selected-source entry point used by the file summary handler.

No runtime call inference or removal of the compatibility wrapper.

## Decisions

Compare the actual call expression with both authored selectors. A valid declaration proves existence only. Follow the successor call path after #797 and retain a separate predecessor fixture.

Implementers may adapt internal boundaries, command spelling and test harnesses to repository evidence. Record the reason and verify equivalent behavior. Escalate changes to authority, privacy, user-visible scope or acceptance criteria for review.

## Risks / Trade-offs

A symbol-exists test passes today. Verify the specific intended call and selected source through the installed product.

## Migration Plan

Capture the published RC1 failure in isolation, then rerun the same control and negative case against the installed candidate. Revert the affected change on regression and retain the evidence. Preserve existing project data.

## Dependencies / Cross-issue Impact

v0.6.0-rc2 candidate. Catalog correction independent of #849. Retain the RC1 tag.

Issue #854 supplies evidence to #493 through #857.

## Open Questions

None.

## Implementation and verification detail

## Reproduction steps

Use the installed RC1 Center on its own repository. Inspect File summary request at mcp.rs:8999 and then Build file summary and Summary service. Compare with `atlas symbols slice crates/projectatlas-service/src/lib.rs build_file_summary_from_source_with_selection`.

## Expected behavior

Following the handler leads to its actual selected-source entry point.

## Actual behavior

Both nodes open build_file_summary at lib.rs:1358, which passes UnspecifiedLegacy to another wrapper. The handler calls build_file_summary_from_source_with_selection at lib.rs:1433. Both declarations are valid.

## Acceptance criteria

Compare the handler call, the two diagram targets, selected source lines and cross-view active marker against the same checkout. Check the analogous links for the other catalog views. Test a valid but unrelated selector as a negative control.
