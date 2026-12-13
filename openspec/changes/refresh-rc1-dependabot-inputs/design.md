## Context

The automated Cargo and Actions PRs reference many unrelated issue numbers in upstream release notes. Neither identifies a single ProjectAtlas owner for IssueOps. The Cargo change also moved syn past the exact duplicate exception. On 13 December 2026 GitHub reported no open Dependabot alerts and two version proposals.

## Goals / Non-Goals

Integrate the reviewed versions under #824. Preserve the supported platforms, locked build, permission model, and dependency checks. Leave unrelated dependencies alone.

## Decisions

- Apply the Cargo inputs from #813 at `f62597e0` and the three action references from #795 at `5a2f5814`. Upstream v2.90.19 resolves to `b1bff72f9b577aab3eca17ec2d85fb5926c2c457`. Use the same revision in both CI jobs and the release workflow.
- Retain the manifest and lockfile as the inventory. All-target inverse trees show clap_derive and serde_derive require syn 3 while cssparser-macros retains syn 2. Move only the exact exception to 3.0.10. The new winx uses windows-sys 0.61, but fs-set-times still needs 0.52. Retain the older bindings for that consumer.
- Comparing all-feature metadata shows 27 version replacements and one new derive crate from crates.io. The highest declared minimum Rust version among those changes is 1.89, below the pinned 1.98.0. Build the actual workspace to cover undeclared minima. The Unicode data and native zstd license expressions now also require Unicode-3.0 and BSD-2-Clause respectively. Locked deny checks passed without relaxing license or advisory policy.

## Risks / Trade-offs

- ZIP reader validation and Windows path handling changed upstream. typed-path drops its default and std features. Exercise real archive and filesystem fixtures, including rejected inputs, on the four native jobs.
- zstd adds allocation support in its safe wrapper and updates the native library to 1.6.0. Exercise snapshot round trips. Check hashing and signature paths with constant_time_eq defaults and zeroize derive enabled.
- MCP changed cursor and transport behavior. Exercise the CLI and MCP contracts including failure paths. Run the workflow policy test and use the exact protected checks for this revision.

## Dependencies / Cross-Issue Impact

This change blocks #493. Reconcile both bot PRs against the accepted tree and recheck alerts before release. Earlier parser and installer evidence cannot certify a changed lockfile.

## Architecture Diagrams

N/A. No owner, process, storage or protocol boundary changes. Existing CI and release jobs consume the new inputs.

## Migration Plan

Land the workflow pins, Cargo files and exact policy together. If a supported target fails, repair the owning dependency or revert the set before freezing RC1. No user data migration is required.

## Open Questions

None.

## Local verification

The manifest and lockfile matched the automated Cargo proposal byte for byte. Both workflow files matched the Actions proposal and still request cargo-deny 0.20.2. The pinned Rust preflight, locked offline inventory, duplicate review, all-feature deny check with warnings denied, and npm audit of the Mermaid parser passed. Terra High reviewed the diff and dependency ownership.

On Linux, both repository policy tests passed. Five focused native tests covered packaged CLI and MCP SQLite effects, snapshot round trips preserving authored state, DOCX updates and partial coverage, and bounded PDF and DOCX navigation. The dispatch-only release installer still requires a rehearsal on the integrated revision.

## Integrated verification

[The reviewed change](https://github.com/styler-ai/ProjectAtlas/pull/827) merged with the tested tree. The [protected run](https://github.com/styler-ai/ProjectAtlas/actions/runs/49167549967) passed the installer action and dependency policy, Rust checks, and native jobs on Linux, Windows, Intel macOS and Apple Silicon. All four passed the fixed PDF parser and document resource steps. CodeQL passed.

The merged manifest and lockfile matched [the rebased Cargo proposal](https://github.com/styler-ai/ProjectAtlas/pull/813) byte for byte. Both workflow files matched [the Actions proposal](https://github.com/styler-ai/ProjectAtlas/pull/795). Both superseded proposals closed. GitHub reported zero open Dependabot alerts and zero outstanding Dependabot PRs on 14 December 2026 in Berlin.

A separate integrated Linux preview passed the packaged CLI and Center browser workflows. A 600-row numbered PDF retained every item, and an unchanged refresh performed no parsing. The dependency updates introduce no new architecture boundary. Keep the final release rehearsal and fresh parser proof under #493 because the lockfile changed.
