# Following tasks and reviewing outcomes

## Context

[Architecture](../deliver-live-atlasarchitect-steering/design.md) shows components and relationships. Code & Docs Graph shows files, symbols and references. The [existing task service](../../../crates/projectatlas-service/src/tasks.rs) joins assignments to indexed OpenSpec items. Its [tracker](../../../crates/projectatlas-service/src/tasks/tracker.rs) compares an authorized GitHub checklist with local state. A [host report](../../../crates/projectatlas-cli/src/center/host.rs) can already name current and next work. None of those snapshots proves start time, model ownership or verification.

## Goals / Non-Goals

Preserve orientation while following an agent. Make team progress and model advice inspectable. Keep charts out of Architecture. Keep Architecture Monitor focused on findings. Reading or closing a task never authorizes a code change.

## Dependencies / Cross-Issue Impact

#859 owns Follow and the agent inspector. #823 supplies authorized host events. Architecture and Agents & Tasks share one task list. Its controls use the catalog from #880. #857 verifies the installed workflow before #493 can close.

## Decisions

### Two places for different questions

**Architecture → Tasks** answers “what is this agent doing here?” Use the existing selected-agent control to toggle a compact section of the inspector. Preserve the selected component, Outline, camera, Follow toggle, explanation and draft. Keep the active task in the collapsed control. Expanding Tasks shows only that assignment’s current, blocked, next and finished work. Show a short completed/total summary only for a known list. No monitor, comparison controls, analytics request or new badges on the diagram. Code & Docs Graph stays separate.

**Agents & Tasks** opens with the all-agent roster. Selecting one agent uses the same task list. **Task Monitor** is a distinct, opt-in destination within Agents & Tasks. Back restores the roster, selected assignment, filters, focus and scroll. A direct task link identifies the assignment and checkout. Opening Architecture from a task requires a verified component binding. An absent binding leaves the task readable.

Use native disclosures for actual parent tasks and checklist sections. Keep flat sources flat. Expand the active branch on first open only. A checkmark, concise state and restrained strike-through show completion in place. Keep completed items legible. Never move a row to the top, expand a collapsed group, steal focus or announce every heartbeat. Preserve folds by scoped identity. Report a source conflict or failed check beside the affected task, without cluttering unrelated rows.

### Who owns the data

