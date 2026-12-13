## Why

A populated large checkout hit the publication deadline during the one-time RC1 derivation upgrade. SQLite retained almost 20 GiB of temporary page copies while replacing a graph in a 3.7 GiB database.

## What Changes

Use the generation transaction as the rollback boundary for a full graph write owned by publication. Keep the existing savepoint for callers that borrow a publication and can recover within it. Check cancellation between index rebuilds.

## Capabilities

### New Capabilities

- `graph-publication-storage` — bounded rollback storage for full graph publication.

## Impact

Both native CLI and MCP share this publisher. The database schema, graph identities, projection limits, partial refresh rules and durability settings stay unchanged.
