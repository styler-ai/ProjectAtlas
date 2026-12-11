## 1. Contract

- [x] 1.1 Record the three yanked Serde packages, corrected resolution, affected lockfiles, compatibility proof, and release dependencies.

## 2. Implementation

- [x] 2.1 Update only the affected Serde package versions and checksums in both lockfiles, verify unchanged dependency edges, and pass the locked all-feature dependency policy.
- [x] 2.2 Pass the standalone ignore suite and exercise the existing JSON, TOON, and Memory Atlas contracts through the newly built CLI and MCP runtime, obtain independent review, and pass the required workspace and hosted gates.
