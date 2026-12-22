# Architecture Steering Center

Open **Agents & Tasks** to see every admitted agent and subagent, their current task, state, and open-task count. Click an agent to open its task and assignment details. Follow a verified task or work focus into Architecture, then explore related source and documentation in the Code & Docs Graph. Token Savings is a separate view. The selected worktree and agent carry across navigation.

Expand a task in **Agents & Tasks** to see who reported it and when. A reported location describes the host or agent’s claim. **Show in architecture** requires a verified match. A GitHub issue opens in a new tab only when its assignment identifies the owner and repository. For an OpenSpec task, expand its number to find the change, checkout and checklist path. Confirm its current status in that checkout.

In Token Savings, choose **Exact checkout** for local events. On the control checkout, **Repository** synchronizes active worktrees while the report is visible and retains totals from retired worktrees. **Partial** names unavailable origins. Their retained values are historical. The last full sync time advances only when every active origin is available. Open a metric to inspect the estimate policy and coverage. For a day, week, month or year, open a period and expand a category to see signed savings, baseline and confidence. **Report fields** shows the underlying values. A negative estimate means the Atlas response cost more tokens than the baseline. Provider charges are unavailable.

## Start a session

Run `atlas center` in an indexed checkout and open the full printed link locally. Keep the link private. The URL fragment grants access to local evidence and is removed from the address bar on load. Reopen the original link after a reload. Stop the foreground process to end the session early. It expires after one hour.

