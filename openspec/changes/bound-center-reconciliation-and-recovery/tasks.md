## 1. Contract planning (#847)

- [x] 1.1 Specify center-reconciliation behavior, failure controls, dependencies and non-goals for #847.

## 2. Implementation and verification (#847)

- [x] 2.1 Capture held-time, revision, request and CPU traces with one and two hosts, idle MCP and multiple tabs.
- [x] 2.2 Implement bounded polling, cancellation, typed recovery and explicit catalog presence handling.
- [x] 2.3 Test quiet and ignored-tree controls, real edits, stalled checks and recovery with a populated checkout.
- [x] 2.4 Run `openspec validate bound-center-reconciliation-and-recovery --strict` and `cargo test --workspace --all-features --locked`. Record focused reproduction, installed results and limitations under #847.
- [x] 2.5 Review the final implementation against the architecture diagrams, update the diagrams or implementation until they agree, or reconfirm the reasoned N/A.
