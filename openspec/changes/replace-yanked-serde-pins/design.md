# Replace yanked Serde pins

## Goals / Non-Goals

Restore the locked all-feature dependency gate and the standalone vendored ignore resolution. Preserve the existing runtime behavior, dependency topology, vendor sources, and schema.

## Decisions

Resolve `serde`, `serde_core`, and `serde_derive` to 1.0.230 in the root workspace and the two corresponding packages in the standalone `ignore` lockfile. The registry lists 1.0.230 as available with a Rust 1.71 minimum. The supported repository toolchain is Rust 1.98. Compare every tracked Cargo lockfile and retain the existing feature and dependency edges. [Serde release](https://docs.rs/crate/serde/1.0.230)

## Risks / Trade-offs

A wider lockfile update would mix additional compatibility changes into the fix. Compare package versions, checksums, and dependency adjacency. Exercise JSON and TOON output and the SQLite effects of normal CLI and MCP workflows against the resolved packages.

## Migration Plan

Accept #798 on `main` and refresh #563 from that accepted commit. Run the existing native release gates on the corrected candidate and verify the clean optional parser handoff against the new lockfile. Use the existing predecessor compatibility and rollback checks.

## Dependencies / Cross-Issue Impact

#798 blocks #563 because hosted verification rejects the yanked workspace packages. It also directly blocks #493 for exact RC1 release admission.

## Open Questions

None.
