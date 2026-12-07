# Patch the workspace serialization dependency

## Goals / Non-Goals

Restore the locked all-feature dependency gate and verify the supported serialization paths. Application protocol changes, unrelated dependency updates and advisory exceptions are outside scope.

## Decisions

Update `serde_json` from 1.0.154 to 1.0.157 through Cargo's existing workspace lock. RustSec identifies 1.0.157 as the first patched version. The registry lists Rust 1.71 as its minimum and records the existing license and dependency declarations. Keep the workspace manifest and feature selection in place. The normal CLI and MCP contracts provide compatibility evidence. The advisory establishes an affected dependency, and ProjectAtlas reachability remains unproven.

## Risks / Trade-offs

A general lockfile update would mix package changes. Review the exact package diff and use the repository's existing all-feature dependency check. Exercise actual CLI and MCP behavior to catch output or effect drift.

## Migration Plan

Resolve the exact patched version on `main` through the issue's PR and refresh the Ruby and wider language branches onto the accepted commit before their new hosted runs. Retain the existing lockfile gate and release proof procedures.

## Dependencies / Cross-Issue Impact

#790 blocks #563 because the refreshed Ruby branch cannot pass the current dependency gate. It also directly blocks #493 for exact release admission.

## Open Questions

None.
