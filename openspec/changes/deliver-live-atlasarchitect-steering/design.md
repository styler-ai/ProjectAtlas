# Follow and steer coding agents in a live Architecture view

## Goals / Non-Goals

AtlasArchitect SHALL support evidence-backed architectural navigation, agent collaboration and reviewed steering using the V3 interaction model.

No parallel index, second ChatGPT renderer, private conversation scraping, unattended refactoring on detection, blanket adoption of design patterns, public hosting of local evidence or mutation of the frozen RC1 release. This issue grants no automatic commit, push or release authority. No Theia dependency, Codex fork, separate agent runtime or replacement for the host conversation in this release.

## Decisions

Keep the architecture hierarchy, observed graph, agent focus and reader selection distinct. Use stable IDs across navigation, filters and revisions. Deliver the shared Rust path in #860 before expanding the UI. Retain the host conversation for discussion. Use V3 for interaction and the written cases below for full RC2 scope.

Implementers may adapt internal boundaries, command spelling and test harnesses to repository evidence. Record the reason and verify equivalent behavior. Escalate changes to authority, privacy, user-visible scope or acceptance criteria for review.

## Risks / Trade-offs

| Likely failure | Mitigation |
| --- | --- |
| Misleading architecture | Independently verify boundaries, groups, directions and call paths. Show gaps and conflicts. |
| Live updates disrupt work | Coalesce updates, reuse observations, limit detail, cancel superseded reads and preserve camera and inspector. |
| Self-validation | Require reasons, evidence and behavioral checks. Preserve reviewed intent. |
| Misdirected request | Recheck project, checkout, assignment and revision at delivery. Retain failed drafts. |
| Unsafe or illegible theme | Validate local data, enforce accessible fallbacks and offer Classic reset. |
| Inference becomes history | Distinguish evidence, decisions and interpretation. Require review to change intent. |
| Clutter | Group counts, reveal detail on demand and reserve strong highlighting for Follow. |
| Broken shortcut | Test installed cold launch, rebinding and expiry per platform. Preserve browser fallback. |

## Migration Plan

Start from a populated RC1 copy. Prove #860 with #797 and #823 first, then migrate versioned projections and preferences. Test restart, incompatible state, downgrade and rollback without discarding reviewed intent.

## Dependencies / Cross-issue Impact

**All of #859 is required for v0.6.0-rc2.** #797 owns CLI migration, #823 local desktop and embedded ChatGPT, #857 installed proof and #493 release acceptance. See #466 for browsing, #464 for communities and #751 for traceability. #357 remains separate.

Issue #859 supplies evidence to #493 through #857.

## Open Questions

None.

## Implementation and verification detail

