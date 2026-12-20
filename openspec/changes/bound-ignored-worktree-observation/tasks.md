## 1. Contract planning (#848)

- [x] 1.1 Specify checkout-observer-budget behavior, failure controls, dependencies and non-goals for #848.

## 2. Implementation and verification (#848)

- [ ] 2.1 Vary sibling registrations, physical directories, dependencies and browser artifacts independently against a clean control.
- [ ] 2.2 Bound watcher registration and traversal while preserving tracked and re-included paths and branch transitions.
- [ ] 2.3 Measure 0, 1 and 100 siblings and test included edits, ignore changes, sibling isolation and uncertainty.
- [ ] 2.4 Run `openspec validate bound-ignored-worktree-observation --strict` and `cargo test --workspace --all-features --locked`. Record focused reproduction, installed results and limitations under #848.
- [ ] 2.5 Review the final implementation against the architecture diagrams, update the diagrams or implementation until they agree, or reconfirm the reasoned N/A.
