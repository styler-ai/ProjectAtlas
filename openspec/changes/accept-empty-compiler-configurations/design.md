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

## Dependencies / Cross-Issue Impact

This change builds on #385 and blocks #490 fixture acceptance and #493 RC1 publication. It shares the existing [transactional publication flow](https://github.com/styler-ai/ProjectAtlas/blob/main/docs/projectatlas-3-architecture.md#user-content-index-and-transactional-publication-flow).

## Open Questions

None.