**RC2 UI/UX reference · [AtlasArchitect V3 — interactive mockup (ZIP)](https://github.com/user-attachments/files/36617159/AtlasArchitect-v3.zip)**

#### 1. Start in Architecture

Open Architecture at the highest useful level. Keep #767’s slim rail, checkout, freshness, canvas and separate Agents & Tasks view. Open **Architecture Monitor** from Architecture and Graph.

V3 illustrates interaction. Its example projects, findings and charts supply no product data. The agent chooses meaningful views, groups responsibilities and explains relationships using code, contracts, documented intent and tests. Rust checks the cited evidence and lays out the proposed model. Imports alone cannot tell whether two services share a business rule or why they validate it independently. With no agent, keep the last confirmed model labeled with its age and pending work. On first use show available evidence and how to request a proposal.

**V3 interaction rules.** Give the diagram most of the window. One count per active component opens a compact roster. Keep findings on demand. Distinguish selection and Follow by shape, label and color. Avoid repeated rosters and animation. Use V3’s searchable Outline, breadcrumb, compact selection summary and optional inspector. The local outline follows the active diagram. Use containment only for the component hierarchy. Other views list their own objects in diagram order. A layer with only one isolated child shows its source path and evidence status without opening a file or expanding Details. Opening details must keep the selected object in view and preserve the relative positions of its neighbors.

Use the same hierarchy in every view. Show the selected project once, keep the main content in focus and offer details where they are needed. Start with Architecture, Agents & Tasks, Code & Docs Graph, Architecture Monitor or savings for the chosen view. Avoid empty inspector panels, double headings and repeated toolbars. Keep warnings visible, with revision identifiers and diagnostic evidence available on demand. Check keyboard navigation, focus and narrow windows on real projects with and without active agents.

**Center logo.** Use Ani from the [ProjectAtlas README artwork](../../../docs/assets/projectatlas-mascot.png) beside AtlasArchitect in the V3 header. Frame her hat and face at about 32 pixels. Keep the written name accessible and the image decorative. Use a small packaged asset that works offline in both renderers. Keep the original black background, ink and warm off-white fills across themes. Adjust contrast outside the artwork without tinting or inverting it. Collapse the mark before it displaces controls. Keep the canvas and activity indicators reserved for project information.

**Names.** Derive the project selector from the active checkout and its authorized worktrees. Prefer the verified project name or a safe root label. Reuse the selector label in notices, agent rows, source details, questions, approvals and handoffs. Keep routing keys independent of display names. Use compact navigation text when space is limited. The accessible name always includes the visible text. Omit an unknown project type. Use the same source of scope as the view, including after switches. Use the project’s vocabulary for each responsibility. Reuse its name in the outline, breadcrumbs, cards, Monitor and agent context. Qualify duplicates by their parent path. On a card show the role, name, child count when useful and active agents. Put file paths and exact symbol names in the evidence. Label a relationship with a concrete action, message or endpoint. Use the available card width for labels between rows and above a row. Leave arrowheads clear between adjacent cards. Preserve the full text in the accessible name and inspector. Preserve meaningful technical names at the implementation level.

Show evidence-backed mappings as soon as the agent publishes them. Readers can correct the agent in their existing conversation. Keep provenance, review state and source links in the inspector. Use a single freshness notice for affected evidence. No routine approval queue or repeated “Pending review” labels. A mapping awaiting assessment contributes nothing to finding totals. Ask for a decision when a correction conflicts with reviewed intent. Preserve the existing approval for actions that change code.

Use **semantic zoom**. Open one meaningful layer per step, skipping empty groups at any depth. Show internal links inside their branch. Label connected parents and neighbors as context. Keep their evidence available. Only direct children can open deeper layers. Start a single app at its own boundary. Show verified API, message or contract links across apps even without imports. Mark external or unknown internals explicitly.

| Level | Visible information | What opening it reveals |
| --- | --- | --- |
| Enterprise or monorepo | Storefront → Orders → Payments, shared identity, external systems and critical data flows | The selected app’s major responsibilities and connections |
| Application | Orders API, Checkout, Inventory, persistence and their contracts | What one component owns, its interfaces and collaborators |
| Component or nested responsibility | Payment adapter, validation, storage, decisions and relevant design patterns | Its immediate parts and the contracts they use |
| Implementation detail | Language-native modules, symbols, tests and linked specifications | The selected item’s responsibility, relationships and evidence. Open source explicitly for the declaration, revision and lines |

- Open a populated application without a prepared catalog or a filename. Start from entry points, package boundaries, reviewed purposes, decisions, indexed relations and existing diagrams. Show partial coverage and unknown groups honestly. Empty or unavailable indexes need a specific recovery action. A stale catalog must never masquerade as an absent one.
- Click selects and shows purpose, **Open** and **Explain**. Details open on demand. Right-click, keyboard or **•••** offers relevant graph, source, pin and review actions. Double-click, **Open** (›), Enter or a deliberate wheel step toward a component opens that component’s next layer. Reverse over a component to go up one level and reselect the child. Keep the empty canvas stable on wheel input. Accumulate trackpad deltas and require a new gesture before crossing another level. Drag the background to pan. Offer Fit, +/−, arrow keys, searchable breadcrumbs and Back. Preserve browser zoom shortcuts.
- A leaf stays in Architecture with its neighbors and evidence. **Open source** and **View contract** are explicit actions. Flow, Sequence, Types/UML and Platform are alternate views at the same scope. Never switch views just because a level has no children. For example, Rust may expose a module, struct, trait implementation, function or test. Only show a class when the source has one.
- Show the available diagram types directly above the canvas. Use compact buttons when they fit and a labeled **Diagram type** dropdown for narrow windows and long lists. Include the proposed component diagram alongside repository diagrams. Keep a distinct title for repeated types. State the actual scope of a diagram before interpreting it. Never fabricate a missing view from a project name or a mockup.
- While the model is absent, offer up to four code and four documentation starting points from the same verified snapshot. Rank common entry and decision terms with the existing file search. Fill gaps from the classification index, keep sampled connection limits visible and show approved purposes only. This is navigation evidence. A copied request contains no source text or local paths. The user chooses where to send it. An invalid repository catalog remains visible as a warning when proposals are available.
- Size the diagram from the available pane. Fit by default while labels remain readable. At 420 px, group diagram controls below the title and keep the first pair of siblings visible in a layered flow. Wide diagrams still support pan and Fit. Preserve the entry point or selected target when the diagram needs panning. An explicit **Fit** can show the full extent. Respect manual zoom and return to automatic sizing on Fit. A browser adjustment after resize does not pause Follow.
- Keep the selected object, nearby context, filters, inspector scroll and camera when switching views or returning. When an item disappears, keep the parent visible and explain what changed. Maintain readable labels on narrow screens by reducing detail before shrinking text. Support keyboard navigation, visible focus, reduced motion, non-color cues and a linear list.
- **Example from #767.** Open Memory store → checkpoint write → compare revision. Trace success to the saved checkpoint and a stale revision to conflict handling. Switch to UML for the same storage responsibility, then open its implementation and tests. Sequence shows ordered messages. Platform separates declared deployment resources from confirmed runtime observations. Only transfer focus across verified matches.

##### Live outline

- Start with the root and its children. The arrow toggles one branch. Select a name to locate it on the canvas. Open a component to reveal its ancestors. Retain distinct descendant activity and finding counts when collapsed.
- Keep **Outline** for navigation. Show collapsible pins only when used. Put the roster in **Agents & Tasks**. Search the authorized hierarchy by name or path, including closed branches. Show qualified paths for repeated names, page or virtualize large sibling sets, and provide **Active branches**, **Reveal selection** and **Collapse**. Preserve pinned identities across a verified rename. Do not silently rebind a missing pin by name.
- Use the same versioned hierarchy for the canvas and tree. Apply incremental changes to affected branches and ancestor counts. Keep expansion, selection, reading position and manual layout stable. Never expand branches because an agent moved while Follow is off.
- Put the basis for an inferred responsibility and its evidence in details. Retain the last confirmed state while indexing. If a sequence gap or revision conflict prevents a safe update, reconcile the affected scope before applying more changes. When an object disappears, show the nearest surviving parent and the reason.

#### 2. Track live work even at the highest level

Follow an Orders subagent into a payment adapter or test. Moving a reviewer between apps updates both counts automatically.

- Default to **All agents** in the authorized project. Show the lead, subtasks and reviewers together across worktrees. Group by assignment hierarchy or worktree. Filter by worktree, individual agent or agent including subtasks. Make the active filter visible and provide a one-action reset.
- Count distinct agents and findings per group. Deduplicate shared descendants. Show cross-app work at relevant boundaries. The card count opens the agent roster with names, parent assignment, worktree, current and open tasks, issue, last confirmation and a readable published checkpoint. Put improvements in Monitor and details with evidence, impact and a suggested change. Keep cards clear.
- The combined view overlays activity only where a stable identity matches. Identify the worktree on each activity record. A divergent or unmapped target belongs in a labeled worktree-specific group until resolved. Never merge architecture, evidence or proposed edits from different revisions by display name.
- Distinguish assignment, agent-reported focus, observed file change and review target with separate labels and shapes. A file watcher cannot identify the author. Show unassigned, unmapped, stale, idle and disconnected states accurately. Never carry a marker to a same-named symbol in another checkout.
- **Tracking is always live while visible. Follow agent only controls the camera.** With Follow off, refresh badges and edges in place. With Follow on, move to the latest verified focus. Manual exploration pauses Follow. Reconfirm after a hidden tab resumes. A visible second window must keep updating while the editor has focus.
- Highlight the exact followed target on the canvas and outline with a persistent ring, activity label and matching agent marker. Show the nearest verified ancestor at coarser levels. Keep the reader’s selection, pinned explanation and draft visually and logically separate. **Show location** is a one-time jump. **Stop following** offers a return to the previous view. If focus expires, stop moving and show when it was last confirmed.
- Preserve the last confirmed picture as historical during reconciliation. State the reason, last successful update and recovery action. Avoid repeated heavy reads. Explain host loss or session expiry and allow safe reconnection without losing the reader’s place. Never silently extend access.

##### Tasks and Memory

For #878, keep the same live list in Agents & Tasks and beside Follow in Architecture. The latter is a disclosure for the selected agent only. Task Monitor is a separate destination inside Agents & Tasks. Keep charts and comparisons out of Architecture. Code & Docs Graph and Architecture Monitor keep their own purposes. See [the task outcomes contract](../measure-agent-task-progress-and-outcomes/design.md).

Open **Tasks & Memory** from Agents or a component badge for any lead or subagent. Show assignment, worktree, branch and issues. Label **Done, Active, Blocked and Next** with owner, evidence, latest check and blocker. Preserve the authored order, folds and reading position as tasks change state. Distinguish inherited and shared work. Link tasks and components both ways.

- **Tasks** · OpenSpec `openspec/changes/<change>/tasks.md` in the assigned checkout owns checklist state. GitHub owns issue status. Link both directly. Deduplicate mirrored items by explicit repository, issue, worktree, change and task mapping. Show assigned and overall completed/total separately. Never infer ownership from text or a checked box.
- **Memory** · Memory Atlas owns assignments and checkpoints. Show authorized published handoffs, decisions, rationale, findings and next steps beside tasks. Link project `memory-bank/` guidance separately. Recheck access and revision after compaction, restart or reassignment. Mark disconnected handoffs historical. Honor withdrawal and expiry.
- Host events own live activity, indexed source establishes implementation, and recorded checks establish verification. Refresh on edits and events. Poll authorized GitHub issues on a bounded schedule and on demand. Surface source, time, disagreement and offline/stale states. Never infer a pass from completion or write back automatically. If model verification rejects a manual refresh before queueing, retry once within the same visible grant. Never retry a denial or unconfirmed delivery. Keep a failed manual request visible beside the last checked time.
- A host or recipient can include the branch, a blocker and the latest named pass or failure in its bounded activity report. Show who reported them. Keep them out of assignment identity, private checkpoints and verified results. When the report expires, remove its live marker and label any remaining evidence as historical. Stop checking a collapsed handoff and confirm again before revealing its text.

##### Explain the architecture

1. On hover or keyboard focus, show the selected responsibility or interaction and one short reason it matters, using current saved evidence only. Offer the same preview on tap. Let readers dismiss it with Escape, move into it and read at their own pace. Place it clear of connected cards and links whenever space allows. Hover, focus and selection never contact an agent. Offer **Explain** at every level through a visible action, right-click and keyboard menu.
2. Show target, host, agent and worktree. Allow recipient changes and host follow-ups. Keep the diagram visible beside the inspector. Offline, show evidence and a scoped queued or copyable question. Never simulate a reply.
3. The agent inspects the scoped model, decisions, contracts, implementation, tests and history through Atlas. Explain responsibilities, interactions, rationale, patterns, alternatives and trade-offs with linked evidence. Match detail to the selected level.
4. Separate **observations**, **documented intent**, **interpretation** and **unknowns**. Show conflicts. Two callers establish an Identity dependency. Immediate revocation as the motive remains hypothetical without evidence.
5. Bind answers to object, worktree and revision. Late Orders replies cannot replace Payments. Show pending, unavailable, failed, canceled and stale states with retry or refresh. Allow revisiting and correcting answers. Publishing rationale requires separate approval.

#### 3. Correct the Code & Docs Graph

Architecture explains intent. Graph shows actual relationships. Expose disagreements.

| RC2 view | Behavior on the shared graph |
| --- | --- |
| **Network** (default) | Global 2D network with TUI-style clusters, labeled hubs, muted bridges and contextual search. Size by connectivity. Filter or isolate groups, include disconnected nodes and show a legend. |
| **Dependencies** | Show directed, typed edges. Filter by inbound, outbound, relationship and Code, Docs or Both. |
| **Focus** | Double-click a file, declaration or document. Keep it centered, adjust depth from 1–4 hops and explore backlinks and communities. Back restores the global camera. |
| **List** | Filter the displayed sample by path, symbol or relation. Sort by source, target or relation, page locally and inspect exact source. A graph continuation stays separate. |

Frame the selected node and a connected result together before the first paint. For distinct one-hop neighbors with a shared relation, show the type and resolved count once. Preserve each reference, unresolved status and individual evidence control. Read only the selected page.

Switch views without losing selection, filters, Follow or navigation history. The graph reuses the visible roster and exact assignment session. File reports match the complete indexed path in this checkout. Symbol reports need a unique verified catalog declaration before marking that declaration or its containing file. On a missing match, preserve the current view and pause camera motion. Group filters never expand to find an agent. Offer **Arrows** (Auto, Always, Off). Auto reveals direction on hover, keyboard focus or selection in Network and Focus and shows all directed edges in Dependencies. Keep direction in evidence.

**Required in RC2** · Offer interactive 3D with orbit, picking, zoom, reset and equivalent 2D fallback. Save named presets for filters, layout, arrows and styling across restarts. Let users size or color nodes by cluster, degree centrality or PageRank as appropriate. Show metric scope and coverage. Flag unresolved links, orphans and dead ends only with supporting evidence.

**Presets** · Save up to 32 named views in the same revision-checked local preferences as themes. Store the content filter, arrows, list choice, and either the network camera mode, sizing metric and disconnected filter or the local layout, direction, relationship and depth. Do not retain repository paths, a group identity, search text, sessions or cursors. Restore a local preset against an explicit current anchor.

**Architecture timeline** · Scrub or play retained worktree revisions. Compare added, changed and removed components and links with their decisions. Use the agent recorded on the event or the architect or verifier role that authorized it. Exclude assignment data. Resolve the previous name and parent or directed endpoints in the same historical read. Show the prior decision only if it followed the superseded proposal. Show gaps. Play the current page in chronological order, waiting for each recorded model. Stop on a gap, lost confirmation, a manual selection or the end of the page. Keep history read-only, hide live activity and restore position on return to Live.

Support continuous wheel zoom, drag to pan, Fit, keyboard focus and click to select. Hover highlights neighbors and dims unrelated paths. Reveal labels progressively. Match keyboard and right-click actions. Follow [diagram notation](https://github.com/styler-ai/ProjectAtlas/issues/859#diagram-notation).

Use the [early network study](https://github.com/styler-ai/ProjectAtlas/blob/v0.6.0-rc1/docs/design/architecture-steering/code-graph.png), [Obsidian Graph view](https://obsidian.md/help/plugins/graph), [Advanced Graph View](https://community.obsidian.md/plugins/graph-insight) and [Rust Atlas Map](https://github.com/styler-ai/ProjectAtlas/blob/v0.6.0-rc1/crates/projectatlas-cli/src/token_tui.rs) as references. `atlas token --view tui` samples at most 48 nodes and 64 links. Keep #466 local browsing and use real global coverage.

The Network overview reads the verified checkout across relation families in Rust. Reuse the TUI’s exclusion of containment, the indexed classification and relationship pages, and batched source occurrences. Include independently sampled files so a disconnected file can still be selected. Draw a directed file-level link only for a resolved cross-file relation. Keep the relation type and occurrence locations. File boundaries are the navigation level, not an assertion about deployed services. Open a file to inspect internal and unresolved references.

Bound each family read, the total displayed files and relations, the response and the work deadline. Report partial coverage whenever a limit drops input or evidence. Label weakly connected groups, distinct neighbors and PageRank as measures of this displayed network. Never infer dead code or project-wide reachability from them. Keep positions and the reader’s camera when the same files return.

Focus uses the existing Rust breadth-first cursor. A detailed page emits a single batch at one depth. For a request of up to four hops, read at most one page per requested hop, stopping on a full batch, an adjacency continuation, missing evidence or a reached limit. Never follow a continuation after a checkout or publication change. Retain the cursor for each contributing row so the inspector reproduces that exact page in the CLI and MCP. Keep Communities and architecture dependency projection at their existing two-hop limit.

When traversal skips an already visited entity, keep its verified relationship in the same read transaction. Reconnect only exact endpoints present in the displayed pages. Give parallel and reverse paths their own selectable source evidence. Limit each local batch to 24 extra links and four source spans per link. Cap both the database payload and the extra encoded rows at 64 KiB each. Mark omissions as partial. If the Network occurrence read exceeds 128 KiB, preserve the grouped file links and counts with missing locations marked incomplete. Preserve the existing overall response limit of 256 KiB. These links do not advance traversal or change CLI and MCP output.

**Connection rules**

1. Group verified links by source boundary, target boundary, relationship and direction. Retain the distinct underlying evidence. Collapsing internal links must not invent a direct call, merge opposite directions or erase cross-boundary cycles. A shared service appears once and can be referenced by several apps.
2. Select a link to see what it represents, the contributing paths and the source occurrences. Distinguish calls, imports, documentation, declared dependencies and observed runtime evidence. A matching name or existing symbol proves neither a call nor deployment.
3. Preserve the original unresolved reference, location and reason in both graph and list. Keep external, unresolved, stale and ambiguous targets separate. Mark partial results and offer continuation. Never infer absence from a truncated page.
4. Preserve identities and positions. Rust computes clusters, centrality and bounded global summaries from the scoped index. Never extrapolate global metrics from a page. Compose Focus depths 3–4 from cancellable, deduplicated traversals of at most two hops per read on one revision. Bound total work and expose continuation.
5. If the selected architecture object has no indexed match, state that explicitly. Keep the original selection and offer the global graph with its actual coverage. Disable local traversal until a verified object is selected. Never substitute an unrelated node.

#### 4. Architecture Monitor

Lead with the open finding count and a step line over time. Align the time axis and directly labeled topic bars on a quiet background. Put **Opportunities** below them. On narrow screens stack the charts and keep the selected scope and period visible. Use text and shape as well as color, readable tick spacing and an equivalent keyboard-accessible table. Respect themes and reduced motion.

The line, bars, table and list share a project, application or selection scope. Include issues visible only at an API boundary. Group by impact and system. Combine search with component, topic, impact, confidence, status, agent and worktree filters. Select a period to inspect the findings open at its end and the changes during it. Select a bar to narrow the results. Label historical results and offer a return to Live. Preserve reading position and focus during updates.

**What counts.** Count each open finding once by stable identity, even with multiple locations or tags. Factory and DRY can both include it. Never sum the bars for the total. Count first reports, reopenings and verified fixes separately per period. A retry or reassessment alone adds nothing. Deferred work stays open. A failed check keeps the finding open. A dismissal or accepted exception removes the finding from the open count. Preserve the reason in history and count the event separately from fixes. A later confirmed regression reopens the same finding.

**History.** Use #860 review events and the existing SQLite architecture timeline. Record scoped counts with the supporting revision and coverage when publishing changes. Rust computes the summary from the same authorized state as the list. Reuse bounded replay for drill-down. Exclude inaccessible evidence from counts as well as details. Start with one labeled observation. Leave gaps where history was pruned or comparable scope or coverage is missing. Never reconstruct earlier totals from current state. Refreshing a chart performs no writes or model calls.

**Shared read model.** `atlas architecture monitor` and the local Center use the same Rust query over checkout-local SQLite review events. Classify an assessment explicitly as an observation or a finding. A finding carries impact and confidence. Older unclassified records cannot establish a zero. A claim may revisit an observation on unchanged evidence. Do not let a subsequent observation erase an unresolved finding. Apply scope and report filters before totals and paging. Treat current review status as a live-only filter. Show failed verification as a level step. A bounded read covers 64 assessed subjects, eight findings per page and 129 recent transitions. If coverage is partial, withhold trend and historical selection. Otherwise start from a known retained baseline and distinguish it from a new finding. The browser test [follows a decision and a failed check across windows](../../../docs/design/architecture-steering/check_reviews.cjs).

**Health checks.** Show Security, DRY, YAGNI, Patterns, Dead code and Architecture with open counts, impact, coverage and last check. Mark pending, stale, partial and unchecked separately. A zero needs a completed check in scope. Avoid an overall health score. Reuse [Rust relation analysis](../../../crates/projectatlas-service/src/analysis.rs) and [dead code candidates](../../../crates/projectatlas-service/src/analysis/impact.rs). A missing edge on the displayed graph proves nothing about reachability. Keep inconclusive evidence visible. The agent checks exports, registrations, dynamic callers and tests before recommending removal. A reader can send one exact declaration from Code & Docs Graph to the live Dead code topic. Query the verified index for inbound usage across all relation families, independent of display filters. Discard the result when its checkout or snapshot changes. This read neither runs Git nor writes an assessment.

**Live review.** Coalesce relevant changes through #860. Mark affected evidence pending across windows immediately. Reassess at the next assigned checkpoint or explicit review. Never wake an agent on a save, timer or chart interaction. Publish the scoped result once and leave unrelated findings undisturbed.

| Review area | Examples and evidence |
| --- | --- |
| Architecture | Coupling, cycles, mixed responsibilities, boundary violations, resilience, redundant cross-app calls and performance. Separate measured behavior from possible bottlenecks. |
| Code quality | DRY, YAGNI, dead code, complexity, missed reuse and unnecessary abstraction. Check external consumers and intentional differences. |
| Security | Authorization, trust boundaries and data exposure. Distinguish missing evidence from a confirmed defect. Respect access limits and omit secrets. |
| Patterns | Appropriate, missing, unnecessary or misapplied patterns. Show the problem, simplest alternative, proposed shape, trade-offs and verification. |

**Learn** in Architecture Monitor explains principles and patterns through the selected project. Start with the problem, explain the approach in plain language and link to where it is used. Cover infrastructure, service boundaries and code. Explain when to keep the current design, how to recognize a poor fit and how to verify an improvement. Reuse **Explain** for follow-ups. A useful existing pattern can teach without adding a finding. Clearly label examples without project evidence.

Use the shared Monitor query with `status=observed` for current observations. Keep the eight-subject page and the existing coverage limits. Hide observations whose source changed, whose classification was replaced or whose review reopened. **Discuss** targets the selected assessment in its component layer. Preserve the reader’s question, opened explanations and filter draft on return. A discussion does not approve any change.

For example, DRY can mean keeping one shared construction rule in a function. Consider a Factory when callers must choose among implementations with different setup. Show which choice varies, what the extra indirection costs and what a test would establish. Independent trust boundaries may need separate checks. For infrastructure, compare a deployment health check with the application's own readiness signal using the deployment manifest and the handler. Keep configured behavior distinct from what has been observed in a running system.

**Show in architecture** opens the closest useful common scope, highlights the affected nodes and supported connections and lists the evidence paths. Let the reader visit each location and switch to its graph or source. **Back to finding** restores the original list or proposal, filters, worktree, scroll position and selection. Do not silently drop inaccessible evidence or disclose restricted metadata. Indicate partial coverage.

Example proposal

> **Checkout and Payments disagree on empty input**
> **Risk** · Orders accepts a request that Payments will reject.
> **Evidence** · Compare both validation branches, the API contract, affected callers and the failing example.
> **Recommendation** · Confirm the intended rule. If both services require a non-empty reference, align the checks and share contract tests. Evaluate the release coupling of a shared runtime library first.
> **Actions** · Show in architecture · Discuss · Review proposal · Defer · Dismiss

Keep **Discuss** available throughout. Send the question and its scoped evidence to the host conversation. If the evidence is incomplete, offer investigation and explain what is missing. Require a pattern proposal to explain why simpler reuse is insufficient. Similar syntax alone is weak evidence.

Right-click a node, edge or finding, or use its keyboard menu. **Review proposal** shows the intended behavior, evidence, before and after, trade-offs, recipient, assignment, target worktree, expected revision and checks. Allow editing and cancellation. **Apply** confirms and sends this specific request to the agent. The host retains execution and approval controls. Preserve a copyable draft when no compatible host is available. The Center cannot execute repository instructions or grant new permissions.

Show delivery, acknowledgment, work in progress, verification and outcome separately. Deduplicate retries. A stale selection needs a fresh review. Keep failed or interrupted work visible with the reason. Resolve only after checking current evidence and the affected behavior. Record a reason for deferral or dismissal. Reopen when new evidence invalidates that decision. Preserve the link to the original concern and verification.

#### 5. Restore the visual Token Savings report

Use #860’s shared synchronization and the #767 chart layout with one estimated total, worktree or repository scope, a default seven-day range, stacked daily bars, legend and a linked breakdown. Keep longer ranges and the accessible table. Select a day or segment to inspect the saved baseline, Atlas cost, call count, categories, confidence and calculation.

- Use the existing token report for the exact scope, period and estimator. Separate observed compression from modeled navigation. Keep the optional maximum separate. Never add a checkout to a repository total that already includes it.
- Show a zero line and preserve negative savings. Distinguish zero activity, missing history and partial coverage. If a period lacks a reliable split, show the available total with an explanation. Never fabricate segments or reconstruct history from all-time totals.
- Show per-agent figures only when attributable to that agent. Label estimates clearly and keep provider billing separate.
- Match the Rust TUI’s [overview](https://github.com/styler-ai/ProjectAtlas/blob/37c3b5a10821fc21dcc83f87f2b4e1d9a0380590/crates/projectatlas-cli/src/token_tui.rs#L1029-L1135) and [trend](https://github.com/styler-ai/ProjectAtlas/blob/37c3b5a10821fc21dcc83f87f2b4e1d9a0380590/crates/projectatlas-cli/src/token_tui.rs#L2595-L2709). Label the headline as deduplicated and show its measured and modeled contributions together. Label the daily trend and selected day as gross. Daily rows may overlap. Use the same percentage format in the chart and table. The rate scale ends at 100% and extends below zero to cover overhead, including costs greater than the baseline. Only reconcile overlap numerically when the same scope, range and estimator support it. Where a matching overview is unavailable, state that rather than substituting an all-time value.
- Offer saved tokens, rate and calls, plus a table with equivalent values. Show the signed baseline minus Atlas output for the selected period, observed read replacements versus modeled reads avoided, source contributions, confidence and tokenizer audit availability. A category allocation is an estimate. Never present it as a directly measured daily split.

#### 6. Launch like a desktop app

On Windows, macOS and Linux, the normal path should be **open ProjectAtlas → see the selected project in its own window**. Support a desktop icon, `atlas center` from the checkout and **Open in ProjectAtlas** from a connected host. No copying a URL, starting a separate server by hand or finding a browser tab. Keep an explicit browser or headless route for remote terminals, tests and users who prefer it.

- On cold start, the local launcher must be able to start the trusted runtime. If no project was specified, offer an approved recent project or a folder picker. If the correct session is open, focus it and retain the current component, inspector, filters and zoom. Never silently switch to a different worktree.
- Remember window size and placement when the platform allows. Keep the Center on monitor two while the chat or terminal stays on monitor one. Recover onto a connected screen if a monitor disappears. Closing a window must not terminate another client’s work or leave an unneeded watcher running.
- **Decide the packaging after a cold-start test.** Prefer an [installable standalone web app](https://developer.mozilla.org/en-US/docs/Web/Progressive_web_apps/Guides/Making_PWAs_installable) where it meets the requirements. An icon tied to yesterday’s expired loopback URL is insufficient. If installation, runtime startup or focus needs OS support, use a small launcher or system webview around the same UI. Keep additional UI runtimes out of the design unless a measured limitation requires one.
- Use a stable app identity and a fresh private connection. Keep the session key out of shortcuts, manifests, chat, logs, screenshots and history. Cache static assets only. Never cache repository content, directions or session credentials in a service worker. Handle expiry, runtime upgrades, an occupied port and a missing runtime explicitly. Preserve existing CLI automation and user data on upgrade or uninstall.

#### 7. Theme gallery, file upload and Codex theme compatibility

The current look becomes **ProjectAtlas Classic**, one selectable theme among many. Preserve it for existing users. Use a single theme system for built-in light and dark options, Classic, imported palettes and user-created variants. Keep layout, icon meanings and interactions consistent across themes. Default new workspaces to V3 dark. Honor saved preferences. Keep activity, selection, followed target and findings readable with all themes and reduced motion.

| Appearance control | Expected behavior |
| --- | --- |
| Theme gallery | List saved imports by name alongside built-ins in the main **Appearance** selector shown in V3. Mark the active theme. Switch by click or keyboard without reimporting. Show named previews, variant and origin in Settings. |
| Upload theme | A labeled file picker and drop zone accept a local text file containing the import string or a JSON file containing the same structured theme object. Pasting the string is equally supported. Parse locally. Never upload the file to a server. |
| Customize | Offer color pickers and editable color values, contrast, UI and code fonts, code palette, variant and supported opacity controls. Preview a graph, code diff and chart together. |
| Save and manage | Save as a named theme, duplicate, rename, export a file, copy a compatible string or remove a custom theme. Protect built-ins. Resolve name collisions before replacing a saved theme. Reset restores Classic. |

**Compatibility means I can copy a custom theme from Codex, paste it into ProjectAtlas and use it without editing the text, even when Codex is closed.** Test with [this pinned Tokyo Night example](https://github.com/shaw-baobao/codex-themes/blob/90d78d56fba5253849cb0cf9839c14a367a80601/themes/tokyo-night/import.txt) and a fresh custom export from [desktop Appearance settings](https://learn.chatgpt.com/docs/reference/settings). The example is a community fixture. Verify the supported desktop format against a real export.

1. Open **Settings → Appearance → Import theme**. Paste the complete `codex-theme-v1:` string. Read custom values even when the palette is unfamiliar. Show the variant, palette, font availability, preview and any unsupported fields before saving.
2. Map surface, ink, accent, contrast, UI and code fonts, semantic colors, opacity preference where supported, and the code theme ID. Apply the result to the window, rail, canvas, cards, edges, source and diff views, inspector, actions and charts. Preserve the difference between focus, live work, warning, review and selection through shapes and labels.
3. Preview in place. **Apply** saves and selects the named theme. **Cancel** restores the prior appearance and position. Offer Copy theme, Reset and separate light and dark choices. Following the system or a supported host is optional. A manual selection persists across launches and projects without editing repository files.
4. Treat import as data only. Validate the version, size, structure and allowed values before applying anything. Reject executable content, external resource loading and unsafe style values. Report unsupported versions without changing the saved theme. Explain font, syntax or opacity fallbacks. Preserve legible text, focus and graph contrast and show any accessibility adjustment.
5. Name the customized Tokyo Night test theme **Tokyo Night Sky**. Round-trip it back into the desktop app and compare the supported values. Change one accent and the code font to prove the importer reads the payload. Repeat through file picker, drop zone and paste. Verify exported files import on another platform. Test a light theme, missing fonts, poor contrast, malformed input, cancellation and restart. A matching preset alone fails this check.

**Local gallery ownership.** The [browser editor](../../../crates/projectatlas-cli/src/center/appearance.js) parses up to 16 KiB of data and keeps the preview in its own window. It sends supported settings alone to the authenticated loopback endpoint. The [native preferences store](../../../crates/projectatlas-cli/src/center/appearance.rs) validates at most 32 entries in a 64 KiB versioned user file. Resolve the absolute user configuration root from the launch environment. Reject parent traversal and use fixed filenames. Open the ProjectAtlas directory without following a link. Use that single directory handle for the lock, gallery read, temporary file, replacement and cleanup. Check that opened files are direct regular files, including the lock. A short lock protects the revision check and atomic replacement. Without a saved choice, use Dark for a newly initialized workspace and Classic for an existing workspace. SQLite records the initial schema version only on fresh creation. Upgrades leave an unknown origin unset. User theme data stays outside SQLite. A damaged or newer gallery must survive a failed save. A new listener may use a different port, so its origin cannot own persistence. Same-origin tabs receive invalidations only. Reload preferences on focus without discarding an active draft. Paired embedded sessions retain host appearance and no user preference access. The [browser regression](../../../docs/design/architecture-steering/appearance.cjs) runs with a separate user directory.

### Capabilities

#### One model for the Center and coding agents

Short `atlas` commands cover every local workflow without MCP. Expose a Center operation through MCP only for a documented host need, with matching semantics. Reuse existing operations. Proposed names follow.

| Agent action | Example CLI | Minimum useful result |
| --- | --- | --- |
| Orient | `atlas architecture overview` | Selected level, responsibilities, grouped connections, agent activity, opportunities, coverage and revision |
| Drill down | `atlas architecture inspect <id>` | Parent, children, neighbors, decisions, patterns, sources, tests and open findings |
| Verify a connection | `atlas symbols relations --file <path>` and the existing summary and slice commands | Direction, resolution, source occurrence, coverage and continuation |
| Correct a grouping or report a finding | `atlas architecture update --input -` | A scoped change with evidence and the expected revision, or a specific conflict |
| Inspect task progress | Reuse assignment and memory reads | Scoped tasks, tracker links, progress, conflicts, published handoff and revision |
| Receive a request and report progress | Reuse the steering inbox and assignment tools through Atlas | A scoped request, delivery state, acknowledgment and verification result |
| Read shared UI context | `atlas center context --session <id>` | Current view, scope, selection and context revision from the named, authorized window |
| Navigate the Center | `atlas center navigate --session <id> --input -` | Validated action, resolved target, resulting view and selection, or explicit conflict |
| Check the private inbox | `atlas center inbox` | Claim the next request in this checkout for the admitted recipient at a safe checkpoint |
| Answer an explanation | `atlas center inbox --input -` | Confirm delivery, acknowledge or return evidence, limitations and the exact request ID |

Keep output compact, with stable IDs for deeper calls. Accept structured input and support TOON and JSON. Preserve the selected project, worktree, graph generation and model revision across calls. Reject an outdated write with the changed scope and a way to re-read it. Never overwrite another agent’s correction. A host can deliver live requests or let the agent check an inbox at its next safe step. A tool call cannot wake an idle agent by itself.

#### Shared selection and UI commands

A short-lived CLI process must reach the running Center through authenticated local IPC or loopback. No MCP dependency. Bind to a named, authorized window without forwarding browser keys. Keep selection out of shared project records.

- **Read context.** With sharing enabled, expose window, project, checkout, worktree, graph generation, model revision, view, breadcrumb, selected component/edge/finding/range, focused control, filters and pins. Distinguish reader selection and agent focus. Use monotonic context revisions, host notifications and bounded CLI snapshots. Identify connected hosts. Allow pause and revocation.
- **Limit scope.** Share approved semantic IDs and values only. Exclude credentials, drafts, keystrokes, unrelated windows and unauthorized worktrees. Source requires scoped reads. Require explicit session targeting on ambiguity. Absent windows return unavailable without blocking headless queries.
- **Steer.** Authorized commands can reveal components, drill one level, open inspectors, select evidence, switch views, focus findings or highlight paths. Default to temporary highlights. Camera and selection changes require explicit requests or control mode. Respect pins and Follow. Return state and origin to prevent loops. Reject unknown, stale, ambiguous or unauthorized commands. Navigation cannot edit code or grant access.

For a one-time highlight, let the reader choose the selected component or one of its visible connections. The latter grants the approved agent access to the connection summary as well. Rust verifies the selected component, the adjacent relationship and assignment scope against the same publication. Keep the reader’s selection. Require the exact target in the local and embedded commands and wait for confirmation from the visible window.
- **Request and reply.** Bind Explain and Discuss to request ID, recipient, object, worktree, context revision, graph generation, model revision, question and approved evidence. Use host delivery or inbox fallback. Separate receipt from answer. Match replies across camera moves. Flag changed evidence and offer refresh. Treat replies as data, never commands.

<details>
<summary>Cross-host acceptance example</summary>

1. Claude Code selects Checkout by ID and verifies both Payments callers at the same checkout and revision.
2. Correct a validator’s UI grouping with evidence, reason and expected revision. Confirm live update without disturbing other findings.
3. Codex sees the correction and reports conflicting validation. Discuss, review and **Apply**. Verify one request and the agent’s checks.
4. With the browser closed, use OpenCode to recover the rule, rationale, implementation and test.
5. A concurrent edit rejects the stale correction but retains it for review. Without agents, verified source updates while judgments await review.

</details>

#### Rust MVC and reuse

**RC2 requires Model–View–Controller.** See [UI references](https://github.com/styler-ai/ProjectAtlas/issues/859#ui-and-visual-references) for presentation.

```mermaid
flowchart TD
    Web["Shared view · diagrams, selection and camera"] -->|Local HTTP| C["Rust controllers"]
    Web -->|Embedded| MCP["Restricted MCP bridge"] --> C
    CLI["Atlas CLI"] --> C
    Host["Host"] -->|Admission and reports| C
    C -->|Check scope and revision| M["Shared Rust services"]
    M --> DB["AtlasStore · SQLite"]
    C -->|Scoped results| Web
    C -->|Private delivery| Inbox["Session inbox"]
```

- **Model** · Reuse `projectatlas-core`, `projectatlas-service` and `projectatlas-db` for graph analysis, history, task reconciliation, memory and persistence.
- **Controllers** · Rust checks authorization, scope and revisions, coordinates use cases and returns typed results. Headless reads need no UI or model provider.
- **View** · Move assignment joins, activity classification and source-to-component matching from `workspace.js` into shared Rust services. Only rendering, input and window state may use another technology. No SQL, tracker access or duplicate business rules in the UI.
- **DRY across ProjectAtlas and AtlasArchitect** · #860 is required. Assign each rule, trigger, revision and storage operation one Rust owner. CLI, TUI, hooks, HTTP and scoped MCP reuse it. Extend existing services and SQLite with compatible migrations. No parallel store, graph, scheduler or duplicated policy. Test actual call paths.

**Existing code.** [Checkout identity](https://github.com/styler-ai/ProjectAtlas/blob/main/crates/projectatlas-cli/src/center/mod.rs) binds project, store and worktree. [HTTP](https://github.com/styler-ai/ProjectAtlas/blob/main/crates/projectatlas-cli/src/center/http.rs) serves UI, `/api` and `/host`. [Host admission and inbox](https://github.com/styler-ai/ProjectAtlas/blob/main/crates/projectatlas-cli/src/center/host.rs) scope activity and requests to assignments. Keep browser keys from hosts.

Require opt-in for window commands. Navigation never grants host access or changes write targets.

#### Rust components and data ownership

Tabs share a versioned publication per checkout. A report carries the exact session, assignment and revision. Resolve a proposed component only after verifying its primary file and the complete bounded outline. Ambiguous or partial matches cannot move a camera. Each window decides whether to follow the current target.

Task progress combines permitted Memory Atlas references, OpenSpec checklists and authorized issue reads. Token Savings uses the shared Rust ledger. Architecture Monitor reads the review history. A diagram redraw does not trigger a new assessment.

```mermaid
flowchart TD
    Index["Saved source and contracts"] --> Bind["Verify references"]
    Catalog["Optional repository diagrams"] --> Bind
    Store["SQLite review history"] -->|Proposed boundaries| Bind
    Store -->|Decisions and checks| Monitor["Architecture Monitor"]
    Index --> SQL["SQLite links"] --> Graph["Rust network and local graph"]
    Bind --> Map["Verified checkout model"]
    Host["Host reports"] --> Activity["Join session to assignment"]
    Memory["Memory Atlas"] --> Activity
    Activity --> Focus["Resolve unique focus"]
    Map --> Focus
    Focus --> Window["Scoped window"]
    Map --> Window
    Graph --> Window
    Monitor --> Window
```

- Extend [catalog resolution](https://github.com/styler-ai/ProjectAtlas/blob/main/crates/projectatlas-cli/src/center/architecture.rs) using index evidence if absent. Reuse [graph reads](https://github.com/styler-ai/ProjectAtlas/blob/main/crates/projectatlas-cli/src/center/graph.rs) by stable ID.
- In AtlasStore, atomically record accepted architecture deltas with the expected revision, parent, checkout, branch when available, commit, dirty state and stable object IDs. Include decisions, mappings, findings and verification links. Keep reviewed intent separate from derived facts. Publish only after a successful commit. On conflict return current revision and changed scope. Activity-only changes reuse the projection without appending history.
- Each recorded proposal, claim, assessment, decision or check is a complete checkpoint for that part of a subject. Seek the last version of each at or before the requested revision using the existing SQLite index. Never copy the graph per save. Keep missing revisions distinct from missing source metadata.
- Keep admissions, inbox and live activity in sessions. Scope camera, selection, pins and drafts to windows. Share opted-in context only. Deduplicate authorized counts without merging checkout snapshots. Refresh tokens separately.

#### Recorded architecture and source evidence

A revision belongs to its checkout. Before an authorized write, observe the Git branch, commit and reported local changes when available. Skip submodule contents, bound the read and discard paths. A missing or slow Git installation leaves that context unknown. Verify the source separately. Keep a digest of the cited paths, file hashes and approved purposes with the publication. A match after reindexing establishes only that those inputs still match.

```mermaid
flowchart TD
    Write["Verified review"] --> Record["SQLite revision"]
    Record --> Authored["Boundaries and decisions"]
    Record --> Stamp["Optional source metadata"]
    Authored --> Replay["Model at selected revision"]
    Stamp --> Compare["Compare cited evidence"]
    Index["Current index"] --> Compare
    Replay --> History["Local History"]
    Compare --> History
    Stamp --> Segment["Comparable period in Monitor"]
```

Only two observed, different branches or detached commits establish a checkout change. An interruption in Git context or a pruned stamp cannot prove a switch. Monitor keeps the current findings available and withholds a trend across a break until the affected subjects have a comparable assessment. Begin that period with a count, without inferring an opening or a fix. Keep the selected revision while the checkout refreshes. The local operator can preview age and byte limits for publication metadata with [architecture compact](../../../docs/architecture-steering-center.md#read-earlier-architecture-changes). In a short transaction, recheck the preview and remove at most 512 old stamps, keeping the newest revision. Retain the authored checkpoints, retired IDs and retry receipts. Source metadata removal never implies a missing decision.

#### From a saved file to a live outline

Extend the existing [observer](https://github.com/styler-ai/ProjectAtlas/blob/main/crates/projectatlas-cli/src/center/live.rs) and [workspace polling](https://github.com/styler-ai/ProjectAtlas/blob/main/crates/projectatlas-cli/src/center/workspace.js). One observer per admitted checkout serves its tabs. A filesystem hint initiates a check. Only a verified publication can establish freshness.

```mermaid
sequenceDiagram
    participant DB as Checkout
    participant Rust as Rust controller
    participant UI as Center window
    UI->>Rust: Send known revisions and diagram
    Rust->>DB: Verify identity and publication
    alt Current
        DB-->>Rust: Model and shared assignments
        Rust-->>UI: Return changes and activity
        UI->>Rust: Request outline and visible subjects
        Rust-->>UI: Verified page and unique focus
        UI->>UI: Mark visible ancestor, preserve selection
    else Evidence changed
        Rust-->>UI: Suspend markers until verified
    end
```

Reuse `workspace` and `workspacePage`. For an activity-only update, reuse the diagram and update affected counts. Check publication IDs before displaying assembled pages. Cancel superseded work, discard mixed revisions and refetch the smallest valid scope. If a check interrupts an explicit graph selection, keep its selector in that window only until the same checkout and snapshot are confirmed. Never restore an unconfirmed response or reopen source. Never display historical data for a different checkout.

#### Assignment and task sources

The controller checks each response against the selected checkout and assignment revision. The activity lease expires independently of the assignment. The checklist and issue state can disagree. A check reported by a participant cannot authorize Apply.

```mermaid
flowchart TD
    Memory["Memory Atlas"] -->|Public assignment| Scope["Checkout and assignment revision"]
    Scope --> Host["Admitted session"]
    Scope --> Tasks["Rust task board"]
    Host -->|15 second activity lease| Report["Reported work and checks"]
    Local["Indexed OpenSpec"] -->|Assigned and total| Tasks
    GitHub["GitHub via host consent"] -->|Issue state and mirror| Tasks
    Memory -->|Confirm on open| Handoff["Published handoff"]
    Handoff --> Panel["Tasks and Memory"]
    Report --> Panel
    Tasks --> Panel
```

#### Agent control of a window

This is the proposed command path. The browser remains the owner of presentation state. A headless model read bypasses the window bridge entirely.

```mermaid
sequenceDiagram
    participant Host as Host agent
    participant Tool as CLI or MCP
    participant Session as Center session
    participant UI as Named window
    UI->>Session: Publish permitted context and revision
    Host->>Tool: Read current selection
    Tool->>Session: Resolve authorized window
    Session-->>Tool: Return scoped context or unavailable
    Tool-->>Host: Return object ID and revision
    Host->>Tool: Request reveal with expected revision
    Tool->>Session: Validate scope and control permission
    alt Authorized and current
        Session->>UI: Deliver typed command and origin ID
        UI->>UI: Recheck context and preserve reader pins
        UI-->>Session: Return actual state or local conflict
        Session-->>Tool: Return correlated result
    else Stale, unavailable or denied
        Session-->>Tool: Refuse without moving the view
    end
    Tool-->>Host: Return outcome
```

Use bounded requests with an expiry and unique ID. A disconnected window cannot acknowledge navigation. Suppress echoes by origin ID. Do not execute arbitrary JavaScript or replay an expired command when a window reconnects.

#### How the service handles a correction

The [current canvas and activity diagram](https://github.com/styler-ai/ProjectAtlas/blob/main/docs/architecture-steering-center.md#user-content-architecture-navigation-and-activity) and [bounded graph read](https://github.com/styler-ai/ProjectAtlas/blob/main/docs/projectatlas-3-architecture.md#user-content-bounded-graph-read-with-purpose-projection) describe the starting point. Extend those paths with the following review step.

```mermaid
flowchart TD
    A["Verified code and docs"] --> D["Shared architecture view"]
    B["Design decisions and reviewed mappings"] --> D
    C["Confirmed agent activity"] --> D
    D --> E["Center at the selected level"]
    D --> F["Agent via CLI or tools"]
    F --> G{"What changed?"}
    G -->|Model is outdated| H["Propose a correction with evidence"]
    G -->|Code breaks a decision| K["Report an opportunity"]
    H --> I{"Current scope and authority?"}
    K --> I
    I -->|Yes| L["Publish to the shared view"]
    I -->|No| J["Keep draft and recheck"]
```

- The index provides source, relations, purposes, revision and coverage without a provider. Static dependencies cannot prove runtime behavior.
- Preserve existing catalogs, reviewed boundaries, layout and unrelated edits. Cross-repository links need evidence. Layout changes cannot revise intent.
- Agents may correct authorized mappings live. Changes to reviewed decisions need approval. Distinguish inferred, reviewed, disputed and stale claims.
- Follow [task ownership](https://github.com/styler-ai/ProjectAtlas/issues/859#tasks-and-memory). Scope summaries and counts to authorized publications. Never expose private checkpoints.
- Separate presentation state from shared facts across browser and headless clients.

#### Explanation request and reply

Correlate the reply by request ID and original scope. A selection change affects presentation. A source change affects the validity of the answer.

Use the existing session inbox for questions. Confirm the selected diagram, component or directed edge and its approved source in the verified publication. Check the recipient’s active assignment on delivery and before showing a reply. A file-limited assignment cannot receive an unbound question or a reference outside its scope. The native CLI supplies checkout identity from its local database and the private recipient binding from its environment. A receipt is separate from acknowledgment and neither is an answer. Keep explanations ephemeral for up to five minutes. Repeated answers must be identical. Canceling a question closes its reply path without changing project history. Only reviewed actions need durable delivery records.

```mermaid
sequenceDiagram
    actor Reader
    participant UI as Center
    participant Atlas as ProjectAtlas
    participant Agent as Host agent
    Reader->>UI: Explain Orders
    UI->>Atlas: Bind question to Orders and its revision
    Atlas->>Agent: Deliver request or queue for pickup
    Agent->>Atlas: Inspect contracts, decisions and callers
    Reader->>UI: Select Payments
    Agent->>Atlas: Return explanation and evidence for Orders
    alt Evidence remains current
        Atlas-->>UI: Attach answer to Orders
    else Evidence changed
        Atlas-->>UI: Mark answer stale and offer refresh
    end
    UI-->>Reader: Keep Payments selected
```

#### Steering delivery and verification

Extend [explicit steering delivery](https://github.com/styler-ai/ProjectAtlas/blob/main/docs/architecture-steering-center.md#user-content-explicit-steering-delivery). Persist approved request ID, scope, assignment revision, proposal digest, state and verification references in AtlasStore. Keep credentials, private drafts and delivery capabilities ephemeral. Reuse IDs for retries and reject payload changes. After restart reconcile uncertain outcomes with the admitted host before retry. Persist state transitions and time, and require renewed approval if scope changes. If a host cannot deduplicate or confirm an outcome, leave the request unresolved for manual review. Never blindly replay a mutation or treat a receipt as success.

Keep the Apply ID separate from individual assessment, decision and verification IDs. The receipt references the immutable subject revision and its evidence. Only a new, committed start may authorize the host to begin work. A lost response after start means the outcome is unknown. Show the last confirmed step and reconcile with the host without repeating the action. A reported completion still needs a current, passing verification. A fresh confirmation after cancellation can approve the same proposal under a new ID. Hydrating another checkout cannot transfer this authority.

Keep the draft and steering key only in the open dialog. When a checkout stops being current, announce the interruption and disable Review request and Apply. Preserve both fields if an in-flight preview fails. Enable sending again only for the same current model. A different model requires reopening. Never resend on reconnect. Keep status checks and cancellation available subject to host authorization.

After a restart the receipt can only be inspected or reconciled. It cannot deliver the instruction or give permission to start. An admitted recipient must match the Apply ID, digest and assignment before reporting an outcome. Record the evidence fingerprint at handoff. Require a later, explicit verification of the same evidence and scope. A passing check on different code cannot settle the earlier request.

```mermaid
sequenceDiagram
    actor User
    participant UI as Center
    participant Atlas as ProjectAtlas
    participant Agent as Assigned agent
    User->>UI: Review evidence, change, checks and recipient
    User->>UI: Confirm Apply for this checkout
    UI->>Atlas: Reviewed ID, revision and proposal
    alt Same ID and content
        Atlas-->>UI: Recorded status only
    else Changed scope or authority
        Atlas-->>UI: Refuse and retain draft
    else New approval
        Atlas->>Atlas: Reserve ID in SQLite
        Agent->>Atlas: Claim with active assignment
        Atlas-->>Agent: Deliver reviewed instruction
        Agent->>Atlas: Confirm receipt, then acknowledge
        Agent->>Atlas: Request start for this ID and digest
        Atlas->>Atlas: Commit one start
        Atlas-->>Agent: Permit once
        alt Outcome unknown
            Atlas-->>UI: Reconcile with host without replay
        else Agent reports completion
            Agent->>Atlas: Report for this ID and digest
            Atlas->>Atlas: Bind report to current evidence
            Atlas-->>UI: Await independent verification
            User->>Atlas: Accept the reassessed change
            Atlas->>Atlas: Match independent checks to report
            Atlas-->>UI: Resolve only if checks pass on the same evidence
        end
    end
```

#### Diagram notation

Give each view an accessible key. Keep labels readable and arrowheads clear of cards, text and activity badges. Use connectors with a clear direction, minimize crossings and label the relationship with a verb, endpoint or message. Line style describes the relationship. Status, uncertainty, selected paths and agent activity use separate cues.

| View | Meaning |
| --- | --- |
| System and Flow | A solid arrow points from the caller to the callee or from the producer to the consumer, as labeled. HTTP alone is no reason to dash a line. A dashed open arrow denotes a dependency on a contract. A dotted line without an arrow denotes contextual association only. Show containment by nesting. |
| Sequence | Vertical dashed lifelines represent participants over time. Use solid requests and dashed open return arrows. Distinguish asynchronous messages from synchronous calls by arrowhead and label. |
| Types / UML | A dashed line with a hollow triangle points from an implementation to its interface or trait. Reserve solid hollow triangles for actual generalization. Label ownership or definition separately. |
| Platform | Group by declared infrastructure and deployment. Mark observed runtime connections and their provenance separately. |
| Code & Docs Graph | Solid calls/data, dashed labeled document/structural references, explicit unresolved markers. Arrow visibility follows graph settings. Preserve direction and type in inspector and list. |

Use the authored edge `kind` and diagram type. A dependency uses `dependency`, a contextual link uses `association`, and type views use `implements` or `generalization`. Sequence accepts `request`, `return` and `async`. Its unlabeled kind keeps the existing request convention. Plain directed links, including HTTP calls, keep the solid arrow. Preserve unknown kinds as generic directed links. Neither labels nor observed activity can change the notation. Use the existing **Find** list for keyboard access to every connection, its endpoints and evidence. Show the applicable diagram key there on demand.

**Appearance test** · Load the same custom theme standalone, beside desktop chat and in the embedded view. Preserve explicit overrides when host colors change. If a host blocks file selection, offer paste. Never send theme contents to an agent or MCP server.

On an uncataloged app and a large monorepo, have a maintainer separately identify boundaries, a path, an exception and a defect. Withhold these expectations. Trace Orders → Explain → Payments → mapping correction → finding → reviewed request → verification with a real host. Repeat after restart.

Review V3 parity with a new reader under #857. Avoid per-edit rescans and per-frame model calls.

### Affected surface

Support Codex CLI, local Codex in ChatGPT Desktop, Claude Code and OpenCode. Other shell-capable hosts use Atlas. #823 defines embedded and remote access. Preserve offline evidence without a host.

### Agent workflow

1. **Before editing**, inspect the overview, component, neighbors, boundaries, patterns, reuse options and findings. Follow evidence as needed.
2. **While coding**, recheck affected links. Explain intentional moves. Report violations without changing valid decisions. Preserve unrelated work.
3. **Before handoff**, verify callers, source and tests against the model. Record outcome and uncertainty for recovery without chat. Include this workflow in host guidance and tool discovery.

### Acceptance criteria

Use the installed candidate. Record the platform, host, checkout, revision, viewport and evidence for each scenario. Keep test data and private projects out of public artifacts.

[The workspace proposal](proposal.md), [behavior](specs/atlasarchitect-workspace/spec.md) and [tasks](tasks.md) share the cases below. Each row names the #859 task, test to extend and [#857 installed check](../verify-installed-rc2-architecture-workflows/tasks.md). These are planned checks. A passing command covers only its implemented assertions. Include the observed result and failure or recovery behavior for each case.

- **Rust** runs `cargo test --locked --all-features -p projectatlas-service --lib architecture::` and `cargo test --locked --all-features -p projectatlas-cli --bin projectatlas center::` against the real store. Include rollback, stale revisions and independent source and review lifetimes.
- **CLI** follows [#797](../migrate-local-atlas-workflows-to-cli/tasks.md). Use `atlas architecture overview`, `atlas architecture inspect <subject>` or `atlas token` in the same scope as the view. Repeat with MCP off and verify the headless path.
- **Hosts** follows [#823](../connect-atlasarchitect-to-desktop-and-embedded-hosts/tasks.md). Start with `atlas center`. Pair explicitly, read `atlas center context --session <id>` and verify the rendered target, revocation and reconnection on the actual named host. Exercise embedded ChatGPT separately.
- Lowercase names select [installed Playwright checks](../../../docs/architecture-steering-center.md#repeat-the-browser-checks). Run `node check_process.cjs` in the test directory and `node "$suite/check_<name>.cjs"` from the installed runtime directory with the documented setup. Add `--graph-only` for fanout. Recheck the whole installed suite with `PROJECTATLAS_TEST_CENTER_BROWSER=1 cargo test --locked --all-features -p projectatlas-cli --test e2e_delivery plugin_installer_writes_real_harness_configs -- --exact` in Bash. Confirm a nonzero test count.

| Scenario | What must pass | Task, test and installed check |
| --- | --- | --- |
| Rust MVC and reuse | Upgrade a populated RC1 copy without losing data. Compare UI, CLI and MCP tasks, activity, bindings and edges at equal scope and revision. Test controllers headlessly and verify removed JS rules against the reuse inventory. | 2.2 · Rust, reviews · #857 2.2, 2.3, 2.7 |
| First use | On a populated project without a catalog, explain the main systems, a cross-boundary flow and an opportunity without entering a filename. Compare with the independent expectations. Repeat with the existing ProjectAtlas catalog and with unavailable or invalid input. | 2.3 · workspace · #857 2.6 |
| Semantic zoom | Navigate Storefront → Checkout → Order submission → Orders client, then reverse one step at a time. Repeat through a Rust trait implementation and a standalone function. Verify single click, double-click, Enter, chevron and wheel over a component and empty space. No implicit source opening or automatic diagram switch. Preserve neighbors, selection and position. Connect a parent to its child. Check that the link appears inside the branch and stays inspectable. Confirm that contextual endpoints cannot reopen the same layer or skip one. Verify object identity through a tool call. No inaccessible names, counts or evidence leak. | 2.5 · camera · #857 2.6 |
| Diagram picker and camera | With proposals and a catalog open, wait for an unchanged heartbeat. Switch between Components and each available diagram, including two of the same kind. Use Back, then the narrow dropdown. Save a source change with focus inside More view options, after Escape and on Find. Keep the same control focused across each redraw. Escape closes the menu and returns focus to its button. At 420 px use the outline to select a card outside the visible area and one on another page. Show the focused card and its ring without mistaking automatic movement for a manual pan. Check automatic sizing and manual zoom with the inspector open and closed. | 2.5 · camera, reviews, density · #857 2.6 |
| Collapsed focus | Report a unique file under a child on another outline page and then an ambiguous path. Resize between 420 and 1280 pixels while following. Check the nearest visible card and outline, manual scroll, explicit return, stale recovery and an independent second window. | 2.4, 2.5 · workspace, reviews · #857 2.8 |
| Enterprise outline | Use at least 408 items, repeated names and a large sibling set. Start collapsed below the first layer. Expand one branch, find a closed descendant, pin it and reveal its path. Rename, move and delete it while another branch is being indexed. Verify stable scroll, ancestor counts, partial coverage, gap recovery and no surprise expansion. | 2.5 · density, camera · #857 2.6 |
| API-only boundary | Use two deployable apps without a shared import. Verify a documented HTTP exchange and its direction against the caller and contract. Remove the evidence and ensure the relationship is no longer presented as verified. | 2.3 · reviews · #857 2.9 |
| Tracking | Keep two workers in Orders, move one to Payments, then stop it. Verify counts, exact worktree and expiry on the highest level without interaction. Zoom to the remaining worker and back. Repeat with Follow enabled, a hidden tab, a disconnected host and two visible displays. | 2.4 · workspace, heartbeat · #857 2.8 |
| Clean landscape | Show a lead and three agents in two worktrees. Orders shows one count for two workers. Open it, inspect each worker and group by subtask or worktree. Verify a shared target, a divergent checkout, an unmapped change and All agents reset. In the default view there is no permanent roster, per-agent ring or repeated status panel. Only the followed target receives the strong activity highlight. | 2.4 · workspace · #857 2.6 |
| Explain across levels | Ask for the landscape, a component, a contract edge and a leaf. Verify every factual claim against linked evidence. Test a recorded rationale, missing decision, disputed interpretation, unavailable host, canceled question, stale evidence and duplicate response. Follow an agent into Payments while waiting for Orders. Preserve the reader’s selection and draft. A reply alone cannot update reviewed intent. | 2.6 · reviews, Hosts · #857 2.4, 2.5 |
| Context and navigation | Connect two windows in different worktrees. Read the selected symbol, field, evidence range and finding from a named session, highlight a path and navigate with permission. Check the returned state. Reject a stale revision, a revoked connection and an ambiguous window. Verify no private fields, feedback loops or silent camera changes. Close both windows and repeat a headless architecture query. | 2.2 · reviews, worktrees, Hosts · #857 2.4, 2.5 |
| Agent review | Move a responsibility and verify the corrected model survives refresh and restart. Introduce a forbidden call and retain the original design decision. Test a concurrent correction, ambiguous name, renamed file, deleted symbol and an intentional exception. | 2.3 · Rust, reviews · #857 2.9 |
| Agent judgment | Change documented intent without changing imports. Have the agent revisit a cross-service view and distinguish deliberate validation at both boundaries from a contract violation. | 2.6 · reviews, Hosts · #857 2.9 |
| Architecture Monitor | Compare the trend, bars, accessible table and Opportunities in two live windows and after restart. Check labels, contrast, keyboard focus and spacing against V3 in narrow and desktop layouts, light and dark. With a screen reader, select a topic and period with charts visible and hidden. Check the spoken values and result count. Exercise a failed check, fix, reopening, exception, history gap and an access change. Test unused, exported and dynamically registered code. | 2.5 · Rust, reviews · #857 2.6, 2.8, 2.9 |
| Opportunities | Reproduce the two-validator example. From a filtered list, visit both branches and return to the same position. Verify that a Factory + DRY finding appears in both filters and is counted once. Test YAGNI, an architecture-wide dependency and an unconfirmed security concern. Exercise Discuss, review, Apply, cancellation, stale assignment, duplicate delivery, offline handoff, failed checks and verified resolution. Dismiss an intentional difference and change the evidence to test reconsideration. | 2.6 · reviews · #857 2.9 |
| Graph correctness | Compare the global summary, local graph, list and exact source in both directions. Include a cycle, shared dependency, isolated file, document backlink, external link and two distinct unresolved references. A real but unrelated declaration must fail call-path verification. | 2.5 · graph · #857 2.2 |
| Dense graph | Repeat the RC1 reproduction with 1, 24 and 201 connections. The anchor and a connected result must be visible together at first paint. Test search, filtering, hover, keyboard focus, paging, Fit, drag, wheel, Back and refresh without fetching every page. | 2.5 · graph, density · #857 2.6 |
| Graph views | Switch all four views and arrow modes on one selection. Follow a worker through 2D and 3D. Verify picking, fallback, depth, Back and preset restore after restart. Check PageRank, degree, clusters and diagnostic overlays against a known graph and partial coverage. | 2.5 · graph, camera · #857 2.6 |
| Timeline | Confirm retirement as the operator. Reject stale, dependent or unauthorized removals. Replay moves, removed edges and decisions across restart, branch switch, reindex and pruning. Verify base recovery, gaps, isolation and return to Live. | 2.3 · Rust, recovery · #857 2.8 |
| Task continuity | Compact, disconnect, restart and reassign. Verify published handoff, remaining work, decisions and tracker status. Withdraw a handoff. No stale focus, private data, false completion or cross-worktree leakage. | 2.4 · handoff, worktrees · #857 2.11 |
| Task sources | Two agents share an issue across worktrees. Check one OpenSpec task locally, leave its GitHub mirror open and fail a test. Verify attribution, deduplication, conflict, remaining work, offline recovery and no write-back. | 2.4 · workspace, worktrees · #857 2.11 |
| Steering recovery | Crash before dispatch, after execution and before recording verification. Retry the same ID. Require at most one effect, explicit unknown outcomes, no automatic replay and no resolution without evidence. Reject changed payloads and reassignment. Drop a preview during refresh, check both controls and the retained draft and key, then test recovery with the same and changed evidence. | 2.6 · recovery, reviews · #857 2.9 |
| Visual and accessible behavior | Compare the seven workspace references at 1440 × 900 and five studies at 1672 × 941. Also check 420 × 800, high display scaling, reduced motion and keyboard-only use. Measure label size, clipping, overlap and contrast. At 420 px, check that each default 2D Network file has a 24 px target or spacing. Check Fit, repeated zoom out, selection of adjacent files and keyboard selection in the 3D list. Check for one banner and match visible tab, date and Monitor labels to accessible names. Test Sequence separately. | 2.5 · density, camera · #857 2.6 |
| Diagram meaning | Verify a directed HTTP call, a contract dependency, a contextual association, a Rust implementation, a synchronous request and return, an asynchronous message and an unresolved reference. Check direction, labels, arrowheads, legend, linear alternative and agreement with evidence at each zoom level. | 2.5 · platform, camera · #857 2.6 |
| Savings | Check Saved, Rate, Calls and the equivalent table over seven and thirty UTC days. Verify retained daily estimates, gaps and immediate updates in two windows. Compare the deduplicated headline with the Rust overview and gross daily rows with the Rust trend for the exact range and scope. Check chart, table, inspector, estimator, source composition, calls, rate and likely reads. Exercise negative and zero values, missing splits, partial coverage, retired worktrees and unavailable attribution. Reject any fabricated split or double counting. | 2.7 · workspace, CLI · #857 2.10 |
| Hosts | Use actual Codex CLI, Codex desktop, Claude Code and OpenCode sessions. Exercise reading, reporting, correction and cross-host readback. Repeat with CLI alone and the browser closed. Record live delivery and inbox fallback separately. | 2.7 · CLI, Hosts · #857 2.4, 2.5 |
| Second monitor | With MCP off, select Orders on display two. From local ChatGPT Desktop on display one, read the paired selection and highlight the Payments path via `atlas`. Confirm the actual rendered state. Repeat from Codex CLI and through #823’s embedded bridge. Leave a second worktree untouched. | 2.7 · reviews, CLI, Hosts · #857 2.4, 2.5 |
| Desktop | Start from the icon with no server running, then launch twice from the CLI. Check session reuse, expired links, wrong worktree, second monitor removal, restart, upgrade and rollback on Windows, Linux, Intel Mac and Apple silicon. No manual URL handling on the supported desktop path. | 2.7 · process, browser_exit, Hosts · #857 2.3, 2.4 |
| Themes | Import **Tokyo Night Sky** from a local file, edit, save, reopen, export, reimport and return to Classic. Verify the Codex round trip, all three import controls and invalid input cases from section 7. | 2.7 · workspace, Hosts · #857 2.5, 2.6 |
| Recovery and cost | Use the [existing workload and limits](https://github.com/styler-ai/ProjectAtlas/blob/v0.6.0-rc1/docs/design/architecture-steering/browser-fixture.json) and [measurement procedure](https://github.com/styler-ai/ProjectAtlas/blob/v0.6.0-rc1/docs/design/architecture-steering/performance.md) for the RC1 workload. Apply [separate RC2 budgets](https://github.com/styler-ai/ProjectAtlas/issues/857#performance-budgets) for global, Focus, history and 3D. Test both profiles. | 2.5 · recovery, fanout · #857 2.8 |
