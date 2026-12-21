## 1. Contract planning (#860)

- [x] 1.1 Specify atlas-evidence-freshness behavior, failure controls, dependencies and non-goals for #860.

## 2. Implementation and verification (#860)

- [x] 2.1 Reconcile the owning OpenSpec changes. Add proposal, design, spec deltas, tasks, implementation diagrams and the ownership inventory. Map requirements to issue, worktree, tests and evidence. Run strict validation before implementation.
- [x] 2.2 Characterize existing CLI, TUI, hook, database and Center behavior. Record duplicate rules and work, missing ownership and regression fixtures. Start with repository token synchronization and source-to-component mapping.
- [x] 2.3 Establish shared Rust use cases, typed errors, scope checks and revision handling. Route existing consumers through them. Remove moved JavaScript and adapter logic. Document compatible migration and rollback.
- [x] 2.4 Implement scoped change handling and the review lifecycle. Bound updates, retry and recovery. Trace changes with typed reasons and revision IDs without logging secrets, private drafts or source payloads.
- [x] 2.5 Deliver the first working path in Acceptance criteria with #797 and #823 before wider UI rollout. Record the shared Rust entry points used by each adapter and verify behavior with the Center closed.
- [x] 2.6 Add regression tests for ownership boundaries, duplicated work and divergent results. Include exact Rust test commands and OpenSpec validation commands in the owning tasks. Obtain independent architecture and implementation review.
- [ ] 2.7 Run `openspec validate share-rust-review-and-freshness-services --strict` and `cargo test --workspace --all-features --locked`. Record focused reproduction, installed results and limitations under #860.
- [ ] 2.8 Review the final implementation against the architecture diagrams, update the diagrams or implementation until they agree, or reconfirm the reasoned N/A.

## Verification commands

Run the focused checks from the [operation inventory](design.md#operation-owners) before the complete workspace tests in 2.7. Use a temporary directory outside a Git checkout for the tests that require a plain directory.

```sh
openspec validate share-rust-review-and-freshness-services --strict
cargo test --locked --all-features -p projectatlas-db -p projectatlas-service --lib -- architecture::tests:: tasks::tests:: review_migration worktree_usage
cargo test --locked --all-features -p projectatlas-cli --bin projectatlas -- center::live::tests:: synchronization
cargo test --locked --all-features -p projectatlas-cli --test e2e_delivery -- packaged_cli_commands_own_their_real_sqlite_effects packaged_cli_surface_preserves_frozen_routes_and_defaults --exact
cargo test --locked --all-features -p projectatlas-cli --test e2e_lifecycle -- bundled_hook_
```

For the [installed browser suite](../../../docs/architecture-steering-center.md#repeat-the-browser-checks), install the locked browser dependencies first. Set `PROJECTATLAS_TEST_CENTER_BROWSER=1` for the following command and confirm the output includes the two-window review, restricted embedded selection, sibling usage, task and recovery checks.

```sh
cargo test --locked --all-features -p projectatlas-cli --test e2e_delivery -- plugin_installer_writes_real_harness_configs --exact --nocapture
```

Compare the same project, subject, evidence revision and decision after closing the server. Confirm the paired guide loses access on revocation and that the CLI can still inspect the review. The iframe fixture verifies the protocol and renderer. The installed host, upgrade and sustained workload matrix belongs to [#857](../verify-installed-rc2-architecture-workflows/tasks.md).
