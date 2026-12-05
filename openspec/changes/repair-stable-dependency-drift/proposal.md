## Why

Current RustSec and registry checks reject the v0.5.1 lockfile. Promote a stable build with supported dependency versions and verify the behaviors those dependencies own.

A fresh audit also rejects two transitive packages in the separate Mermaid validator lockfile. IssueOps uses that validator to check architecture evidence.

The required native proof also found that the Windows installer can resolve `Expand-Archive` to an incompatible module when Desktop PowerShell inherits the PowerShell 7 module path through an intermediate process. ZIP extraction fails before runtime validation.

## What Changes

- Refresh the exact locked MCP SDK, bundled SQLite, Linux filesystem helpers, and snapshot signature dependency. Remove the unmaintained Chrono transitive dependency.
- Replace confirmed yanked versions in the unchanged Tokio and PDF runtime feature families.
- Refresh DOMPurify and `ws` within Mermaid's and jsdom's existing dependency ranges. Preserve diagram parsing and the existing npm policy.
- Check the old build's affected features and callers, and preserve local stdio, database, PDF, filesystem, and snapshot workflows.
- Extract checksum-verified Windows release ZIPs with the .NET API available to the running host. Preserve archive staging, version validation, and release-only fallback behavior.

## Capabilities

### New Capabilities

- `stable-dependency-compatibility`: current registry and advisory-policy admission with compatibility proof for affected public routes.

### Modified Capabilities

No changes to public capabilities or storage formats.

## Impact

The workspace dependency registry and lockfile, existing Rust dependency policy, the CLI MCP transport and snapshot layer, the bundled SQLite engine, Linux metadata preservation, the PDF Wasm runtime, the Windows release installer and owning asset tests, and the CI-only Mermaid validator lockfile.

## Release Scope

Direct implementation child and blocker of v0.5.1 release owner #715. The corrected dependency graph is needed before #766 can land through normal gates. The 0.6.0 candidate inherits the accepted dependency baseline.

## Non-Goals

New public transports, a database schema change, different cryptographic formats, or driver/runtime replacement beyond the affected package versions.
