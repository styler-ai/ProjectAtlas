## 1. Contract planning (#849)

- [x] 1.1 Specify symbol-relations-recovery behavior, failure controls, dependencies and non-goals for #849.

## 2. Implementation and verification (#849)

- [ ] 2.1 Capture the handler, symbol slice and larger-output control on RC1 through CLI and MCP before retirement.
- [ ] 2.2 Separate decode exhaustion from input validation and implement bounded progress or typed recovery in shared Rust.
- [ ] 2.3 Exercise dense, empty, long and truncated cases in both directions and formats. Execute suggested recoveries on supported routes.
- [ ] 2.4 Run `openspec validate recover-bounded-symbol-relations --strict` and `cargo test --workspace --all-features --locked`. Record focused reproduction, installed results and limitations under #849.
- [ ] 2.5 Review the final implementation against the architecture diagrams, update the diagrams or implementation until they agree, or reconfirm the reasoned N/A.
