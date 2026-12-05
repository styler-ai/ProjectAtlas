## Context

A current dependency-policy check found five advisories in the existing lockfile. The first corrected resolution exposed newly yanked versions and parallel Jiff lines. The supported runtime uses RMCP for local stdio, bundled SQLite for the worktree Atlas, Wasmi for document extraction, Ed25519 for optional derived snapshot signatures, and Linux metadata helpers to preserve root and filesystem policy during recovery.

The exact native Windows job reached the required invalid-runtime test after validating the archive checksum. The Desktop PowerShell installer failed in archive extraction because an inherited module expected an unavailable .NET overload. PowerShell 7 removes its module paths when it directly starts Desktop PowerShell. A process started through Cargo inherits the original module paths.

The required diagram-validator audit reports newly affected DOMPurify and `ws` versions. DOMPurify comes from Mermaid and `ws` comes from jsdom. ProjectAtlas uses a bounded Node process to parse Mermaid syntax with a default jsdom document and consumes only parser success or failure. The DOMPurify advisories require a template engine to evaluate reparsed sanitized markup. The `ws` advisory requires an open WebSocket exchanging traffic with a peer. The validator dependencies and their advisory policy are scoped to the CI lockfile.

## Goals / Non-Goals

Clear current advisory and registry failures with a small dependency update. Keep installed CLI and MCP discovery, typed result behavior, existing authored state and WAL handling, snapshot policy, filesystem metadata, and the existing PDF guest and host controls.

## Decisions

- Use RMCP 3.12.1 with the existing explicit server, stdio and macro features. The two HTTP client transports are absent from this build. The SDK now makes Chrono optional and uses Jiff 1 with the chosen features. Git date parsing still uses Jiff 0.2. Keep duplicate exclusions exact to the relevant packages and versions, with their owning dependency paths documented in the policy.
- Upgrade rusqlite 0.40 to 0.41 with bundled SQLite 3.54.1. This driver release changes hook registration to exclusive borrows. Preserve the borrowed graph and text result APIs, active SQLite read transactions, and one-instruction legacy accounting through the existing private scoped progress guard. Only this guard owns the native progress slot. It registers a non-reentrant callback against the existing handle, refuses overlapping scopes on that handle, and clears the callback before freeing its owned state. Callback panics stop the read at the native boundary. The test observer uses closed cancellation and deadline actions. Keep safe driver trace and authorizer hooks on exclusive test connections. The schema, queries, migrations, WAL and backups keep their existing ownership.
- Keep the existing Ed25519 signature path and use a patched locked Curve25519 implementation. Verify supported shipping build settings as well as signature compatibility.
- Update Rustix and the xattr wrapper together. The old wrapper uses a zero-length Rustix call as the size query after its initial buffer is too small. The updated wrapper calls the explicit size-query API. Verify empty, small, and larger attributes and retain legitimate metadata operations. Preserve the standalone parser feature graph across #766 integration.
- Replace yanked locked pin-project-lite and Wasmi versions with compatible unyanked releases. Keep Wasmi and its core on the same release and preserve the existing Wasm guest, feature selection, resource ceilings and result contracts.
- Update the Mermaid validator lockfile to DOMPurify 3.5.1 and `ws` 8.23.1 within the selected direct dependencies' existing ranges. Keep the direct Mermaid and jsdom pins, KaTeX override, bounded parser entry point and npm audit policy. Verify locked installation, validator tests and IssueOps syntax checks. [DOMPurify advisory fixed in 3.4.18](https://github.com/advisories/GHSA-qm7q-q8h9-jg8q) · [DOMPurify follow-up fixed in 3.5.0](https://github.com/advisories/GHSA-hrxw-jjj6-2g2j) · [`ws` advisory](https://github.com/advisories/GHSA-37g9-w4hg-h9qr)
- Extract Windows release ZIPs into a fresh child of the private checksum staging directory using the two-argument .NET `ZipFile.ExtractToDirectory` API. Load the framework compression assembly in Desktop PowerShell. Keep the existing download checksum, executable selection, version validation, fallback, and cleanup. Exercise the successful locked-mirror install and invalid-runtime rejection under an explicitly selected incompatible archive module in the native test process. The hosted release-workflow extraction commands run directly in PowerShell 7 and use its own module.

| Advisory | Disposition for the previous runtime |
| --- | --- |
| RUSTSEC-2026-0543 | Maintenance notice. RMCP and its schema features carried Chrono. The new SDK's explicit features remove that dependency. |
| RUSTSEC-2026-0620 | Snapshot signing and verification use Ed25519. The affected AVX-512 backend requires an explicit build option or target instruction set absent from the supported shipping config. A custom build can select it. |
| RUSTSEC-2026-0459 | The project bundles the affected SQLite version. A trusted operator can open an existing database with sibling WAL data. Normal admission checks identity and supported versions but the upstream issue is in SQLite's database/WAL handling. Exposure requires the admitted pair to be writable by a less trusted source. |
| RUSTSEC-2026-0462 | Unreachable through the enabled RMCP transport features. The server serves local stdio and the test client uses that transport. |
| RUSTSEC-2026-0486 | The Linux metadata owner reaches Rustix through `xattr::FileExt`. The old wrapper starts with a nonempty buffer and uses a safe initialized empty buffer for its size query. Its fallback can observe a zero size if metadata changes between reads. Treat this as a possible affected call path and replace both crates. |

## Architecture Diagrams

N/A: The dependency and Windows extraction repairs preserve the existing ownership and communication boundaries.

## Risks / Trade-offs

The MCP SDK may change its default handshake, serialized discovery schemas, or tool replies. A new SQLite engine can change planner choices, lock behavior or resource use. Wasmi may change document parser limits or results. Run the existing public-route contracts and repeat affected native and installed release evidence against the new lockfile.

## Migration Plan

Upgrade through the normal locked build and native installers. The dependency update adds no schema migration, data conversion or host configuration change. Use existing backup, restore and rollback procedures and verify supported reopen behavior with the old release and new candidate on disposable state.

## Dependencies / Cross-Issue Impact

Required before stable release acceptance #715. #766 consumes this dependency baseline and keeps ownership of MCP error status and optional parser-supervisor behavior. The version bump and hosted release use the new lockfile and rebuild affected parser inputs.

## Open Questions

None.
