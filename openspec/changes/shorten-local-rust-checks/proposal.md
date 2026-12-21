# Faster feedback on candidate branches

## Why

The last Windows push for [#864](https://github.com/styler-ai/ProjectAtlas/pull/864) took 39 minutes before GitHub could start review. Navigation and delivery alone took 26 minutes, followed by another [52 minutes of hosted tests](https://github.com/styler-ai/ProjectAtlas/actions/runs/50777878711).

## What Changes

- Keep exact checkout, issue, formatting, compilation and fast test checks on candidate pushes. Show which integration tests still need a pull request.
- Require the selected integration tests on hosted runners, including Windows. Keep complete local checks on direct main pushes.
- Select native checks by risk and prepare the installed browser before expensive builds. Measure developer wait and runner cost separately.

## Capabilities

### New Capabilities

- `candidate-verification` assigns local and hosted checks to the same change. It refines the [pre-push rules](../route-affected-ci-proof/specs/affected-ci-proof-routing/spec.md) and [native scheduling](../shorten-affected-ci-feedback/specs/native-proof-scheduling/spec.md).

### Modified Capabilities

No archived capability changes.

## Non-Goals

No shared build cache, timeout increases, platform retirement or change to release acceptance.

## Impact

[#865](https://github.com/styler-ai/ProjectAtlas/issues/865) affects the Git hook, CI planner, workflow, regression fixtures and developer guidance. Product commands, storage and release assets stay unchanged.
