## 1. RC2 contract (#878)

- [x] 1.1 Specify the separate Architecture task list and Task Monitor, source rules, timing, advice and installed acceptance. Render and review the diagram. Run `openspec validate measure-agent-task-progress-and-outcomes --strict` and check IssueOps.

## 2. Public tasks and durable evidence (#878)

- [ ] 2.1 Extend the shared Rust task service. Verify plan-only, OpenSpec-only, GitHub-only, missing, conflicting, mirrored and nested inputs, visibility and two-worktree isolation with `cargo test --locked -p projectatlas-service --all-features --lib tasks::`. Document accepted source fields.
- [ ] 2.2 Store bounded task transitions in checkout-local SQLite. Test transactional failure, duplicate and reordered events, restart, migration, rollback, access loss and retention with `cargo test --locked -p projectatlas-db --all-features --lib`. Document recovery.
- [ ] 2.3 Connect explicit public host events to the shared CLI and Center projection. Compare both clients at one revision. Verify old clients, revocation, hidden panels, no private text, no duplicate reads or model calls, and no completion inferred from edits.
- [ ] 2.4 Compute completion and verification times, daily transitions and distinct counts in Rust. Test a four-minute completion, seven-minute verification, failed check, cancellation, reopening, time gaps and clock reversal. Compare CLI output with the source events.
- [ ] 2.5 Implement and document the model comparison rule. Test ten versus nine verified tasks, the 20% boundary, mixed attribution, unequal conditions, worse outcomes, missing coverage and ties. Verify both scoped advice and refusal with supporting rows.

## 3. Live interaction and visual quality (#878)

- [ ] 3.1 Reuse one foldable list in Agents & Tasks and beside Follow in Architecture. In two Playwright windows verify completion marks, reopening, folds, preserved camera, selection, focus, scroll and drafts. Assert no analytics requests or chart controls in Architecture.
- [ ] 3.2 Add Task Monitor inside Agents & Tasks. Verify open and completed counts, progress, time, models, tables, evidence and Back against the same CLI results. Preserve the all-agent overview and keep Code & Docs Graph and Architecture Monitor separate.
- [ ] 3.3 Review the installed interface with the Apple Design skill and V3. Inspect real desktop and narrow captures in light, dark and imported themes with dense and empty data. Test keyboard, screen reader, scaled text, reduced motion and focus. Resolve visual defects and update the user guide.

## 4. Integrated acceptance (#878)

- [ ] 4.1 Exercise real agents across all six host paths with #823 and #857. Record support and limitations for each. Check hook-free operation, reassignment, disconnect, resume, upgrades and scoped task evidence without exposing private data.
- [ ] 4.2 Run `openspec validate measure-agent-task-progress-and-outcomes --strict` and `cargo test --workspace --all-features --locked`. Reconcile GitHub, implementation, diagrams and installed results. Record outstanding limitations under #878 and verify the release checks under #493.
