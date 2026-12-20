# Proposal

## Why

[The OpenSpec-only change in #861](https://github.com/styler-ai/ProjectAtlas/actions/runs/50652494527) waited 97 minutes for checks because editing the issue map selected every crate and platform. Full builds also serialize independent shipping and optimized tests behind debug builds.

## What Changes

- Validate issue ownership and task edits in the repository checks. Keep every additional test required by a mixed change and use complete checks for uncertain input.
- Start independent native builds concurrently. Require every selected result, preserve installation coverage and report elapsed time alongside runner cost.

## Capabilities

### New Capabilities

- `native-proof-scheduling` specifies when a native build can be split from a platform job and how its result contributes to verification. It extends the existing [affected proof rules](../route-affected-ci-proof/specs/affected-ci-proof-routing/spec.md).

### Modified Capabilities

No archived capability changes.

## Non-Goals

No new cache, crate, dependency, runtime or package behavior. Preserve branch protection, exact source checks and full release acceptance.

## Impact

Ready for implementation under [#862](https://github.com/styler-ai/ProjectAtlas/issues/862) after IssueOps validation. Affects the shared local and hosted planner, IssueOps, CI execution, workflow tests and documentation. No release publication is part of this change.
