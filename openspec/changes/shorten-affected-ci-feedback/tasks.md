## 1. Contract planning (#862)

- [x] 1.1 Specify the checks for issue planning, mixed changes, independent builds and missing results. Identify the slow steps in the original hosted run.

## 2. Implementation and verification (#862)

- [x] 2.1 Preserve issue map checks in IssueOps. Replay the original planning diff through the shared planner and test mixed changes, renames, deletions, unknown paths and full runs.
- [x] 2.2 Schedule independent native builds concurrently. Test selection, successful and unsuccessful results, toolchain setup, budgets and artifact handling with planner checks and `cargo test --locked -p projectatlas-cli --all-features --test e2e_delivery`.
- [x] 2.3 Document which checks run for each event and changed path. Render and inspect the CI diagram and run strict OpenSpec and IssueOps validation.
- [x] 2.4 Reject an ambiguous, closed or unmapped owner before scheduling builds. Replay the six affected dependency PRs, test a valid owner, and fix and verify the Windows Clippy checks.
- [x] 2.5 Verify Windows pre-push checks under a standard account. Keep every privileged fixture mandatory on the native runner and cover the native path and PowerShell cases.
