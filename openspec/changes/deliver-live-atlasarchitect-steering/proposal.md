# Make the Architecture Steering Center a live project map that coding agents can inspect and improve

## Why

An architect watching agents change an app or monorepo needs to compare intended design with observed behavior, understand the consequences and steer from the host conversation. Keep the map visible on monitor two.

## What Changes

Keep the architecture hierarchy, observed graph, agent focus and reader selection distinct. Use stable IDs across navigation, filters and revisions. Deliver the shared Rust path in #860 before expanding the UI. Retain the host conversation for discussion. Use V3 for interaction and the written cases below for full RC2 scope.

Keep the available diagrams within reach of the component map. Let each window fit its own canvas, follow verified activity and return to the reader’s position without changing the selected evidence.

An agent proposes views and explains findings from the actual project. Atlas verifies the evidence and reuses its existing analyses. Open **Architecture Monitor** from the map or graph to see what needs attention, what changed and which fixes passed verification. Keep **Opportunities** as the list behind the charts.

## Capabilities

- `atlasarchitect-workspace` adds requirements to support evidence-backed architectural navigation, agent collaboration and reviewed steering using the V3 interaction model.

## Impact

**All of #859 is required for v0.6.0-rc2.** [#797](../migrate-local-atlas-workflows-to-cli/proposal.md) owns CLI migration, [#823](../connect-atlasarchitect-to-desktop-and-embedded-hosts/proposal.md) local desktop and embedded ChatGPT, [#857](../verify-installed-rc2-architecture-workflows/proposal.md) installed proof and #493 release acceptance. See #466 for browsing, #464 for communities and #751 for traceability. #357 remains separate.

Owner [#859](https://github.com/styler-ai/ProjectAtlas/issues/859) under #493. RC2 planning proposal. Ready for implementation after planning review and acceptance of the mapping. Implementation and installed verification remain open.

## Non-Goals

No parallel index, second ChatGPT renderer, private conversation scraping, unattended refactoring on detection, blanket adoption of design patterns, public hosting of local evidence or mutation of the frozen RC1 release. This issue grants no automatic commit, push or release authority. No Theia dependency, Codex fork, separate agent runtime or replacement for the host conversation in this release.
