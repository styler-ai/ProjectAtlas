## 1. Contract planning (#854)

- [x] 1.1 Specify file-summary-navigation behavior, failure controls, dependencies and non-goals for #854.

## 2. Implementation and verification (#854)

- [x] 2.1 Trace the actual handler and selected-source call in the same revision and inspect analogous catalog edges.
- [x] 2.2 Correct both selectors and explanations in atlas.architecture.json and reconcile any retired handler references.
- [x] 2.3 Test installed cross-view source lines and Follow using a valid unrelated symbol as a negative control.
- [x] 2.4 Run `openspec validate correct-file-summary-diagram-selectors --strict` and `cargo test --workspace --all-features --locked`. Record focused reproduction, installed results and limitations under #854.
- [x] 2.5 Review the final implementation against the architecture diagrams, update the diagrams or implementation until they agree, or reconfirm the reasoned N/A.
