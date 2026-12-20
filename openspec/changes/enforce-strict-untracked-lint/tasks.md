## 1. Contract planning (#858)

- [x] 1.1 Specify untracked-lint-enforcement behavior, failure controls, dependencies and non-goals for #858.

## 2. Implementation and verification (#858)

- [ ] 2.1 Reproduce all four flag combinations in RC1 CLI and atlas_lint and preserve results before #797 removal.
- [ ] 2.2 Share inventory evaluation between strict and report modes without changing classification, purposes or Git handling.
- [ ] 2.3 Assert exit status, payload and counts in JSON and TOON across clean, permitted and disallowed fixtures and supported adapters.
- [ ] 2.4 Run `openspec validate enforce-strict-untracked-lint --strict` and `cargo test --workspace --all-features --locked`. Record focused reproduction, installed results and limitations under #858.
- [ ] 2.5 Review the final implementation against the architecture diagrams, update the diagrams or implementation until they agree, or reconfirm the reasoned N/A.
