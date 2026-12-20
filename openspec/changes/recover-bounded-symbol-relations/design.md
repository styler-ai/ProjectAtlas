# Return actionable recovery for default symbol relations on the RC1 MCP handler

## Goals / Non-Goals

Symbol relations SHALL distinguish valid requests exceeding the decode budget from malformed caller limits.

No unbounded legacy reads or automatic global limit increase.

## Decisions

Keep internal decode and response budgets distinct. Return a bounded page with progress or an actionable typed refusal. Capture predecessor MCP evidence before #797 retires that route.

Implementers may adapt internal boundaries, command spelling and test harnesses to repository evidence. Record the reason and verify equivalent behavior. Escalate changes to authority, privacy, user-visible scope or acceptance criteria for review.

## Risks / Trade-offs

Increasing output alone could hide excess intermediate work. Measure decoded and encoded bytes independently and retain cancellation.

## Migration Plan

Capture the published RC1 failure in isolation, then rerun the same control and negative case against the installed candidate. Revert the affected change on regression and retain the evidence. Preserve existing project data.

## Dependencies / Cross-issue Impact

v0.6.0-rc2 candidate. Check alongside #493 installed navigation.

Issue #849 supplies evidence to #493 through #857.

## Open Questions

None.

## Implementation and verification detail

## Reproduction steps

Initialize 37c3b5a1 with the published Linux RC1 runtime. Run `atlas symbols relations --file crates/projectatlas-cli/src/mcp.rs --symbol atlas_file_summary_response`. Repeat with --limit 1, with each direction, and via the same MCP selector. Compare --limit 1 --output-bytes 262144. Confirm the declaration with symbols slice.

## Expected behavior

Default limits produce usable evidence or an actionable bounded refusal.

## Actual behavior

CLI and MCP report “invalid graph limits: graph read decoded bytes exceed the batch budget”. The single-row controls also fail. The larger detailed output budget returns an anchor. The symbol slice succeeds at lines 8999–9041. Parity report passes. This establishes a recovery gap, not a reason to remove the budget.

## Acceptance criteria

Cover long identities and dense symbols, empty and truncated pages, TOON and JSON, both directions, and a valid continuation or explicit terminal reason. Keep the existing safety ceilings and verify that the suggested next call actually works.