To view the Center beside a chat in the [ChatGPT desktop browser](https://learn.chatgpt.com/docs/browser#use-the-desktop-browser), choose **New tab** on the same computer, then paste the full link into the address bar. On Linux and Windows the shortcut is Ctrl+T. On macOS use Cmd+T. Keep the link out of chat messages. If the built-in browser is unavailable, use a local browser. Choose **Architecture** in the sidebar. Opening a tab does not connect an agent host.

A visible window keeps updating even when you type in another window. A hidden tab pauses workspace and token refresh. It clears live highlights until the next confirmation after you return. An open direction dialog can still check an outstanding receipt. The host can keep delivering messages while the tab is hidden.

- Use `atlas center --worktree feature` to include an existing, initialized alias. Repeat the flag for up to three siblings. The current checkout occupies slot zero. Siblings follow in argument order. The picker changes the displayed checkout without switching Git branches.
- Use `atlas center --graph-only` for the read-only browser. Refresh saved changes with `atlas watch --once` in that checkout. Selecting another publication discards old cursors.
- In the live workspace a browser heartbeat leases one native observer per checkout. A save invalidates live focus and the runtime performs its normal bounded incremental refresh. If a full refresh is required, use the runtime’s indicated recovery command from the affected checkout. Reopen the session if a checkout or its database was replaced.
- A change to ignore rules can require full verification. The Center closes the open source and disables the historical graph. Run `atlas watch --once` in the affected checkout and follow any further recovery guidance it returns. The open search updates when Atlas verifies the new publication.
- Each checkout shows up to 32 active assignments. **Agents & Tasks** flags additional assignments. When the reports exceed one response, the Center fetches smaller pages automatically. A changed assignment discards that checkout’s partial list and retries while other checkouts stay available.
- An empty **Agents & Tasks** view means the host has no visible assignments in this scope. Opening the viewer alone cannot reveal an agent’s conversation, current task or identity. Connect a cooperating host to receive explicit activity and direction.

The checkout’s SQLite database owns the code graph, reviewed purposes, Memory Atlas assignments and token accounting. The renderer resolves a versioned catalog against the same publication, sharing a bounded in-memory projection across tabs. Unconfirmed data becomes historical within two seconds. The observer checks for other writers with a connection-local SQLite change counter between regular verification passes. It holds no read transaction between checks. Only the normal publisher repairs the index.

## Import and customize a theme

New workspaces start with Dark. Existing workspaces keep Classic until you save a choice. Choose **Appearance** in the local Center header. Select **Dark**, **Light**, **ProjectAtlas Classic** or a saved palette to preview it in this window. **Cancel** or Escape restores your previous choice. **Apply** saves the choice across projects and restarts. Other tabs on the same listener can refresh without losing their current selection.

Use **Import theme** to choose or drop a local text or JSON file up to 16 KiB, or paste a `codex-theme-v1:` string and choose **Preview theme**. The gallery accepts the [Tokyo Night example](https://github.com/shaw-baobao/codex-themes/blob/90d78d56fba5253849cb0cf9839c14a367a80601/themes/tokyo-night/import.txt). Check the palette, give it a unique name and choose **Apply**. Use **Duplicate** to customize a built-in. To rename a saved entry, change its name and apply it. **Reset to Classic** selects Classic for preview. Your other saved palettes remain available.

**Copy theme** produces the prefixed Codex string. **Export file** saves the compatible JSON object. The display name belongs to the local gallery. The browser uses available fonts and keeps opaque windows. Source is plain text. The export retains requested fonts, colors, opacity and code theme ID even when the preview needs a fallback. Review any unsupported fields before saving.

The file is parsed in the browser. The authenticated loopback service stores only normalized settings for this user, outside the project. It checks the prior revision before replacing the gallery. If another window saved first, reopen Appearance to see its changes. A damaged gallery is left untouched. Embedded conversations use their host's theme and have no access to the local gallery.

## Navigate a diagram

If there is no diagram, start in **Architecture**. Choose a file to see its connections and inspect its contents. Up to four code files and four documents show approved purposes when available. A plus sign on a count means more connections exist. The sample cannot establish your system boundaries.

Choose **Ask your agent for a diagram** and **Copy request**. Paste it into the coding conversation for this checkout. The request asks for the system, its main components and one flow down to the implementation. Only the instruction is copied. The Center sends nothing and starts no agent. An assigned agent can [inspect and publish a proposal](agent-integration.md#recover-and-submit-an-architecture-review) while you keep the window open. Check the project root and ignore rules if no files appear. An invalid catalog needs a correction in `atlas.architecture.json`. Existing proposals remain available.

**Architecture** opens the agent's proposed components when available. The diagram shows the responsibilities and connections the agent named. A proposal can cover a single workflow. The card, Outline, preview and details use the same proposed name. The agent list, graph and approvals use the project label shown in the selector. **Current** means ProjectAtlas has verified the checkout. The agent’s interpretation can still be incomplete. The scope and evidence in Details tell you what the model covers. Use **Diagram type** to switch between Components and the diagrams in the repository catalog. A small screen or a long list uses a dropdown. System, Flow, Sequence, Types and Platform appear when the project supplies those views. Each title identifies the scope. For instance, a sequence diagram may describe just one operation.

Use **Outline** to search a component name, parent path or source path, including closed branches. In System, Flow, Sequence, Types and Platform, the outline lists the objects in the selected diagram. If a level contains a single component and no connections, its card shows the source path and evidence status. Select a name to locate it on the canvas. For a component with children, double-click or choose **Open** in Details. Enter selects the focused component. Press Enter again to open its children. **Back** returns to the parent level. **All levels** includes the other components in the proposal. Opening source is a separate action.

The Center reads up to 512 proposal titles and boundaries for the outline. Larger models use subject pages and show a notice. Each diagram page includes up to 16 selected subjects plus any missing endpoints of its connections. The Center checks the selected subjects against the current checkout before displaying their evidence. Sharing still requires a separate grant.

A closed component keeps its internal connections inside. Open it to see those connections. A card marked **Parent**, **In** another component or **Related component** supplies context for a link. You can inspect its source or follow an agent there. Select it in **Outline** to visit its own level.

In **Components**, use the chevron or scroll up over a component to open its children. Scroll down over a component to go back one level. The diagram waits for the next gesture before opening another layer. Scrolling over empty space leaves the diagram still. In a flat diagram the wheel magnifies the item under the pointer. Drag the background to pan. Use **Fit** to see the entire diagram. In a narrow tab, a wide diagram opens at a readable scale and may extend beyond the pane. Widening the tab adjusts the scale automatically. After you pan or zoom, choose **Fit** to resume automatic fitting. Use **Find in diagram** to search components, file paths or connections. Press Enter to focus the first match and pause Follow. With the diagram focused, use + and − to zoom, the arrow keys to scroll and 0 to fit. Browser zoom shortcuts remain available.

Hover or focus a component to trace its connections. Select it to keep its name in the path and its mint outline on the diagram. A count shows how many agents have a confirmed location there. A collapsed parent includes work in its children. Double-click a component marked ↗ to open its linked diagram, or use the corresponding button in Details. Back restores the prior selection and camera. Use **Hide details** to give the diagram more room. **Show details** restores the inspector without resetting a manual zoom or pan. A single click on a component that opens another level keeps the canvas still for the second click. Use **Show details** to inspect it. Live updates leave a collapsed panel closed.

Select an agent and choose **Follow agent**. A blue ring tracks its location while the inspector stays on your selection. Choose **Following** to return to the previous camera position. Pan, scroll, zoom or select a component to take control from the current position. Follow pauses on stale activity. A file report must match exactly one component’s primary source in the complete outline. The diagram withholds the marker when the match is ambiguous or coverage is incomplete.

The repository file supplies the design intent for the current branch. ProjectAtlas indexes it like other saved text. A new graph or purpose revision triggers a check of the catalog bytes against the indexed hash. Tabs reuse the resolved catalog until that revision changes. Moving an agent does not rewrite the catalog.

## Explore a local graph

**Code & Docs Graph** starts in **Network**. Each point represents a file. Lines connect files through resolved indexed relationships. Dashed lines link documentation. An empty circle means the file has no visible connections in this sample. Choose a group to focus on its files. The read-only `--graph-only` browser starts with search and offers **Network** after discovery.

Choose **Neighbors** to size points by their number of distinct neighbors. **PageRank** follows the direction of links. Repeated occurrences between the same two files carry no extra votes. Both measures and connected groups describe the returned sample before visual filtering. The overview samples up to 96 links per relationship type and displays at most 96 files and 192 logical relationships. A partial result can omit files, links or locations. It cannot establish that a file is unused.

Open **Agents** and select an assignment to track its current file. Activity stays visible while **Follow agent** is off. Turn it on to keep that agent in view without replacing the evidence you selected. A manual pan or zoom stops following. The camera pauses when the file is outside this view or the checkout needs verification. A reported symbol must match a verified declaration in the architecture catalog.

Drag to pan or choose **3D** and drag to orbit. Use the arrow keys while a point has focus. Scroll to zoom, or use **+**, **−** and **Fit**. Choose **List view** to inspect file names and directed links without moving the camera. **Filter list** narrows the current results. Sort by source, target or relation. In large lists, **Next results** shows more loaded rows. **Next page** in a local graph requests more evidence from Atlas. Select a link to inspect its available source locations. Double-click a file or press Shift+Enter to explore its connections. A single click selects it. **Show details** opens the inspector without changing the selection. Use **Back** to return to the network.

Double-click a file in Network or a declaration in Dependencies to open **Focus**. Shift+Enter does the same from the keyboard. Choose **Filters** to set direction, relationship, exact symbol and depth. The button summarizes the applied filters when the controls close. A return arrow points to an existing node. Select either direction to inspect its own source locations. Follow up to four hops from the centered selection. Hollow points in Focus mark unresolved, ambiguous or external targets. Inspect a point for the exact reason. In Network, a hollow point means the file has no links in the displayed sample. The viewer reads one bounded batch per hop and stops early on broad results. Use **Next page** to continue. Switch to **Dependencies** for a directed layout or **List view** for individual links. **Auto arrows** shows direction for the current focus and for every dependency. Hiding arrows keeps the direction in the evidence.

The local graph opens with your selection in view. When several direct connections share a type, one label describes the group. Each unresolved reference keeps its own status. Hover or tab to an arrow to highlight its endpoints. Select the arrow to inspect the individual connection. **Next page** loads another bounded set of results on request.

Search for a path or purpose, select a result and choose a direction and depth. Select an edge to inspect its evidence and occurrence. Select a symbol to open its declaration. Use **Documentation backlinks** to find authored links to a file. Choose **List view** for a linear reading order. An empty page with a continuation can still have later matches. A node limit can end a partial traversal. Narrow the request or use **Back** to return to a previous page.

Choose **Presets** to name a view or return to saved filters, arrow settings and layout. Open a file before using a local preset. Presets follow your user profile across restarts. They omit search terms, paths and individual group names. The **Unconnected in view** filter can be saved.

Choose **Map dependencies** for a source-derived architecture view. It uses a bounded outbound graph page, shows resolution and coverage, and rechecks the selected target after a publication. **Open code and docs** follows the exact selected file or symbol.

Select **Find communities** on a file or symbol to see candidate groups from the current two-hop neighborhood. A group describes the admitted relationships in this checkout. It does not establish architectural ownership. Incomplete evidence or a failure to converge leaves membership unavailable. Choose a member to inspect its graph, then use **Back** to return to the analysis.

## Author a diagram

Commit [atlas.architecture.json](../atlas.architecture.json) at the checkout root. The current version is 1. Set `root_view` to an ID in `views`. Each view has an ID, title, kind, elements and edges. Supported kinds are `landscape`, `system`, `flow`, `sequence`, `class` and `platform`. Sequence messages follow edge order. Each element has an ID and label. Edges address local element IDs through `from` and `to`. Set `opens_view` to drill into another diagram. Optional `explanation` fields supply purpose, responsibility, a design decision, a local specification and a pinned GitHub reference. The reference describes the author’s chosen baseline. The checkout revision appears separately.

Choose **Find** to browse the diagram as a list. Expand **Diagram key** to see how to read its lines. Filter by **Connections** and choose a result to inspect it. Labels describe intent. The evidence tells you what the checkout could verify.

| View | Edge `kind` | Meaning |
| --- | --- | --- |
| System, Flow and Landscape | omit or use `call` | A solid arrow points to the destination, including for HTTP. |
| System, Flow, Landscape and Types | `dependency` | A dashed open arrow points to the contract. |
| System, Flow, Landscape and Types | `association` | A dotted line links related items without implying direction. |
| Sequence | `request`, `return`, `async` | A filled arrow starts a synchronous call. A dashed open arrow returns the result. A solid open arrow sends an asynchronous message. Order follows the catalog. An omitted kind means request. |
| Types | `implements`, `generalization` | A hollow triangle points to the trait or interface on a dashed line, or to the base type on a solid line. |

Unknown kinds use a generic directed link. Name the action in `label`. The words in the label never select the line or arrow style.

Use a repository-relative `source.path` and, for declarations, a `symbol` and optional `kind`. A named declaration must resolve uniquely. Unqualified activity also requires a unique name in the indexed file. A missing or ambiguous binding remains visible without a live marker. Class members and authored connections describe intent. Use the source and graph inspector to verify behavior.

The viewer admits at most 16 views, 50 elements and 100 edges per view, 100 selectors over 64 files, and a 128 KiB catalog. A source-derived diagram or local dependency page has at most 24 rows and the request has a 256 KiB output ceiling. See the [performance protocol](design/architecture-steering/performance.md) for acceptance workloads and the remaining measurements.

For infrastructure, bind `source.resource` to the exact static address, such as `module.cluster`, `kubernetes_storage_class_v1.atlas`, `Deployment/architecture-demo/atlas` or `StorageClass/atlas-storage`. The current reader recognizes a limited literal subset of Terraform and Kubernetes YAML. It checks declared mounts, explicit storage classes and nonempty Service selectors against workloads in the same namespace. It leaves unsupported expressions, external modules and missing targets unresolved. It never runs providers, reads Terraform state or queries a live cluster. Runtime health is unavailable.

## Connect a cooperating agent host

The [Node adapter](../plugins/projectatlas/scripts/center-host.cjs) uses built-in modules. The caller supplies the absolute native executable and checkout, registers active Memory Atlas assignments through the existing [agent workflow](agent-integration.md), and passes each exact target and current revision to the parent. Use private host IPC for the returned binding. Keep the host key, steering key and recipient bindings out of logs, prompts, command arguments and repository files.

```js
import adapter from "./plugins/projectatlas/scripts/center-host.cjs";
const {startCenter, recipient} = adapter;
const center = await startCenter({executable, cwd, worktrees: ["feature"]});
const lane = await center.admit(target, revision, 1);
await lane.observe({
  sequence: 1, status: "active", current: "Review the reader",
  file: "reader.ts", symbol: "read", open: ["Verify the return value"],
  branch: "feature", check: {name: "Reader tests", passed: false},
  blocker: "The empty input test fails"
});
```

Open `center.url` in a trusted local browser. Give only the architect the value of `await center.steering()`. Send only `lane.binding` over the private channel to its assigned recipient. The child constructs `recipient(binding)` and can self-report with `report(event)`. Host observations and self-reports share a strictly increasing positive sequence number per admission. Report current work only while confirmed by the host or participant. Activity becomes stale after 15 seconds without confirmation. Use `idle` or `disconnected` without a current task when appropriate. New admissions rotate the recipient capability. Revise or end the assignment through Memory Atlas when ownership changes.

A cooperating child calls `claim()` to retrieve a queued note, `receipt(note.id)` to confirm delivery and `acknowledge(note.id)` when the recipient explicitly acknowledges it. A failed request supplies no proof of delivery. Use **Check receipt** for an uncertain send. A repeated claim returns the same unacknowledged note. Each inbox holds at most 128 entries for five minutes in process memory. Closing the service discards pending directions. Call `await center.close()` when the parent finishes. A host without an inbox integration can use **Copy handoff**.

### Answer a question from the map

Hover, focus or tap a component or connection for a preview from saved evidence. On touch, choose **Select** for details or **Explain** to ask a question. Nothing goes to an agent until you choose a recipient, check the question and send it. You can also copy the question to the host yourself. The agent can inspect the selected component, connection or diagram in the same checkout.

An admitted host passes only its recipient binding in `PROJECTATLAS_CENTER_BINDING`. At an appropriate checkpoint, run `atlas --format json center inbox`. Check the returned ID, assignment, target, question and revision against your checkout. A claim can return the same request until you acknowledge it. Confirm delivery and acknowledgment separately through `atlas center inbox --input -` with one JSON object per call. Replace the example ID with the returned ID.

```json
{"action":"receipt","id":"<id>"}
```

```json
{"action":"ack","id":"<id>"}
```

For a draft with a `question`, read the approved evidence. Use the same ID and exact source to answer. Use null for a question without a bound source. Explain important uncertainties. For example, an author’s reason for a decision needs independent documentation.

```json
{
  "action": "answer",
  "id": "<id>",
  "answer": {
    "source": "reader.ts",
    "observations": "The reader passes the current document to the parser.",
    "intent": "The parser contract requires a complete document.",
    "interpretation": "Using a single reader keeps encoding decisions in one place.",
    "unknowns": "No decision records why streaming was ruled out."
  }
}
```

Return `{"action":"fail","id":"<id>"}` if you cannot answer. An identical reply is safe to retry. An explanation grants no permission to edit, publish rationale or resolve a finding. Recheck the request after a disconnect. A changed assignment or source revision requires a new question. Questions and replies expire with the private session or after five minutes, whichever comes first.

![Local Linux review with the parent and child on different verified declarations after the child acknowledged the instruction](design/architecture-steering/local-host-review.png)

In this Linux development run, the parent and a Terra High reviewer used separate processes and a one-use private pipe. The child claimed a note, confirmed receipt, acknowledged it explicitly and reported a second task. The browser displayed both transitions and the changed task. The fixture used the actual adapter source in an isolated checkout. Installed-platform acceptance is tracked separately.

### Review and apply a finding

In Architecture Monitor, expand a current finding and choose **Review proposal**. The same action is available on the affected component or connection. Check the worktree, revision, trade-offs, evidence and tests. Edit the change and choose a recipient. Enter the host’s steering key, choose **Review request** and then **Apply**. Editing the instruction or recipient requires a new preview. If no compatible agent is connected, **Copy draft** keeps the handoff under your control.

If the Center is checking a source change, leave the proposal open. It keeps the draft and key in this window. A paused review resumes only when the same model returns. A failed preview needs another click. If the evidence changed, copy any notes you want to keep and reopen the proposal. If you already pressed **Apply** and lost the reply, choose **Check delivery** before taking another action.

The host must explicitly support single-use starts. Admit the assignment with `center.admit(target, revision, slot, {apply:true})`. A regular admission can still receive questions. It cannot pick up an approved change. Use `recipient(binding).apply` in the admitted process.

1. Call `claim()` at a safe checkpoint. Inspect the proposal and its `receipt.approval`. Treat the instruction as reviewable input. Check it against the current evidence, assignment and host permissions.
2. Pass that approval to `receipt(approval)` after delivery and `acknowledge(approval)` after accepting the request. The operator can still cancel.
3. Call `start(approval)` immediately before the action. Proceed only on `permit: true`, once and within the host's own approval controls. Never infer permission from a prior start, a timeout or a delivery receipt.
4. Publish the changed source, run the checks and call `report(approval)`. Use `fail(approval)` only for confirmed failure. The [review workflow](#review-a-component-or-relationship) still requires current assessment, acceptance and verified tests. The supervising host links the passing verification with `center.verifyApply(approval, verified.revision, slot)`.

For the recipient CLI, send one JSON object per call to `atlas --format json center inbox --input -`. Begin with `{"apply":true,"action":"claim"}`. Keep `apply` true. For `receipt`, `ack`, `start`, `report` or `fail`, also pass `id` from `approval.apply_id` and the matching `digest` from that approval. Keep the host-issued binding private.

**Check delivery** reads the latest receipt. Across a restart the receipt retains the ID, assignment, scope revision, fingerprint and progress. Private text and delivery credentials expire. If a start has no confirmed outcome, check with the host. A reconnected recipient can report the same ID and digest under its original assignment. Never rerun a change to find out if it happened. Only confirm failure after reconciling with the host. See the [delivery sequence](../openspec/changes/deliver-live-atlasarchitect-steering/design.md#steering-delivery-and-verification) and [two-window walkthrough](design/architecture-steering/check_apply.cjs).

### Follow a published handoff

In **Agents & Tasks**, select an assignment and choose **Show published handoff**. Only this open detail subscribes to the agent’s public summary. Replacements and withdrawals update the panel independently of task or source changes. The panel hides unconfirmed text after a failed check, when you close the details panel, when the tab is hidden or when confirmation expires. Returning to the panel verifies the publication again. A new assignment requires a new selection. Choose **Hide published handoff** to stop checking.

## Read earlier architecture changes

Open **History** in Architecture to see recorded proposals, revisions, reviews, checks and retirements for this checkout. Select a revision to see who made the change and which names, parent components and directed connections were recorded then. Decisions and checks identify the role responsible. Agent changes show the agent name without its assignment. For a change or removal, **Before** shows the earlier name and location or link direction. An earlier decision belongs to that proposal only.

Move the slider to inspect a revision on the current page. **Play page** advances toward newer revisions. At the newest revision it starts from the oldest one on the page. Pause at any time. A gap prevents automatic playback. Use **Older changes** for earlier events and **More components** for larger models. **Return to Live** restores the live diagram. A history read cannot change a review, run tests or contact an agent.

The index number identifies the publication used for a change. **Evidence matches this index** means the cited files and their approved purposes still match. Changes and missing files have separate labels. Older entries may have no comparison or say **Original index unknown**. History keeps the recorded model even if the files disappear. It cannot reconstruct old files or running services. Sharing a selection excludes checkout history.

Where available, the branch, short commit and Git change status describe the checkout observed before the write. Git status excludes submodules. A switch of branch or detached commit can begin a new period in Monitor. History stays on your chosen revision while it refreshes. See [how History compares evidence](../openspec/changes/deliver-live-atlasarchitect-steering/design.md#recorded-architecture-and-source-evidence).

To limit stored source metadata, preview `atlas architecture compact --keep-days 90`. You can also use `--max-bytes` alone or with the age limit. Review the range and bytes. To confirm, repeat the same command with `--apply --preview-token <preview_token>`. Preview again if the checkout changed or `more` is true. Each batch removes metadata from at most 512 older revisions and keeps the newest publication. This permanently removes those source comparisons and Git observations. Earlier components, decisions and receipts remain readable.

## Read Architecture Monitor

Open **Architecture Monitor** to see findings for this checkout. Only a reviewer who explicitly reports a problem starts a finding. **Unchecked** means there is no classified assessment of that topic. Older reports without a classification stay visible as unclassified. Neither implies a clean bill of health.

Choose a topic or open **Filters** to narrow the results. A single finding can affect several topics. The headline counts each subject once. Open **Check details** to replace the topic bars with a table of coverage, impact, confidence and last check times. Select a topic in either view with Enter. The Monitor announces the filtered count and keeps focus on your selection. **Opportunities** lists the evidence behind the count. Expand a finding to compare the recommendation with alternatives. Use **Show in architecture** to inspect the component or connection and **Back to finding** to return.

Choose **Learn** for design choices an agent has explained in this checkout. **Observed use** lists current assessments and links back to the component or connection. The same list is available with `atlas architecture monitor --status observed`. A changed or missing source takes an observation off this list until a new review. Teaching examples cover construction rules, validation across services and deployment readiness. They never enter your project’s history or counts.

**Discuss** opens a private question about the selected assessment. Inspect the evidence, edit the question and choose a recipient or copy it to your host. A discussion grants no permission to change code. **Back to Learn** restores your place, including open examples. **Back to findings** restores your previous filters.

To check a possible unused declaration, open **Code & Docs Graph**, select the declaration and choose **Check usage in Monitor** in its details. The live **Dead code** topic shows the result above the charts. This check covers one exact declaration across all indexed relation families, even if the graph shows only one type of link.

- **Candidate** means a private declaration has no trusted incoming reference in the checked scope. Ask an agent to check external callers, registration, runtime dispatch and tests before suggesting removal.
- **Inconclusive** means the available evidence cannot rule out a use.
- **No candidate** includes exports and declarations with a known use.

The check runs on request and expires when the checkout or index changes. Only a separate assessment changes the finding count or history.

Each step on the line represents a recorded change. A failed check leaves the finding open. Only a successful verification after acceptance counts as a fix. Dismissals and exceptions have separate labels. Choose a point for a read-only snapshot, or open **Change table** and choose its revision by keyboard. Close the table to show the chart again. **Return to Live** restores the latest results. A live status filter hides the trend because earlier reports cannot establish today's review status.

The local view checks up to 64 assessed subjects, returns eight findings per page and reads the last 129 review changes. Earlier records, retirement and a branch change can shorten the comparable period. After a break, existing findings stay visible. The trend resumes at a new baseline once the affected subjects have been reassessed. Partial coverage hides the line and disables historical drill-down. An unavailable source never counts as a verified fix. A shared selection gives no access to the Monitor.

## Review a component or relationship

The diagram can start from an agent proposal even when the checkout has no prepared catalog. For example, an agent can cite an Orders caller, a Payments handler, the request contract and both test files. The agent explains why those references describe a payment boundary. Rust checks the paths, assignment and evidence revision. A matching name alone cannot establish that the services communicate.

Select the proposal to inspect the scope and prior judgments. After a relevant edit, the previous assessment remains available for comparison. An accepted exception stays in the history. A failed check leaves the concern open. A verified result requires both an explicit decision and successful checks covering the accepted scope.

In a paired session, choose **Review with host**, check the checkout and subject, then **Share this review**. The parent matches the request in `center.reviews(slot)` and grants that window an agent session, architect or verifier role. The agent claims the review before assessing it. The architect can accept, request a correction, defer, dismiss or record an exception with a reason. The verifier reports which tests actually ran and their outcome. A draft stays in the window until confirmation. A changed revision requires a fresh inspection.

The [Orders and Payments walkthrough](design/architecture-steering/check_reviews.cjs) exercises both the local commands and the paired calls. For work with the Center closed, follow [architecture review in the agent guide](agent-integration.md#recover-and-submit-an-architecture-review).

### Share a selection with one agent

Select **Share selection** on a proposal. Check **Allow one highlight in this window** if the agent may point to it. A component with visible connections also offers **Highlight target**. Choosing a connection shares its endpoints, status and first source path alongside the component. Only that connection can be highlighted. Both proposals need current evidence and must be within the agent’s assignment.

Choose **Share selection now**. Compare the window ID, checkout, subject, revision and any selected connection with the host request before approving it. Leave the window visible. **Stop sharing** ends access. Changing the selection, checkout or model also ends sharing. A lost connection can leave the last grant active for up to three seconds after the last check-in. Share again after five minutes.

The parent finds the matching request in `await center.reviews(slot)`. For the assigned, active recipient it can call `await center.grant(window, {role: "guide", session: lane.binding.session, navigate: false})`. Allow `navigate: true` only with the user's explicit consent in that window. Pass the JSON encoding of `lane.binding` privately as `PROJECTATLAS_CENTER_BINDING` to the approved child process only. Keep the parent and browser credentials separate. The full public window ID identifies the request. It grants no access by itself.

In the admitted checkout run `atlas --format json center context --session <window>`. Check the returned project, generation, model and selection. When highlighting is allowed, take `subject` and `revision` from `connection` if present, otherwise from `selection`. Send these fields, a fresh `request_id` and the returned `model` as JSON to `atlas --format json center navigate --session <window> --input -`. Wait for `rendered: true` before reporting success. Retry the same request if its status is uncertain. Other windows keep their selection and camera. A guide cannot assess, accept or verify a review.

An MCP Apps host can launch `atlas center embed --session <window>` over stdio with the same private grant. `atlas_center_show` loads the selected proposal in the shared renderer. The app rechecks permission through `atlas_center_context`. The same one-highlight limit applies to `atlas_center_navigate`. This server exposes no checkout picker, general repository tools, review history or unsent draft. An unavailable Center requires a fresh check of the checkout and permission. It never opens a replacement window.

## Follow task progress

In **Agents & Tasks**, filter by worktree or agent. **Include subtasks** follows confirmed parent assignments. **Reset** returns to everyone. In Architecture, select an agent and open its task to see the same details. Use **Show in architecture** to return to a confirmed component.

Each report replaces the previous one. The branch, blocker and last check are optional and have the same source and age as the activity. A reported pass does not verify a fix. Keep the complete event within 2,048 bytes and include only information the agent intends to share.

Expand **Task progress** and choose **Open checklist** to inspect the saved file. Assigned and overall counts come from the selected checkout's indexed OpenSpec checklist. Expand the other tasks for context. A checkbox never accepts an architecture decision. A missing, ambiguous or incomplete source stays visible.

GitHub access is optional. A parent can supply `readIssue: adapter.githubIssues(token)` to `startCenter` using its own read credential, or omit the token for a public issue. Keep that credential private. The assignment must explicitly name the repository and issue. For mirror comparison, the top-level `repository` object in `openspec/issue-map.json` must identify the same `owner` and `name`. Existing unqualified maps still supply local progress.

1. Choose **Connect** for the issue. The parent inspects `center.tracker.windows(slot)` and approves only the intended window and issue with `center.tracker.grant(window, slot)`.
2. Authorized views share a conditional read within the same host session. Visible views check about once a minute. **Refresh issue** honors server delays. If a local check interrupts the request before it reaches the queue, the same open panel tries once more. An unconfirmed request leaves the previous check time visible. A failed request retains the last confirmed state and backs off up to five minutes, or longer if requested. A permission refusal removes cached issue details.
3. Use **Disconnect** or `center.tracker.revoke(window, slot)` to withdraw access. A hidden or closed reader stops renewing requests. Approval expires after five minutes. Neither source writes to the other.

### Live tasks and Task Monitor

The [RC2 task design](../openspec/changes/measure-agent-task-progress-and-outcomes/design.md) calls for two distinct ways to inspect work. **Architecture** keeps a selected agent’s live task list beside Follow. **Agents & Tasks** keeps the all-agent overview and opens **Task Monitor** separately for history, timing and model comparisons. The diagram shows the planned data flow. Code & Docs Graph remains independent.

```mermaid
flowchart TD
    Plan["Shared host plan"] --> Join["Rust assignment and task service"]
    Spec["Indexed OpenSpec"] --> Join
    Issue["Approved GitHub issue"] --> Join
    Join -->|Validated changes| Store["Checkout SQLite history"]
    Store -->|Scoped outcomes| Read["Rust task projection"]
    Join -->|Current work| Read
    Read --> List["Shared task list"]
    List --> Arch["Architecture · Tasks beside Follow"]
    List --> Agents["Agents and Tasks · selected agent"]
    Read --> Monitor["Agents and Tasks · Task Monitor"]
    Read --> CLI["Headless CLI"]
```

## Repeat the browser checks

Use a native candidate, Node and a checkout containing the matching catalog and plugin. Install the locked Playwright dependency and Chromium shell in the test directory. Export `PROJECTATLAS_NATIVE` with the absolute path of the installed `projectatlas` or `projectatlas.exe` file. Use the physical path to the runtime. Each check launches the fixed filename in that directory only if the expected path matches. The density, graph, recovery and fanout checks accept an optional `--screenshot` output path. Use a directory for density. Run these checks from the repository root in Bash.

```bash
set -e
(
  cd docs/design/architecture-steering
  npm ci --ignore-scripts --no-audit --no-fund
  npm run install-browser
  node check_process.cjs
)
(
  suite="$PWD/docs/design/architecture-steering"
  cd -P -- "$(dirname "${PROJECTATLAS_NATIVE:?select an installed runtime}")"
  for check in browser_exit camera density workspace reviews apply worktrees recovery platform graph heartbeat handoff
  do
    node "$suite/check_$check.cjs"
  done
  node "$suite/check_fanout.cjs" --graph-only
)
```

To test the installer path after that setup, run `PROJECTATLAS_TEST_CENTER_BROWSER=1 cargo test --locked -p projectatlas-cli plugin_installer_writes_real_harness_configs --test e2e_delivery`. The test selects the native executable from the generated host configuration and runs the same browser checks. Release rehearsal runs those checks from the packaged CLI contract against the digest-verified executable on each platform. The installer process supervisor gives each check three minutes and retires its process group or Windows job on exit. The staged npm check also exercises the local server with the materialized executable. These checks cover automated fixture actors. Verify live host delivery separately with a real parent and child.

These checks create disposable checkouts. The camera test copies the real ProjectAtlas catalog and exercises its layout without depending on the working index. The workspace and worktree tests use small source fixtures to verify exact bindings, remapping and assignment isolation. Keep installed-runtime walkthroughs and resource measurements separate.

## Workspace design references

These workspace views show sample data from the clickable local design prototype. The independent screenshots describe layout and interaction intent. Packaged verification uses live task, source, telemetry, and steering evidence.

### Overview

![Agent overview with clickable rows, current tasks, worktrees and an open-task inspector](design/architecture-steering/workspace-overview.png)

### Architecture

![System architecture with a diagram switcher, active work and a linked platform boundary](design/architecture-steering/workspace-architecture.png)

<details>
<summary>Flow, UML, and platform views</summary>

![Checkpoint write flow with the currently active revision check highlighted](design/architecture-steering/workspace-architecture-flow.png)

![UML view with the matching storage boundary highlighted](design/architecture-steering/workspace-architecture-uml.png)

![Platform view linking Terraform infrastructure to Kubernetes resources and declaring its evidence scope](design/architecture-steering/workspace-architecture-platform.png)

</details>

### Code & Docs Graph

![Focused code and documentation graph with content filters, local depth, and clickable documentation backlinks](design/architecture-steering/workspace-code-docs.png)

### Token Savings

Start with the seven most recent UTC dates or choose 30 days. **Exact checkout** reads only the selected ledger. **Repository** synchronizes registered checkouts from the control window. A missing checkout leaves its retained totals visible and the sync status identifies the gap. A blank date has no retained record. It does not prove that the agent was idle.

**Estimated tokens avoided** uses the same policy as the terminal dashboard. The report counts changes to a running baseline during those dates. An earlier lookup can affect the result. Folder navigation uses the share shown under Savings composition and charges the full Atlas response. The headline can be negative. A large modeled folder walk can outweigh many measured file reads. These estimates cannot establish provider charges or attribute usage to an individual agent.

**Daily trend** shows gross values before deduplication. Use Saved, Rate or Calls and choose a date to inspect its baseline, response, categories and confidence. The table gives the same values. A negative bar means extra tokens. A single net bar replaces the stack when contributions have opposite signs. The source bars allocate the adjusted estimate across categories for the whole range. Use **All time** for lifetime totals and the grouped reports to inspect older retained periods.

![Worktree token-savings estimates, timeline, observed compression and modeled navigation breakdown](design/architecture-steering/workspace-tokens.png)

The earlier [landscape](design/architecture-steering/enterprise-landscape.png), [system](design/architecture-steering/system-overview.png), [adapter flow](design/architecture-steering/component-detail.png), [shared checkpoint](design/architecture-steering/agent-checkpoint.png), and [graph](design/architecture-steering/code-graph.png) studies remain references for palette, scale, and detail hierarchy. Use the current visual references for navigation and view boundaries.

## Architecture navigation and activity

The app renders versioned structured views on its own interactive canvas. Mermaid remains an optional import format. The diagrams on this page document the design.

The current checkout verifies the agent proposal and any optional authored views. The Center overlays admitted activity, even when Follow is off. A file edit can make a review stale. Only an explicit checkpoint asks the agent for a new assessment. Task progress and token accounting have their own sources and revision checks.

```mermaid
flowchart TD
    Files["Saved files"] --> Index["Checkout index"]
    Index --> SQL["SQLite links"] --> Graph["Rust network and local graph"]
    Index --> Bind["Verify source references"]
    Catalog["Repository diagrams"] --> Bind
    Store["Proposals and reviews"] --> Bind
    Bind --> Map["Available diagrams and outline"]
    Host["Host reports"] --> Match["Match assignment and revision"]
    Memory["Active assignments"] --> Match
    Match --> Focus["Unique current focus"]
    Bind --> Focus
    Focus --> Map
    Map --> View["Window selection and camera"]
    Graph --> View
    Match --> Overview["Overview"]
    Tasks["OpenSpec and authorized GitHub reads"] --> Overview
    Usage["Worktree token ledger"] --> Savings["Token Savings"]
```

See the [review lifecycle](../openspec/changes/share-rust-review-and-freshness-services/design.md#architecture-diagrams) for publication, assessment, decisions and verification.

## Checkout verification and recovery

Open the underlined checkout status for the reason and the next step. **Reconciling** means the Center is checking the current files. A historical view cannot authorize a decision. A missing reply says nothing about whether a diagram catalog exists.

```mermaid
flowchart TD
    Event["File, policy or index notification"] --> Check["Check the checkout and saved evidence"]
    Check -->|Verified| Frame["Current view and scoped actions"]
    Check -->|Unverified| Pending["Keep previous view historical"]
    Pending -->|Still checking| Wait["Wait for a change or bounded retry"]
    Pending -->|Refresh required| Help["Explain the required refresh"]
    Wait --> Retry["Recheck before enabling actions"]
    Help -->|New publication| Retry
```

A parent folder notification can come from an unrelated write. The observer checks the parent binding before trusting the previous view again. An open request can wait for that check. This never renews evidence or approves an action. Source edits, root replacement and lost notifications still invalidate the previous observation.

The server holds at most two waiting requests for up to 1.6 seconds each. It wakes them when the status, verified view or activity changes. Extra tabs back off when a host repeatedly answers immediately. Hiding a tab cancels its request. Returning requires a fresh confirmation.

For **Refresh required**, run the suggested command in the affected checkout. `atlas watch --once` handles incremental changes. `atlas scan` performs a full refresh when the runtime requires one. For **Checkout changed**, reopen the intended checkout. Check `atlas root verify` and `atlas watch-status` if verification remains unavailable.

If a checkout starts rechecking while **Architect direction** is open, the dialog keeps your draft and pauses **Review draft** and **Send direction**. Review again when the same target is current. If the assignment or evidence changed, copy the draft and reopen the correct assignment. A lost send response requires **Check receipt**. The Center never repeats a send automatically.

In the standalone graph, a file search can retry once when verifying a newly published index takes the entire read deadline. If that also times out, select **Find current files** to try again. A new search cancels the previous one. Reads tied to a specific snapshot, source requests and decisions never use this retry.

## Interface language

A language change affects interface text and formatting. The same view continues to use the same project, selection and permissions.

```mermaid
flowchart TD
    Preference["Local choice or Automatic"] --> Locale["Match a registered language"]
    Host["Permitted host or browser preferences"] --> Locale
    Locale --> Messages["Bundled messages and locale formats"]
    English["English fallback"] --> Messages
    Messages --> Controls["Controls and accessible names"]
    Projection["Verified project data"] --> Values["Original names, evidence and agent text"]
    Controls --> Screen["Current view"]
    Values --> Screen
```

[Language behavior and release checks](../openspec/changes/localize-center-interface/design.md) apply to the Center, standalone graph and embedded views. The host can restrict preference storage. Project content keeps its original wording.

## Following live work in Architecture

Keep a compact list beside the diagram. Each agent row shows its task, checkout, last confirmed activity and location status. Two agents at the same component share a marker with a count that opens both names, tasks and verification times. The selected agent remains identifiable on the canvas. Select an agent in a different checkout to see that checkout’s diagram. Only Follow moves the camera automatically. A background refresh never changes the selected agent.

For example, a child is reviewing a file summary while the parent moves to another task. The child’s task can remain current even as a saved change makes its source link uncertain. A **Reconciling** checkout keeps earlier evidence historical until a **Current** publication is available. The inspector identifies the selected source or catalog link. If the declaration disappears, keep the authored component visible and mark its binding missing. Do not follow a same-named declaration in a sibling checkout.

## Explicit steering delivery

A note has one destination. The inspector shows the selected agent, assignment and worktree before sending. A recipient acknowledgment changes state only when it matches the submitted direction.

```mermaid
sequenceDiagram
    actor Architect
    participant Viewer
    participant ProjectAtlas
    participant Inbox as Local inbox
    participant Agent as Bound recipient
    Architect->>Viewer: Preview direction for selected agent
    Viewer->>ProjectAtlas: Submit exact scope and request ID
    ProjectAtlas->>Inbox: Validate assignment and enqueue
    Agent->>Inbox: Request direction using bound identity
    alt Assignment and target are still current
        Inbox->>Inbox: Revalidate and commit first claim atomically
        Inbox-->>Agent: Return one direction ID and note
        alt Recipient confirms receipt
            Agent->>Inbox: Confirm receipt of the direction ID
            Inbox-->>ProjectAtlas: Record delivery
            Agent->>Inbox: Acknowledge the direction ID
            Inbox-->>ProjectAtlas: Record recipient acknowledgment
            ProjectAtlas-->>Viewer: Show acknowledgment
        else Receipt does not arrive
            Inbox-->>ProjectAtlas: Leave delivery unconfirmed
            ProjectAtlas-->>Viewer: Show unconfirmed delivery
            Agent->>Inbox: Retrieve the same direction ID
        end
    else Destination changed or became unavailable
        Inbox-->>ProjectAtlas: Refuse handoff
        ProjectAtlas-->>Viewer: Preserve draft and provide recovery
    end
```

## Browser acceptance fixture

The [structured browser fixture](design/architecture-steering/browser-fixture.json) records the view IDs, drill-down links and source selector the browser tests should load. Its data describes the test setup. The [repository catalog](../atlas.architecture.json) shows the supported input format. The diagrams below show the same views for design review.

Run the [native mapping check](design/architecture-steering/check_live_mapping.py) with a candidate executable and an existing local scratch directory. It creates two temporary Git worktrees at the same commit with different saved imports. It checks project identity, a changed dependency, an unchanged sibling, an identical save and a target rename and restoration without editing the importer. This covers the graph inputs only. The live browser checks below still require the installed viewer.

```bash
python3 docs/design/architecture-steering/check_live_mapping.py "$ATLAS_RUNTIME" "$SCRATCH_PARENT"
```

Run the source checks in two isolated ProjectAtlas checkouts. Open the first at the fixture's base revision. In the second, rename the `FileSummaryReport` declaration and its references to `RenamedFileSummaryReport`, commit the fixture change, and capture that checkout's revision before loading the same views. Bind source resolution to each checkout individually. The first should resolve `FileSummaryReport`. The second should report it missing.

### Application landscape

Select **ProjectAtlas** to open the system view. **Agent host** represents the application running the agents. **Worktree** represents the exact checkout each accepted request selects.

```mermaid
flowchart LR
    Host["Agent host"] --> Atlas["ProjectAtlas"]
    Atlas --> Worktree["Active worktree"]
```

### ProjectAtlas system

Select **Local MCP reader** to open the request flow. The CLI and MCP can both read the selected checkout. The request flow follows the stdio MCP route.

```mermaid
flowchart LR
    Agent["Coding agent"] --> Cli["Atlas CLI"]
    Agent --> Reader["Local MCP reader"]
    Cli --> Checkout["Selected checkout and local index"]
    Reader --> Checkout
```

### File summary flow

Select **Build file summary** to open the sequence view. The refusal branch stays visible in the flow alongside the successful route.

```mermaid
flowchart LR
    Request["File summary request"] --> Resolve["Resolve checkout and file"]
    Resolve --> Ready{"Target admitted and index current?"}
    Ready -->|Yes| Build["Build file summary"]
    Ready -->|No| Refusal["Report refusal and recovery"]
    Build --> Reply["Return TOON response"]
```

### File summary sequence

Select the report return message to inspect the type view. Check that the canvas preserves participant order, message direction and return arrows.

```mermaid
sequenceDiagram
    participant Agent
    participant Reader as Local MCP reader
    participant Summary as Summary service
    Agent->>Reader: Request a file summary for the selected checkout
    Reader->>Reader: Resolve the target and read current source
    Reader->>Summary: Build the selected file summary
    Summary-->>Reader: Return FileSummaryReport
    Reader-->>Agent: Return TOON response
```

### File summary types

Open `FileSummaryReport` at its declaration in [`crates/projectatlas-service/src/lib.rs`](../crates/projectatlas-service/src/lib.rs). The class view shows selected Rust fields and a usage relationship. The inspector explains that the MCP adapter resolves the request, delegates summary construction to the service, and renders the report for the agent.

```mermaid
classDiagram
    ProjectAtlasMcpServer ..> FileSummaryReport : renders
    class ProjectAtlasMcpServer {
        atlas_file_summary_response()
    }
    class FileSummaryReport {
        +String file_path
        +String source_status
        +usize symbol_count
    }
```

### Interaction checks

| Action | Expected result |
| --- | --- |
| Open the landscape, follow the linked views to `FileSummaryReport`, then go Back | The source opens on the pinned revision and exact symbol. Back restores the previous selection and zoom. |
| Switch to the second registered fixture checkout and open the same type | The authored type remains visible. Show the binding as unverified while the source check is pending, then report that the symbol is missing. Switching back to the first checkout restores the valid source binding. |
| Verify focus on the pinned checkout, hold a later source response and focus event, switch checkouts, then release both | The browser discards the old results. The historical item stays labeled and affected highlighting, Follow and steering stay unavailable until a matching assignment and verified source binding arrive. |
| Use the keyboard to select the same path from the canvas or its list | Both routes reach the same view and source. Focus stays on the selected item when the inspector opens. |
| Give a child agent the file summary assignment and report focus on the type | The system view marks **Local MCP reader** and the type view marks `FileSummaryReport`. The inspector shows the assignment revision and reported focus. A watcher edit in that checkout retains its own provenance. |
| Switch System, Flow, Sequence, Types and Platform | The selected checkout and agent carry across diagrams. Each view retains zoom and highlights only a verified linked target. |
| Open Platform from the system overview | Terraform modules and Kubernetes declarations open their exact sources. Declared and observed state carry separate evidence. An unresolved template or absent runtime feed stays visible. |
| Switch between the parent and child while the diagram is zoomed | The assignment and checkpoint change. The viewport stays fixed with Follow agent off. |
| Leave the viewer open in Follow agent while a real agent advances through multiple tasks and verified architecture locations | The current task, pending tasks, activity status and highlight update without clicks or a page reload. Turn Follow off and confirm data still advances while the camera stays put. Check source, documentation and token updates in their scoped views as evidence arrives. |
| Leave Architecture open with two agents on the same element and another in a sibling checkout. Change tasks without saving files. | Every row updates. Inspect both agents at the shared marker. Switch to the sibling and verify the source revision. Confirm no graph rebuild or camera jump from background activity. |
| Save an edit that changes a real dependency, then edit the catalog alone. Repeat a no-op save and publish from another process. | Verify the changed derived edge and its source, then the new binding. Confirm unchanged work is reused and another publisher is detected. Measure save-to-visible and task-to-highlight p50 and p95 separately. |
| Delay one refresh, save again, then exercise failure and recovery. | The older result cannot restore a stale highlight. Other checkouts advance. Record work counts, peak memory, database growth and recovery time with multiple tabs open. |
| Interrupt the live feed during that walkthrough and reconnect | The viewer shows when the data stopped advancing, then resumes from a verified snapshot for the same selected agent and checkout. Measure event-to-visible lag and recovery under concurrent activity. |
| Submit a note for the live child assignment and wait for its correlated response | The viewer distinguishes delivery from acknowledgment. Replaying the same request returns its recorded state. If the assignment changes before enqueue or after queueing but before first handoff, the viewer preserves the draft and the new assignee receives nothing. |

The source and keyboard checks use the pinned checkout and a local fixture revision. Exercise the live checks separately with a real parent and child in an installed supported host. Fixture activity can cover reconnect and rendering states without claiming host delivery.
