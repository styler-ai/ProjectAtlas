# Share Rust services and coordinate architecture reviews, live updates and token reporting across ProjectAtlas and AtlasArchitect

## Why

AtlasArchitect must show what changed, what an agent has reviewed and what an architect has accepted. An up-to-date graph can coexist with an outdated architectural assessment. A timer that redraws a chart cannot establish that the worktrees behind it have synchronized.

## What Changes

Reuse AtlasStore and existing services. Coalesce on checkout, subject and relevant evidence revision. A source change can make one assessment stale without erasing a decision. A usage event cannot justify graph work. Retain the prior typed result during failures and report its age.

## Capabilities

- `atlas-evidence-freshness` adds requirements to coordinate evidence, assessments, accepted intent and usage independently across ProjectAtlas and AtlasArchitect.

## Impact

Required in **v0.6.0-rc2**. This issue owns shared behavior and its first working integration. #859 owns the full Center and V3 experience. #797 owns commands, hook guidance and migration. #823 owns host integration. #857 verifies the installed build. #493 owns acceptance. Coordinate with #847, #848 and #852 for observer behavior and recovery. Preserve RC1 and its release history.

Owner [#860](https://github.com/styler-ai/ProjectAtlas/issues/860) under #493. RC2 planning proposal. Ready for implementation after planning review and acceptance of the mapping. Implementation and installed verification remain open.

## Non-Goals

No separate AtlasArchitect backend, parallel index or task store, broad MCP catalog, new model runtime, automatic acceptance of inferred decisions or incidental rewrites of unrelated code.
