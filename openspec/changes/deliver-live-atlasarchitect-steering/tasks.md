## 1. Contract planning (#859)

- [x] 1.1 Specify atlasarchitect-workspace behavior, failure controls, dependencies and non-goals for #859.

## 2. Implementation and verification (#859)

- [x] 2.1 Extend the owning OpenSpec changes before coding. Link proposal, design, spec deltas and `tasks.md` to #797, #823 and #857. Map each acceptance row to an owner, test command and evidence. Run strict validation.
- [x] 2.2 Before wider UI work, pass #860’s Rust reuse, review and token tests. Prove Orders selection → CLI control → confirmed highlight with MCP off, then embedded via #823. Test headless reads.
- [x] 2.3 Build the versioned hierarchy, persistence, history and recovery. Test rename, deletion, restart and conflicting revisions.
- [x] 2.4 Connect live agents, Memory Atlas, GitHub and OpenSpec across worktrees. Test deduplication, private memory and stale activity.
- [ ] 2.5 Deliver architecture views, all graph modes, 3D, presets, timeline and analytics. Verify semantic zoom, Follow, accessible alternatives and #857 budgets.
- [x] 2.6 Implement and verify Explain, steering, opportunities, reviewed Apply and restart recovery. Test a late reply, denied action and duplicate delivery.
- [ ] 2.7 Complete desktop and embedded hosts, themes, token reports and installed acceptance through #857. Record the revision, limitations and independent review under #493.
- [ ] 2.8 Run `openspec validate deliver-live-atlasarchitect-steering --strict` and `cargo test --workspace --all-features --locked`. Record focused reproduction, installed results and limitations under #859.
- [ ] 2.9 Review the final implementation against the architecture diagrams, update the diagrams or implementation until they agree, or reconfirm the reasoned N/A.

Use the [acceptance cases and commands](design.md#acceptance-criteria) with [#797 CLI tasks](../migrate-local-atlas-workflows-to-cli/tasks.md), [#823 host tasks](../connect-atlasarchitect-to-desktop-and-embedded-hosts/tasks.md) and [#857 installed checks](../verify-installed-rc2-architecture-workflows/tasks.md).

## Diagram and activity verification

Use the [diagram picker, toolbar focus, narrow outline, camera and collapsed focus cases](design.md#acceptance-criteria) with tasks 2.4 and 2.5. Run the workspace, reviews, camera and density checks against the same executable. For 2.7 compare the savings chart, table and inspector with the Rust report in both a single checkout and a registered worktree. Also test the rate scale with three controlled daily values. For a baseline of 100 tokens and costs of 0, 100 and 450, require 100%, 0% and −350% in the chart and table. The first point belongs at the top and the second on the zero line. Keep all three visible.

## Explain and steering verification

For **2.6**, run the [two-window review](../../../docs/design/architecture-steering/check_reviews.cjs) and [inbox checks](../../../docs/design/architecture-steering/check_workspace.cjs) against the same executable. Leave a question unanswered across a save. Confirm a newer request can be claimed, then reject a substituted source, a duplicate with different content and a reply after cancellation. Check keyboard, touch and pointer access while the inspector is hidden. Ask a separate CLI agent to answer on a real checkout and compare its citations with the saved source. For **2.7**, repeat with each installed host. A chat answer is separate from permission to apply a change.

For **2.6**, compare Learn with `atlas architecture monitor --status observed` in the same checkout. Check a current observation, a superseded assessment and a changed source. In the two-window review, return from Discuss to the open observation and teaching example, then confirm the previous filters. Verify that only explicit findings affect the trend.

For **2.6**, run `cargo test --locked -p projectatlas-db --all-features --lib -- steering_ hydration_rebinds`. Check a failed upgrade and retry, lost responses, a canceled request, competing windows and a second checkout. Run the [installed Apply walkthrough](../../../docs/design/architecture-steering/check_apply.cjs) across a Center restart. Refuse an in-flight preview during a refresh. Check the announcement, paused controls and retained draft and key. Confirm the same model permits one explicit retry. Change the saved source and require a new review before sending. Drop the browser’s revoke message after a decision. Confirm that verification uses the newly shared window even when the previous grant is listed first. Check each expected refusal by HTTP status. After an early verification is refused, require a fresh browser read confirming the same shared model before the verifier submits once. Verify the effect in the checkout, the outcome in both windows and the final Monitor count before closing the task.

## Architecture Monitor verification

Use the [Monitor design](design.md#4-architecture-monitor) and [acceptance scenarios](specs/atlasarchitect-workspace/spec.md#scenario-opportunities-in-architecture-monitor) with the existing tasks.

- **2.3** checks scoped SQLite history, replay, gaps, access changes and deduplication after restart.
- **2.5** checks agent-designed views, the step line, topic bars and accessible table against the same Rust results. In [the browser check](../../../docs/design/architecture-steering/check_reviews.cjs), use the keyboard to select a topic and revision on the charts and in the two tables. Compare the selected controls, focus and announced counts. Repeat with a screen reader and check that routine updates stay quiet.
- **2.6** checks Opportunities, candidate review, live updates and verified fixes. Run [the graph check](../../../docs/design/architecture-steering/check_graph.cjs) for an unused helper, a caller, an export and dynamic registration. Verify that a save expires the result and leaves assessed counts unchanged. Change intent without changing imports. Test a burst of saves without a model call.
- **2.7** repeats the workflow on the [installed candidate](../verify-installed-rc2-architecture-workflows/tasks.md) in two windows, at narrow and desktop widths and in light and dark themes.
