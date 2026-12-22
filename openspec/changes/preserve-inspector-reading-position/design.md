# Keep the diagram inspector at the reader’s scroll position during live reports

## Goals / Non-Goals

Unrelated activity SHALL preserve scroll position and keyboard focus in an unchanged inspector.

Do not freeze live activity or stale evidence.

## Decisions

Key restoration to actual content and selection identity. Continue updating live evidence while retaining the reader’s place when the same section remains visible. Match the checkout, published model, view and selection. Keep the position local to the window. Narrow layouts scroll the page instead of the inspector. Keep the open group identifiers with the existing task panel when its confirmation expires. Never retain visible stale rows. Closing the panel or changing assignments discards the identifiers. The shared task tree and Task Monitor remain under #878. Use the existing source request cancellation and response check so a late preview cannot appear over a new selection.

Implementers may adapt internal boundaries, command spelling and test harnesses to repository evidence. Record the reason and verify equivalent behavior. Escalate changes to authority, privacy, user-visible scope or acceptance criteria for review.

## Risks / Trade-offs

Restoring by numerical offset alone can put a different selection mid-panel. Tie preservation to the verified view and selection.

## Migration Plan

Capture the published RC1 failure in isolation, then rerun the same control and negative case against the installed candidate. Revert the affected change on regression and retain the evidence. Preserve existing project data.

## Dependencies / Cross-issue Impact

v0.6.0-rc2 candidate under #493. Independent of graph publication.

Issue #853 supplies evidence to #493 through #857.

## Open Questions

None.

## Implementation and verification detail

## Reproduction steps

On installed Linux RC1 at 37c3b5a1 use a Chromium viewport of 1280×720 and an admitted worker reporting the same location every three seconds with an increasing sequence. Choose Sequence and About this view. Wheel down within #details. Sample scrollTop, scrollHeight, clientHeight, view title and checkout state every 250 ms without further input.

## Expected behavior

The bottom remains readable while the same view is current.

## Actual behavior

The inspector measured 693 px tall inside 455 px. It reached scrollTop 238 and returned to 0 at the sixth sample without a title or height change. A second trial also returned to 0. Check workspace.js inspector rendering against the live refresh cadence.

## Acceptance criteria

Use pointer and keyboard to reach the final field. Keep it visible through at least five unchanged reports, then switch elements and verify the new content and focus. Cover About, selection, collapsed details and narrow layouts. In two windows, verify independent reading positions. Close an open preview when Follow changes the selection. In a view with independent camera tracking, keep it while only the marker moves. Hold an actual decoded preview across a change of component, About or checkout and verify it stays closed. An unrelated report must preserve a valid preview, both open and in flight.
