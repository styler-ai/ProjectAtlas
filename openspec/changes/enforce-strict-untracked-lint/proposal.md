# Make strict untracked lint enforce its check without the report flag

## Why

Operators can request strict lint and receive a green result although the same checkout fails the check when reporting is enabled. Both installed adapters exhibit the false pass.

## What Changes

Evaluate the same untracked inventory when strict enforcement is requested. Keep report-only mode advisory and the default inexpensive. If paired flags are essential, reject the incomplete request explicitly instead of returning success.

## Capabilities

- `untracked-lint-enforcement` adds requirements to enforce policy independently of optional reporting or explicitly reject an unsupported combination.

## Impact

CLI lint and atlas_lint through the shared non-source path classification.

Owner [#858](https://github.com/styler-ai/ProjectAtlas/issues/858) under #493. RC2 planning proposal. Ready for implementation after planning review and acceptance of the mapping. Implementation and installed verification remain open.

## Non-Goals

Do not delete project assets, weaken ignore policy or silence findings.
