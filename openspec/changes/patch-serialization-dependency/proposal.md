# Patch the workspace serialization dependency

## Why

RUSTSEC-2026-0649 affects the workspace's locked `serde_json` version. The all-feature dependency policy rejects that resolution when refreshing the Ruby branch for 0.6.0 RC1.

## What Changes

Use the first patched `serde_json` release and exercise established CLI and MCP serialization contracts against the new lockfile.

## Capabilities

- `workspace-dependency-integrity` records the affected dependency floor and the release proof for the existing runtime boundaries.

## Impact

The root `Cargo.lock` changes by one package version and checksum. The existing CLI, MCP, TOON and SQLite code and current workspace feature selection continue to own their normal behavior. Issue #790 supplies the accepted baseline for #563 and #493.
