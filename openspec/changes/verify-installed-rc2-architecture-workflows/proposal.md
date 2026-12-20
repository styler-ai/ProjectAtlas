# Verify RC2 Center features, fixes and regressions in the installed ProjectAtlas release

## Why

RC1 passes the packaged Center checks on Linux, yet the same binary on the populated main checkout can remain unusable. A passing fixture, readiness hook or parity report cannot establish end-to-end usability.

## What Changes

Keep predecessor reproduction distinct from final candidate proof. A mock host cannot validate a real host permission. Associate results with behavior-relevant inputs and invalidate affected proof when those inputs change. Report an unavailable required host as blocked.

## Capabilities

- `rc2-installed-evidence` adds requirements to require independently reproducible evidence from installed candidates for each architecture workflow and regression.

## Impact

Both existing behavior and all #859 features block RC2 acceptance. Include #850 and #855 in the graph and diagram regression matrix. Preserve frozen RC1, native milestone membership, stable Latest and existing publication authority. Compare installed RC2 artifacts before publication and repeat against released assets under #493 when authorized.

Owner [#857](https://github.com/styler-ai/ProjectAtlas/issues/857) under #493. RC2 planning proposal. Ready for implementation after planning review and acceptance of the mapping. Implementation and installed verification remain open.

## Non-Goals

No release authorization, live conversation scraping, or changes to stable customer projects as test fixtures.