See [Live tasks and Task Monitor](../../../docs/architecture-steering-center.md#live-tasks-and-task-monitor) for the shared projection and the two separate destinations.

Keep these responsibilities in the existing crates. The controller checks window, grant, checkout, assignment revision and source freshness. Rust owns identities, totals, timing, verification and comparisons. Views own disclosure, filtering, focus and presentation. Reuse scoped subscriptions. A closed panel stops its detail requests. Two tabs share eligible reads without sharing consent. Task updates must not rescan source, rebuild the graph or start agent reasoning.

- **Agent or host** can share a bounded public plan with stable item IDs, optional parent IDs, explicit state and a monotonic revision. Current and next reports from older clients still work. Do not compare titles to infer that a missing item finished. Preserve the distinction between an observation and a self-report.
- **OpenSpec** owns local marks in the assigned checkout. Resolve explicit task references before grouping by the authored headings. Never infer assignment from a number or title.
- **GitHub** owns issue state and its own visible task items. Require the existing window-specific consent. For an issue-only project, show supported visible Markdown checkboxes and explicitly identified sub-issues within that grant. Never follow links to fetch other issues implicitly. Ignore comments, examples and fenced code. Without stable item IDs show a current snapshot only. Do not persist private body text. Missing checkboxes leave the issue state usable.
- **Reconciliation** joins only exact mapped references. Show disagreement and source time. A mapped GitHub mirror cannot override a local checkbox. Use source-specific counts for ambiguous joins. A second agent sharing the same exact task contributes attribution, never another task. Scope identity by checkout, source and durable item ID. An assignment revision controls access and attribution, not global task identity. Reject cycles, duplicates, stale updates and references outside the grant.

### Durable timing and verification

Record minimal public transitions in the selected checkout’s SQLite store. Retain the source identity and revision, task and attempt identity, observed transition and time, authorized attribution and result references. Deduplicate deliveries inside the same short transaction. Refuse conflicting replay. Never store messages, credentials, raw issue bodies, private reasoning or private checkpoints. Read only currently authorized rows. Redact revoked details immediately, including drill-downs and aggregates. Enforce existing input and output limits, page long lists and expose partial coverage.

Track one attempt per explicit start or restart. A first observation of an already checked box contributes current state only. Explicit completion closes the interval. A failed test remains visible and the task is unverified until a fresh result confirms the same attempt, evidence and revision. Reopening restores open status, preserves previous results and needs a fresh start for another measured attempt. Assignments, cancellations, interruptions and handoffs cannot silently close work.

Show elapsed wall time from trusted start to completion and, separately, from that same start to successful verification. Include waiting time and label it. Never call it active model runtime. Use consistent clock provenance and ordered events. A missing endpoint, clock reversal, incompatible clocks or lost continuity yields unknown. Browser uptime, Git timestamps, first sight, silence and refresh times are invalid substitutes.

### Task Monitor

Use the existing theme, typography, spacing and chart interactions. Keep an understated summary of **Open** and **Completed** with scope, time range and last refresh. Use one primary graphic with a compact choice of **Progress**, **Time** or **Models**. Disclose the evidence table and recommendation details on request. Place direct labels where space permits. A marker or pattern must supplement color. Every point has a keyboard path to its underlying records and an equivalent table. Avoid rankings, decorative gauges and fabricated sample lines.

- **Progress** counts unique authorized leaf tasks in the current snapshot. Active and blocked are open. Canceled and unknown states are separate. Group containers never inflate totals. Plot opened, completed and reopened transitions by UTC day for 7 or 30 days. A reopened task moves back to open once. Keep day gaps distinct from measured zero. Distinguish current totals from period events.
- **Time** shows per-attempt elapsed time and verification delay, with incomplete intervals clearly labeled. An open task with a trusted start can show elapsed time so far. Filter by agent, worktree and period. Preserve a clear reset to all authorized agents.
- **Models** compares exact host-reported model identities, versions and effort settings. Show sample size, median time to verified completion, verified fraction, failed checks, cancellations, reopenings and exclusions. Mixed or unknown attribution stays visible separately. Never assign all the credit to the last model.

### When to suggest a model

Advice describes local evidence. It does not predict a universal winner. Compare only tasks with the same explicitly reported kind, difficulty, host conditions and verification policy, within one permitted scope and period. Compare by resolution date, excluding recent tasks until the follow-up window ends. Use distinct tasks with a single attributable attempt. Count failures and cancellations in the outcome denominator. Show unresolved, repeated, mixed and missing cases as exclusions. Compute the median over verified durations only and disclose that denominator too.

For RC2 require at least ten comparable resolved tasks and ten verified durations per model, the same seven-day observation window after resolution and complete coverage of the compared group. Suppress advice on unclassified work, unresolved or excluded attempts within the group, unequal exposure, missing clocks or identity, unknown coverage or stale access. Suggest a model only if its median is at least 20% lower than every alternative, its verification rate is no lower and its failed-check, cancellation and reopening rates are no higher. A tie, quality trade-off or nonpositive comparison time means abstain. Show the rule, supporting rows, period, limitations and the reason for abstention. These conservative product thresholds are not a statistical guarantee. Never route work automatically.

## Risks / Trade-offs

- A small sample may produce no advice. Show the missing evidence and useful descriptive counts anyway.
- A disconnected reader can mistake history for live work. Keep historical labels while authorized, clear protected details on revocation and reconfirm on resume. A missing host capability stays unknown.
- Dense plans can hide the diagram. At desktop width use the existing inspector. At narrow widths use a dismissible compact sheet that leaves the task and diagram context available. Closing it returns focus to the trigger. Keep the live list separate from the analytics destination.

## Migration Plan

Use the database-owned migration and preserve authored state. Begin history only with supported events. Do not backfill dates or models from existing checkmarks. Bound retained comparison history to the displayed 30-day window plus seven days for follow-up. Preserve live state and unresolved attempts under an explicit checkout-local size limit. If history must be evicted early, mark the affected range incomplete. Test transactional failure, exact retry, interrupted upgrade, compatible rollback and older-reader refusal before admission.

## Installed acceptance

Use the [task checklist](tasks.md) and [observable scenarios](specs/agent-task-outcomes/spec.md) on the candidate used by #857. Record each real host’s supported signals separately. Compare the same snapshot with the CLI. Require an effective live path with and without hooks. Use synthetic data for repeatable timing and threshold cases, then real agent runs to verify integration. Do not fabricate missing work history to force a recommendation.

Review the running UI with the Apple Design skill and V3 reference at 1440 × 900 and 420 × 800. Inspect light, dark and imported Tokyo Night themes, increased text size, keyboard and screen reader behavior, reduced motion, focus order and contrast. Test empty, sparse, dense, partial, offline, resumed and denied states. Reject clipped text, overlapping targets, unexplained gaps and charts appearing in Architecture. Capture the integrated build with Playwright, inspect it directly and keep private project contents out of public evidence.

## Open Questions

None.
