# Upgrade the Linux plugin runtime while an MCP process is running

## Goals / Non-Goals

The installer SHALL safely replace an owned Linux executable while its previous process is running.

Do not kill unrelated sessions or reset databases.

## Decisions

Stage and verify a sibling under existing safeguards. Serialize publication and revalidate ownership and version immediately before atomic replacement. Preserve a verified recovery path through final checks.

Implementers may adapt internal boundaries, command spelling and test harnesses to repository evidence. Record the reason and verify equivalent behavior. Escalate changes to authority, privacy, user-visible scope or acceptance criteria for review.

## Risks / Trade-offs

A stale upgrade could replace a concurrent install. Recheck ownership and version under serialization immediately before publishing.

## Migration Plan

Verify staging and rollback on a private prefix with running and stopped predecessors before changing package defaults.

## Dependencies / Cross-issue Impact

v0.6.0-rc2 candidate. Independent of Center work. Verify before integrated upgrades under #493.

Issue #846 supplies evidence to #493 through #857.

## Open Questions

None.

## Implementation and verification detail

## Reproduction steps

On Linux leave the installed 0.5.1-rc1 stdio server running. In the v0.6.0-rc1 plugin run `PROJECTATLAS_VERSION=v0.6.0-rc1 PROJECTATLAS_RELEASE_BINARY_ONLY=1 bash scripts/install-runtime.sh "$target"` with the same installation prefix.

## Expected behavior

New invocations run RC1 while the existing session finishes or receives a restart instruction.

## Actual behavior

`cp` into the executing file failed with `Text file busy` at the release binary copy in install-runtime.sh. A separate inode at the same path allowed the same installer to finish. The resulting executable matched the release archive.

## Acceptance criteria

Test live and stopped MCP, two writers, interrupted staging, an unowned destination and a failed final check. Verify the forwarder, required version, registry, generated configs and authored data. Retain the prior usable installation on failure. Check macOS and Windows equivalent behavior.
