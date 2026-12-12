# Empty compiler configurations in the configured module resolver

## Goals / Non-Goals

Publish the complete repository when a discovered `tsconfig.json` or `jsconfig.json` has no root value. Preserve nearest-config resolution and typed errors for invalid inputs. Configuration inheritance, parser syntax, path normalization, resource ceilings and message formats stay within their existing contracts.

## Decisions

The repository compiler configuration loader owns the distinction between an absent JSONC root and a present non-object root. Both the full and incremental graph stages call it with the selected, hash-verified input nodes. Native TypeScript resolves an absent root expression to an empty configuration object. [TypeScript compiler behavior](https://github.com/microsoft/TypeScript/blob/v5.9.3/src/compiler/commandLineParser.ts#L2394-L2444)

Use the existing JSONC library's absent-value result only when its typed deserializer returns null. A default object reaches the existing config decoder. This preserves a nested configuration boundary with no configured aliases. The normal object and error paths retain the current parser and validations. Each potentially repeated read of the syntax is bounded by the existing one-MiB file cap and uses the same already-read bytes.

## Risks / Trade-offs

Explicit null, root arrays, and invalid comments must never be treated as defaults. Unit tests cover absence and explicit invalid values for both config kinds. A normal CLI and MCP publication test verifies the empty boundary against an applicable parent and confirms correct alias edges after refresh. The exact VS Code snapshot verifies the original failure without editing files in the scored fixture.

## Migration Plan

The existing full initialization and incremental paths use the corrected loader. An incomplete first scan can retry on the corrected executable. A previously valid publication uses the same nearest-config, hash freshness, and generation contracts.

## Verification

The unmodified VS Code snapshot at `1b6a188127eeaf9194f945eb6eb89a657e93c54c` still has all four zero-byte compiler configuration files. The corrected optimized Linux runtime indexed 16,236 files and returned `createDecorator` from the exact published source file. The pinned source digest matched before and after the operation.

Both compiler configuration kinds passed the unit matrix for absent roots and explicit invalid roots. The CLI and MCP regression verified initial publication, parent inheritance after removing a nested configuration, and restoration of the default boundary after adding it back. The frozen delivery inventory and tamper controls passed.

[Protected CI](https://github.com/styler-ai/ProjectAtlas/actions/runs/48954303157) passed on Linux, Windows, Intel macOS and Apple Silicon for `3aa43df7`. The [Rust job](https://github.com/styler-ai/ProjectAtlas/actions/runs/48954303157/job/150568600066) ran the loader, CLI and MCP regression and all three frozen inventory controls. Terra High found no material issues. [PR #809](https://github.com/styler-ai/ProjectAtlas/pull/809) merged with the same tree at `ea9c19e7`.

## Dependencies / Cross-Issue Impact

This change builds on #385 and blocks #490 fixture acceptance and #493 RC1 publication. It shares the existing [transactional publication flow](https://github.com/styler-ai/ProjectAtlas/blob/main/docs/projectatlas-3-architecture.md#user-content-index-and-transactional-publication-flow).

## Open Questions

None.
