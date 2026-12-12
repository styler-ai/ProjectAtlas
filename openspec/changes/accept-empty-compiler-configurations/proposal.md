# Accept empty ECMAScript compiler configurations

## Why

Initial indexing fails on the unmodified VS Code snapshot used by the RC1 agent evaluation. Four nested compiler configuration files are empty. The JSONC adapter returns JSON null when it finds no root value, and the graph configuration loader treats that result as a present non-object value. The repository has no usable publication even though an empty compiler configuration is valid. [Issue #808](https://github.com/styler-ai/ProjectAtlas/issues/808)

## What Changes

Load an empty, whitespace-only, or comment-only compiler configuration as an empty object, including input with a supported UTF-8 byte order mark. Keep that configuration in the nearest-config selection. Explicit non-object values, malformed syntax, invalid UTF-8, unsafe targets, and exhausted budgets retain their existing failure behavior.

## Capabilities

- `empty-compiler-configuration` covers the default configuration boundary within the existing configured ECMAScript module resolver.

## Impact

Both initial and incremental graph staging use the same loader. The change lets #490 use the exact pinned source and keeps the configured module resolution contract delivered by #385. The resulting fix is part of the RC1 acceptance owned by #493.
