# Upgrade the Linux plugin runtime while an MCP process is running

## Why

An active installation can block its own upgrade. On Linux the RC1 installer exited before Codex and the executable could converge.

## What Changes

Stage the verified release beside the destination and atomically replace an owned executable under the existing installation safeguards. Keep the prior process usable and give explicit restart guidance.

## Capabilities

- `runtime-upgrade-publication` adds requirements to safely replace an owned Linux executable while its previous process is running.

## Impact

Native release installation and Codex plugin upgrades.

Owner [#846](https://github.com/styler-ai/ProjectAtlas/issues/846) under #493. RC2 planning proposal. Ready for implementation after planning review and acceptance of the mapping. Implementation and installed verification remain open.

## Non-Goals

Do not kill unrelated sessions or reset databases.
