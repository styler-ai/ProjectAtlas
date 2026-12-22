# Verify RC2 Center features, fixes and regressions in the installed ProjectAtlas release

## Goals / Non-Goals

RC2 acceptance SHALL require independently reproducible evidence from installed candidates for each architecture workflow and regression.

No release authorization, live conversation scraping, or changes to stable customer projects as test fixtures.

## Decisions

Keep predecessor reproduction distinct from final candidate proof. A mock host cannot validate a real host permission. Associate results with behavior-relevant inputs and invalidate affected proof when those inputs change. Report an unavailable required host as blocked.

Implementers may adapt internal boundaries, command spelling and test harnesses to repository evidence. Record the reason and verify equivalent behavior. Escalate changes to authority, privacy, user-visible scope or acceptance criteria for review.

## Risks / Trade-offs

A stale in-process server can make a plugin upgrade look successful while testing the predecessor. Check both process identities. A small temporary checkout can hide ignored-tree traversal. Retain the populated checkout as an acceptance workload.

## Migration Plan

Keep the predecessor immutable. Install into isolated prefixes, run the matrix on the candidate and restore fixtures after each case. Report failures through IssueOps.

## Dependencies / Cross-issue Impact

Both existing behavior and all #859 features block RC2 acceptance. Include #850 and #855 in the graph and diagram regression matrix. Preserve frozen RC1, native milestone membership, stable Latest and existing publication authority. Compare installed RC2 artifacts before publication and repeat against released assets under #493 when authorized.

Issue #857 supplies evidence to #493.

## Open Questions

None.

## Implementation and verification detail

Verify both the regression fixes below and the full #859 Center scope on the same installed v0.6.0-rc2 candidate. #859 owns implementation and functional requirements. This issue owns integrated verification. #493 owns release acceptance.

