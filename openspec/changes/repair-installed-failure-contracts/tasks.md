# Tasks

## 1. Accept the repair boundary

- [x] 1.1 Finalize the reproduced failure scope, contracts, Rust pattern fit, independent specification review, native #715 parent/blocker graph and synchronized IssueOps mapping before implementation.

## 2. Repair installed runtime behavior

- [x] 2.1 Return tool-error envelopes from the shared MCP conversion for command failures while preserving typed recovery bodies, legacy relation diagnostics and successful report compatibility; prove representative real stdio failures and subsequent successful calls.
- [ ] 2.2 Retain actionable bounded parser-worker diagnostics independently of protocol fence width. Prove short, long, fragmented, truncated, flooded and stalled streams, exact, partial and wrong fences, Windows admission and bounded cleanup without relaxed deadlines.
- [x] 2.3 Normalize inherited-only Linux capabilities solely in the spawned worker before exec, preserve parent state and zero-capability worker admission, and retain privileged/unsanitized refusal. Prove real installed optional-parser verify, enable, scan, CLI/MCP watch and lifecycle compatibility without a cleared-parent wrapper.

## 3. Verify and integrate

- [ ] 3.1 Pass affected and required locked Rust/workspace, stdio, parser, platform, source-policy, OpenSpec and IssueOps gates. Reconcile complete findings and compatibility and obtain independent implementation and acceptance review for normal integration before stable packaged acceptance.

## Verification

Use cargo fmt --all --check; cargo check --workspace --all-targets --all-features --locked; cargo clippy --workspace --all-targets --all-features --locked -- -D warnings; cargo test --workspace --all-features --locked; cargo test --doc --workspace --all-features --locked; RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --locked. Run owning shared conversion, real MCP stdio and parser protocol/containment/lifecycle tests, native platform gates, strict-strings, strict OpenSpec and planned/candidate IssueOps. Retain the original failures and verify installed corrected runtime through normal package acceptance.

Run the standalone Linux optional parser worker build and supervisor launch test without default features. On native Windows, run both broker regression cases for truncated admission and bounded cleanup of a late unassigned exit. The #715 release repeats installed proof on exact stable packages.
