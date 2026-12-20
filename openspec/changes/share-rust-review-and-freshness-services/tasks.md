## 1. Contract planning (#860)

- [x] 1.1 Specify atlas-evidence-freshness behavior, failure controls, dependencies and non-goals for #860.

## 2. Implementation and verification (#860)

- [ ] 2.1 Reconcile the owning OpenSpec changes. Add proposal, design, spec deltas, tasks, implementation diagrams and the ownership inventory. Map requirements to issue, worktree, tests and evidence. Run strict validation before implementation.
- [ ] 2.2 Characterize existing CLI, TUI, hook, database and Center behavior. Record duplicate rules and work, missing ownership and regression fixtures. Start with repository token synchronization and source-to-component mapping.
- [ ] 2.3 Establish shared Rust use cases, typed errors, scope checks and revision handling. Route existing consumers through them. Remove moved JavaScript and adapter logic. Document compatible migration and rollback.
- [ ] 2.4 Implement scoped change handling and the review lifecycle. Bound updates, retry and recovery. Trace changes with typed reasons and revision IDs without logging secrets, private drafts or source payloads.
- [ ] 2.5 Deliver the first working path in Acceptance criteria with #797 and #823 before wider UI rollout. Record the shared Rust entry points used by each adapter and verify behavior with the Center closed.
- [ ] 2.6 Add regression tests for ownership boundaries, duplicated work and divergent results. Include exact Rust test commands and OpenSpec validation commands in the owning tasks. Obtain independent architecture and implementation review.
- [ ] 2.7 Run `openspec validate share-rust-review-and-freshness-services --strict` and `cargo test --workspace --all-features --locked`. Record focused reproduction, installed results and limitations under #860.
- [ ] 2.8 Review the final implementation against the architecture diagrams, update the diagrams or implementation until they agree, or reconfirm the reasoned N/A.
