# Explain incremental refresh limits and restore Follow after large source edits

## Why

In a clean linked checkout under the RC1 host adapter, follow the Atlas CLI node. Append a comment to crates/projectatlas-cli/src/main.rs. The Center showed Historical, Refresh required and Follow paused. The CLI reported dependency_closure_limit and suggested a full scan. An explicit atlas watch --once recovered in 36.1 seconds with 335 parses and 631 unchanged. Follow resumed automatically. The screen gave no actionable explanation while waiting.

## What Changes

Expose the same typed reason and safe next step on the workspace, architecture, and graph views. Distinguish active refresh, manual refresh required and missing catalog. Explain the cost of a full refresh. Keep automatic retries bounded. Coordinate with #847 and #848.

## Capabilities

- `center-refresh-recovery` adds requirements to surface incremental closure limits and restore Follow only on verified recovery.

## Impact

Installed ProjectAtlas on a populated checkout with a private SQLite database.

Owner [#852](https://github.com/styler-ai/ProjectAtlas/issues/852) under #493. RC2 planning proposal. Ready for implementation after planning review and acceptance of the mapping. Implementation and installed verification remain open.

## Non-Goals

No index reset, automatic trust of unverified content or change to the RC1 tag.
