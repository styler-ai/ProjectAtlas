## 1. Contract planning (#852)

- [x] 1.1 Specify center-refresh-recovery behavior, failure controls, dependencies and non-goals for #852.

## 2. Implementation and verification (#852)

- [ ] 2.1 Reproduce the CLI node edit and capture the typed reason, counts and time through explicit watch --once.
- [ ] 2.2 Propagate refresh state and recovery across views, preserving selection and camera until verification.
- [ ] 2.3 Test ordinary edits, deletion, restore, slow and refused scans and automatic Follow resumption after success.
- [ ] 2.4 Run `openspec validate explain-refresh-limits-and-resume-follow --strict` and `cargo test --workspace --all-features --locked`. Record focused reproduction, installed results and limitations under #852.
- [ ] 2.5 Review the final implementation against the architecture diagrams, update the diagrams or implementation until they agree, or reconfirm the reasoned N/A.
