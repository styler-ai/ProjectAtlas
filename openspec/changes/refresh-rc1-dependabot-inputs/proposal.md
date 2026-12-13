## Why

RC1 needs an accepted dependency baseline. GitHub reported zero open Dependabot alerts on 13 December 2026. The open version updates [#813](https://github.com/styler-ai/ProjectAtlas/pull/813) and [#795](https://github.com/styler-ai/ProjectAtlas/pull/795) failed issue ownership checks. The Cargo update also failed the exact duplicate-version policy for syn.

## What Changes

Reconcile both proposals in one reviewed change. Apply the 15 requested Cargo updates and their necessary transitive changes, verify why two syn majors remain necessary, and verify the exact taiki-e/install-action revision in CI and release rehearsal. Keep the existing dependency checks and upstream source policy.

## Capabilities

Preserve the CLI, MCP, indexing, parser, archive, installer and release contracts under the updated dependencies.

## Architecture Diagrams

N/A: The existing dependency and build boundaries stay in place. Reassess if testing exposes a behavior change.

## Release Scope

Required for v0.6.0-rc1 under #493. Recheck open Dependabot alerts and updates before freezing the release.

## Non-Goals

Unrelated upgrades, new permissions, relaxed dependency policy or automatic merging.

## Impact

The root Cargo manifest, lockfile, duplicate policy, CI and release workflow pins change together. Revalidate native builds before release.
