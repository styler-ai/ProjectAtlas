# Keep the diagram inspector at the reader’s scroll position during live reports

## Why

With an active worker on the RC1 repository the bottom of About this view keeps scrolling away while the operator reads it.

## What Changes

Preserve the scroll position and keyboard focus for the same inspector content when refreshing unrelated activity. Reset on an intentional selection change. Keep an open or pending preview only while its verified selection still matches.

## Capabilities

- `center-inspector-continuity` adds requirements to preserve scroll position and keyboard focus in an unchanged inspector.

## Impact

Live Architecture inspector, keyboard navigation and the existing task checklist in the agent inspector.

Owner [#853](https://github.com/styler-ai/ProjectAtlas/issues/853) under #493. Repeat this check on the installed RC2 candidate under #857.

## Non-Goals

Do not freeze live activity or stale evidence.
