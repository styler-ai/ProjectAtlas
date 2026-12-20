# Keep live Center test participants current during slow diagram navigation

## Why

[The Intel macOS installer](https://github.com/styler-ai/ProjectAtlas/actions/runs/49628895917/job/152962465339) timed out after 7.5 seconds waiting for the selected UML type to show two active agents. The lead reports once before Chromium starts. A slow test can outlive that observation. The hosted trace did not record the agent ages, so the exact hosted cause is unconfirmed.

## What Changes

Separate the active-participant fixture from deliberate expiry checks. Refresh the simulated lead and worker where the test requires both to be current. Keep activity sequences monotonic, preserve privacy and replay checks, and capture sanitized status and ages on failure.

## Capabilities

- `center-participant-fixtures` adds requirements to distinguish active participants from deliberate expiry.

## Impact

Exercise cross-view focus and camera restoration across slow hosts while detecting genuine stale activity and incorrect selection.

Owner [#845](https://github.com/styler-ai/ProjectAtlas/issues/845) under #493. RC2 planning proposal. Ready for implementation after planning review and acceptance of the mapping. Implementation and installed verification remain open.

## Non-Goals

No extension of the production freshness window, removal of assertions or replacement of installed browser checks.
