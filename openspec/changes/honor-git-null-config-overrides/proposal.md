# Honor Git null-device configuration overrides

## Why

Git documents `/dev/null` as a way to disable either selected configuration level. The packaged Linux ProjectAtlas runtime instead reports incomplete verification because it tries to load the sentinel as a regular policy file. Native Git accepts both overrides, and ProjectAtlas succeeds with an empty regular file as a control. [Git environment documentation](https://git-scm.com/docs/git#Documentation/git.txt-GITCONFIGGLOBAL) · [ProjectAtlas issue #802](https://github.com/styler-ai/ProjectAtlas/issues/802)

## What Changes

Treat the exact documented token in either supported direct configuration environment variable as an explicit disable for that level. Record the original environment value and apply the existing selection, precedence, default excludes, and verification rules to every remaining input.

## Capabilities

- `external-source-policy` handles explicit Git configuration disable settings consistently in initialization, full reconciliation, incremental refresh, and watcher admission.

## Impact

#802 changes the filesystem policy selector shared by source and document admission. The current CLI and MCP routes, database schema, publication ownership, and regular-file policy continue to apply. The planned change requires native platform and independent review evidence before release admission.
