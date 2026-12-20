# Keep live Center test participants current during slow diagram navigation

## Goals / Non-Goals

The installed browser fixture SHALL distinguish active participants from deliberate expiry.

No extension of the production freshness window, removal of assertions or replacement of installed browser checks.

## Decisions

Give each simulated participant one monotonic sequence owner. Renew during active scenarios and stop explicitly for expiry controls. Hosted timing remains a hypothesis.

Implementers may adapt internal boundaries, command spelling and test harnesses to repository evidence. Record the reason and verify equivalent behavior. Escalate changes to authority, privacy, user-visible scope or acceptance criteria for review.

## Risks / Trade-offs

A periodic heartbeat could hide a stale-marker regression or race the test's explicit sequence numbers. Scope renewals to the active scenario, coordinate sequence ownership and verify the stopped participant independently.

## Migration Plan

Capture the published RC1 failure in isolation, then rerun the same control and negative case against the installed candidate. Revert the affected change on regression and retain the evidence. Preserve existing project data.

## Dependencies / Cross-issue Impact

RC2 candidate for the test harness. Preserve the frozen RC1 code and published tag.

Issue #845 supplies evidence to #493 through #857.

## Open Questions

None.

## Implementation and verification detail

## Acceptance criteria

- On the Linux RC1 package at `37c3b5a1`, delay the UML transition until 16.2 seconds after the first lead report. The selected Reader showed one active worker and a stale lead. The same wait timed out. Renewing the lead with sequence 2 restored the two-agent marker. The original full test passed at normal speed.
- Cover the delayed transition and Back with two reporting agents. Retain a stopped participant control that expires and loses its marker.
- Verify the full installed browser checks on Intel macOS and the remaining native platforms. Preserve all timing and visibility assertions.
