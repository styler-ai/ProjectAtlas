## 1. Contract planning (#853)

- [x] 1.1 Specify center-inspector-continuity behavior, failure controls, dependencies and non-goals for #853.

## 2. Implementation and verification (#853)

- [ ] 2.1 Capture scroll, dimensions, focus and view identity at 1280 × 720 while Sequence receives three-second reports.
- [ ] 2.2 Preserve unchanged inspector state and handle deliberate selection, collapse and layout changes.
- [ ] 2.3 Run five-report pointer and keyboard checks on About, selection and narrow layouts with live expiry.
- [ ] 2.4 Run `openspec validate preserve-inspector-reading-position --strict` and `cargo test --workspace --all-features --locked`. Record focused reproduction, installed results and limitations under #853.
- [ ] 2.5 Review the final implementation against the architecture diagrams, update the diagrams or implementation until they agree, or reconfirm the reasoned N/A.
