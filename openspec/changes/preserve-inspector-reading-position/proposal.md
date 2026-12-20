# Keep the diagram inspector at the reader’s scroll position during live reports

## Why

With an active worker on the RC1 repository the bottom of About this view keeps scrolling away while the operator reads it.

## What Changes

Preserve the scroll position and keyboard focus for the same inspector content when refreshing unrelated activity. Reset appropriately on an intentional selection change.

## Capabilities

- `center-inspector-continuity` adds requirements to preserve scroll position and keyboard focus in an unchanged inspector.

## Impact

Live Architecture inspector and keyboard navigation.

Owner [#853](https://github.com/styler-ai/ProjectAtlas/issues/853) under #493. RC2 planning proposal. Ready for implementation after planning review and acceptance of the mapping. Implementation and installed verification remain open.

## Non-Goals

Do not freeze live activity or stale evidence.
