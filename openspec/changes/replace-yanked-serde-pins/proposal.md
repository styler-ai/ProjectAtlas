# Replace yanked Serde pins

## Why

Fresh RC1 source validation rejects the locked Serde 1.0.229 family because crates.io yanked those releases. The vendored `ignore` standalone test workspace also locks the yanked core and derive packages.

## What Changes

Resolve the Serde packages to 1.0.230 in both affected lockfiles. Verify the locked dependency policy, the native CLI and MCP serialization contracts, and the standalone ignore tests.

## Capabilities

- `workspace-dependency-integrity` covers the accepted resolution and existing CLI, MCP, Memory Atlas, and standalone test compatibility.

## Impact

#798 restores dependency admission for #563 and #493. The root lockfile updates three packages. The standalone `ignore` test lockfile updates two. The existing Rust toolchain, package edges, features, command interfaces, and database schema remain the compatibility baseline.
