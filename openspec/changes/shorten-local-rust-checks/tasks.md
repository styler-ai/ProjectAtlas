## 1. Contract planning (#865)

- [x] 1.1 Record the Windows push and hosted baseline. Define which checks stay local, which run on GitHub and how missing results fail.

## 2. Implementation and verification (#865)

- [x] 2.1 Preserve local identity, issue, compilation and fast checks. Prove a broken change stops the push and direct main keeps full verification.
- [ ] 2.2 Require selected Windows end-to-end targets. Test full, narrow, mixed, missing, cancelled, failed and wrong revision results with the planner and `cargo test --locked -p projectatlas-cli --all-features --test e2e_delivery`.
- [x] 2.3 Prepare Chromium before native builds. Verify selection, failure handling and Windows npm coverage. Remove repeated work while preserving native and release checks.
- [x] 2.4 Document the schedule and local reproduction commands. Check the architecture diagram, OpenSpec and IssueOps.
- [ ] 2.5 Compare the first push and a follow-up on the same PR. Inspect hosted logs for selected tests, native installs and the aggregate. Report developer wait, runner time and remaining delays.
