# Explain incremental refresh limits and restore Follow after large source edits

## Goals / Non-Goals

The Center SHALL surface incremental closure limits and restore Follow only on verified recovery.

No index reset, automatic trust of unverified content or change to the RC1 tag.

## Decisions

Reuse the typed refresh reason across workspace, architecture and graph. Retain the last verified camera and selection. Require an explicit costly refresh where automatic incremental work stops.

Implementers may adapt internal boundaries, command spelling and test harnesses to repository evidence. Record the reason and verify equivalent behavior. Escalate changes to authority, privacy, user-visible scope or acceptance criteria for review.

## Risks / Trade-offs

Small fixtures can hide the problem. Keep the populated Linux reproduction alongside isolated regression tests. Verify scope, freshness and private data isolation with independent review.

## Migration Plan

Capture the published RC1 failure in isolation, then rerun the same control and negative case against the installed candidate. Revert the affected change on regression and retain the evidence. Preserve existing project data.

## Dependencies / Cross-issue Impact

Planned for v0.6.0-rc2 under #493. Reproduce against v0.6.0-rc1 at 37c3b5a1 before implementation.

Issue #852 supplies evidence to #493 through #857.

## Open Questions

None.

## Implementation and verification detail

## Acceptance criteria

Verify the high-fanout edit, ordinary edits, deletion, restore, slow and refused refresh. Keep the last confirmed revision labeled historical until current and restore the selected marker and camera without reload. Record affected-file counts and time.
