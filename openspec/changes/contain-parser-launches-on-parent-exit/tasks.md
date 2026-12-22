## 1. Contract planning (#871)

- [x] 1.1 Document both Windows launch failures, the handoff diagram and the outside observer. Run `openspec validate contain-parser-launches-on-parent-exit --strict` and check IssueOps.

## 2. Implementation and verification (#871)

- [x] 2.1 Make a Windows test parent exit during a delayed launch. Prove the test catches a surviving child or open pipe before the fix and leaves an unrelated process alive.
- [x] 2.2 Protect the exact child from creation through handoff. Test cancellation, timeout before and after creation, late return, successful transfer and capacity release with `cargo test --locked -p projectatlas-cli --all-features --lib parser_supervisor`.
- [x] 2.3 Preserve the original error. Inject cleanup failures before and after the caller returns. Verify the immediate or deferred diagnostic, refusal after uncertain cleanup and one healthy recovery after confirmed cleanup.
- [x] 2.4 Run `cargo test --locked -p projectatlas-cli --all-features --test parser_supervisor_adversarial` repeatedly on Windows. Verify parent exit, child exit and both streams closing. Test packaged interruption, restart and preservation of the prior index.
- [x] 2.5 Check the implementation against the diagram, run strict OpenSpec and IssueOps, repeat the Windows push and inspect the supported Windows, Linux and macOS checks.