1. Verify fixes for installed upgrades with a running process (#846) and strict lint enforcement (#858). Run all strict/report combinations on the installed CLI. Exercise the retiring MCP handler before removal as described below.
2. Verify usable live views on populated checkouts (#847, #848). Compare one and two hosts with ignored sibling trees and browser output outside the checkout. Verify recovery after a large edit (#852).
3. Verify repaired default relation navigation (#849), the file summary diagram targets (#854) and inspector scroll retention (#853). Check source selection against the actual handler. Reproduce the intermittent old source dialog after a Follow move before treating it as a defect.
4. Verify stability of the active participant fixture (#845) before repeating platform acceptance. Preserve the stopped-participant expiry control.
5. Execute every [#859 acceptance scenario](https://github.com/styler-ai/ProjectAtlas/issues/859#acceptance-criteria) on installed builds, including desktop integration and the extended graph workloads. Link results to the exact candidate, platform, worktree, host and OpenSpec task. Return defects to their owners.

### Capabilities

Installed CLI, Codex plugin, host integrations, MCP, upgrades, Memory Atlas, desktop launch, architecture navigation, graph, history, agent steering, issue tracking, themes and token reports.

### Architecture Diagrams

Use [the implementation diagrams in #859](https://github.com/styler-ai/ProjectAtlas/issues/859#architecture-diagrams) to trace each test across the view, Rust controllers and services, SQLite and host boundaries. Owning changes reconcile their diagrams before acceptance.

### Affected surface

Use the exact candidate binary and installed plugin adapter against the project repository, a second independent consumer and isolated destructive-test fixtures. Keep repository test code separate from the product being measured.

### Agent workflow

Verify plugin inventory, archive digest, forwarder, startup hook, fresh CLI and restricted Center MCP identities and existing-session behavior. Compare fresh and populated databases. Recover a scoped checkpoint, reject a stale revision, publish a minimal handoff and check that private progress stays private.

### Acceptance criteria

- Record startup to Current, CPU, refresh counters, marker and recovery times for the primary and linked checkouts. Preserve typed stale and unsupported states.
- Follow a cooperating worker across files and declarations during an edit. Verify all five diagrams, source and specification links, graph paging, direction receipt and acknowledgment, token scope, inactive expiry and checkout isolation through Playwright MCP and automated checks.
- Reconcile the installed CLI and MCP inventories with executed cases, positive workflows, negative controls and exclusions. Compare Linux, Windows and both macOS architectures on the same candidate. Verify upgrades from stable and RC1 without discarding authored state.
- Run #859 end to end using real parent and child sessions in shared and separate worktrees. Compare UI and CLI, plus exposed Center MCP operations, at matching permissions, revision and scope. Verify published and private state after restart, handoff, withdrawal and reassignment.
- Verify [#880](../localize-center-interface/design.md) in the installed local, standalone and embedded views. Check automatic selection, overrides, offline upgrade and denied storage. Switch between English and German during live work without losing context or repeating actions. Inspect the results on desktop and at 420 px with large text, keyboard, screen reader and light, dark and imported themes.

- Verify #878 in the installed candidate. Follow an agent in **Architecture** with Tasks open while another window shows **Agents & Tasks**. Check folding, completion, reopening, highlight, focus and reading position. Repeat with a shared plan only, GitHub only, OpenSpec only and conflicting mirrors. Compare Task Monitor counts, time, verification and model evidence with the CLI. Require both a supported recommendation and a justified refusal. Check missing clocks, mixed models, failed checks, restarts and grant loss. Inspect light, dark and imported themes at desktop and narrow widths against V3 and the Apple Design skill. Keep the diagram clear and Code & Docs Graph separate. See [the task outcomes contract](../measure-agent-task-progress-and-outcomes/design.md).
- Keep one GitHub checklist mirror open while completing a local OpenSpec task in only one worktree. Fail its test. Confirm deduplication, separate assignment and project counts, the failed check, no false resolution and no write-back. Repeat offline and reconnect.
- Interrupt steering before dispatch, after dispatch and after host execution. Replay identical and conflicting IDs across restart and reassignment. Verify at most one effect, durable receipt and outcome distinctions, explicit uncertainty, fresh authorization and no retained session secrets.

#### Shared Rust behavior and freshness tests

Use #860’s ownership table and event timings. Run the existing budgets unchanged. Capture monotonic event, publication and render times separately from agent response time. Test against the same installed candidate and retain versioned, sanitized evidence.

- **DRY review.** For each shared rule trace the CLI, TUI, Center, hook and exposed MCP callers to the owning Rust operation. Record which old implementations were removed. Fail on duplicated domain logic behind separate adapters, even when the displayed values match. Record and justify genuinely different semantics.
- **Causality.** Count index work, projection rebuilds, history writes, usage syncs, review requests and model calls per checkout. Compare one and two tabs, simultaneous hosts and concurrent CLI reads. Exercise idle, heartbeat, token-only, selection-only, ordinary save, burst, contract edit, rename, delete, branch switch, resume, lost notification and cancellation. An unrelated change must not invalidate an assessment. A dropped or ambiguous event must trigger safe reconciliation.
- **Opportunity lifecycle.** Test Orders → Payments across an API with no source import. Inspect current source with review pending and no agent. Run a real scoped review with hooks on and off. Verify deduplication, a late reply, failed checks, reassignment, explicit exception, corrected evidence, reopening and restart. Repaint, polling and save bursts must not launch agent reasoning.
- **Accounting.** Record eligible usage in a sibling. Before running any CLI report or opening the TUI, verify the visible repository chart advances automatically. Then compare exact scope, origin versions, period, estimator and signed amounts across clients. Check day rollover, duplicate consumers, missing and retired origins, resume and no self-generated savings. Test #860’s five-second target separately from UI redraw.
- **Task isolation.** Change only a published checkpoint, local OpenSpec task or GitHub state. Verify the correct component updates without a graph rebuild. Simulate offline, rate limited and revoked access. Display historical values and last successful revision where still authorized. Prevent information leaks and write-back.

#### Theme acceptance matrix

| Test | Required observation |
| --- | --- |
| Upload and preview | Import a customized **Tokyo Night Sky** fixture from a local text file, JSON, drop and paste. Include a fresh desktop export. Change the accent and code font so a preset cannot pass. Preview on the current view. Cancel restores the prior selection, theme and camera. |
| Apply and choose | Apply under its saved name. Verify the main Appearance selector shows it as active alongside Classic, Midnight, Daylight and other saved themes. Switch away and back with pointer and keyboard, restart, reopen a second project and select it again without importing. No extra permanent panel. |
| Visual correctness | Compare supported imported values with rendered colors and font metrics. Inspect the rail, toolbar, background, node fills, arrows, labels, menus, inspector, source, diff, charts and 2D/3D graphs. Test selected, followed, warning, focus, hover and disabled states. Verify legibility, no clipped labels and distinct non-color cues. Document any contrast or unsupported-font adjustments. |
| Host coverage | Compare standalone, desktop browser, narrow embedded and fullscreen where supported. Explicit custom choice survives host appearance changes. Verify host restrictions are explained and a local paste path remains available. Check settings survive remount where storage is supported. |
| Manage and recover | Save two imports, resolve a name collision, duplicate, rename, export, reimport on another platform and compare supported values with desktop. Delete one without altering the other or built-ins. Test malformed, oversized, unsupported and unsafe input. Verify no file contents reach a host tool, model, remote server or repository. |

### Performance budgets

Keep the [RC1 fixture](https://github.com/styler-ai/ProjectAtlas/blob/v0.6.0-rc1/docs/design/architecture-steering/browser-fixture.json) and [measurement procedure](https://github.com/styler-ai/ProjectAtlas/blob/v0.6.0-rc1/docs/design/architecture-steering/performance.md) intact. Run the existing workload against RC2 with all original gates, including the 50-node, 100-edge, two-hop limits, 128 MiB extra tab heap and 1 MiB extra database allowance. Do not silently relax the baseline.

Measure these additional RC2 workloads separately on the same fixtures, with a large connected project, concurrent writers, one and two hosts, ignored sibling trees, idle and loaded runs. The following are initial acceptance targets, subject to measured review before candidate freeze. Record exact workload, hardware, sample counts, raw results and any approved revisions. Missing measurements or unexplained overruns block acceptance.

| Profile | Workload and pass criteria |
| --- | --- |
| Global network | Rust aggregates the full authorized scope into bounded pages. Mark partial coverage. On the large fixture, first usable summary p95 ≤ 3 s. Measure time to complete indexing and ranking separately. Verify results against known graph metrics. No whole-project transfer to the UI. |
| Focus | Exercise depths 1–4 with cycles and 201-way fan-out. Each read stays within two hops, 50 nodes, 100 edges and 256 KiB. Bound each user step to four sequential pages before explicit continuation. Keep the anchor visible, show truncation and cancel superseded work within 250 ms. Reject mixed revisions. |
| History | Repeatedly save, reindex, restart, diverge and prune. Compare against independently captured revisions. Large-fixture replay p95 ≤ 3 s. Measure retained bytes, WAL and writer impact separately. Enforce the configured retention ceiling after compaction and preserve a reconstructible base or mark a gap. |
| 3D | On a declared hardware and viewport matrix, orbit, pick, zoom and reset the same scoped data as 2D. Target p95 frame time ≤ 33 ms during interaction on supported hardware. Measure GPU, JS heap and native memory independently. Pause hidden views. Verify capability loss preserves selection in 2D. A fallback alone cannot pass 3D. |

Track p95 save-to-visible and task-to-highlight times separately. Keep the existing writer overhead, idle CPU and cancellation limits during extended runs. Record peak and settled memory, database growth and GPU use per profile. Before candidate freeze, set and review numeric storage and memory ceilings for each additional workload against measured hardware results. Verify repeated switching releases resources.
