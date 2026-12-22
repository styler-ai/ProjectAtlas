## ADDED Requirements

### Requirement: Follow and steer coding agents in a live Architecture view

AtlasArchitect SHALL support evidence-backed architectural navigation, agent collaboration and reviewed steering using the V3 interaction model. Verify the [local commands](../../../migrate-local-atlas-workflows-to-cli/specs/atlas-cli-migration/spec.md), [host behavior](../../../connect-atlasarchitect-to-desktop-and-embedded-hosts/specs/atlasarchitect-hosts/spec.md) and [installed workflows](../../../verify-installed-rc2-architecture-workflows/specs/rc2-installed-evidence/spec.md) with the [acceptance cases](../../design.md#acceptance-criteria).

#### Scenario: Enter one level

- **WHEN** a reader opens a proposed component by double-click, the chevron, keyboard or a deliberate wheel gesture
- **THEN** advance exactly one meaningful layer. Accumulate small wheel deltas over the same component and require a new gesture before the next step. Reverse over a component or use Back to restore the parent, selection and camera. Keep the empty canvas and leaf components stable when scrolling inward. Preserve browser zoom shortcuts, explicit magnification controls and wheel magnification in flat diagrams. Open source only on explicit request.

#### Scenario: A connection crosses levels

- **WHEN** a relationship connects a component with its own implementation
- **THEN** show the relationship inside that branch, with the original endpoints and evidence. Keep it out of the collapsed component’s peer group. A finding on the link opens the level containing the deeper endpoint, in either direction.
- **AND** keep connected neighbors visible. Distinguish the parent and other contextual endpoints from direct children. Allow selection, source inspection and Follow on context. Only direct children offer inward navigation. Outline can locate a contextual endpoint among its peers. Keep the same behavior across pages and live updates. All levels retains the full set of connections.

#### Scenario: Choose a diagram at the current scope

- **WHEN** a checkout contains proposed components and a repository catalog, and the reader changes diagrams after a live refresh
- **THEN** offer the published views directly in Architecture. Use a labeled selector for narrow windows or long lists. Identify the actual scope of each diagram and distinguish repeated types by title. Transfer selection only through a unique verified match. Back restores the previous view and camera. Preserve keyboard focus on a surviving toolbar control during a live refresh of the same view. Escape closes the options menu and returns focus to its button. Omit unsupported views. In the local workspace, keep a searchable outline in each diagram. A flat diagram lists only its own objects. Keyboard selection identifies the same object in the diagram. When the outline closes on selection, transfer focus to the matching card even when another page must load. Reveal it without switching automatic sizing to manual or changing a manual zoom. A single isolated child shows its source reference and status without opening the inspector. At 420 px, keep the heading above the diagram controls. Show the entry and two complete siblings across at the initial readable zoom in a layered component flow. Show short action labels in full on links between rows and above a row of cards. Keep arrows visible between adjacent cards.

#### Scenario: Fit a diagram without losing the reader

- **WHEN** the reader opens the inspector, resizes the window, or switches between a dense diagram and a small one
- **THEN** fit the available space automatically while preserving legible labels and a visible target. Keep a manual camera until the reader chooses Fit. Preserve keyboard access, an explicit view of the entire diagram and browser zoom. Never interpret browser scroll adjustment during resize as a manual pan.

#### Scenario: Large outline

- **WHEN** a reader searches a collapsed 408-item hierarchy and a branch moves
- **THEN** reveal only the selected ancestry and immediate children, preserve stable selections and pins, and explain deleted or ambiguous nodes without flattening the tree. Use the same name across outline, breadcrumb, diagram, Architecture Monitor and agent context. When a current subject has an older assessment, keep the assessment revision, author and time visible in the expanded finding. Use the same topic names as the inspector. Show the parent path for repeated names. Opening details preserves the surrounding layout.

#### Scenario: First use without a prepared model

- **WHEN** a reader opens Architecture before an agent publishes any components
- **THEN** show sampled code and documentation with approved responsibilities and bounded connection counts. Open evidence without entering a filename. Offer a request that the reader can copy to an agent without sharing any files or starting a model. Ask the agent to use the project’s vocabulary and cite the system boundaries, components and one flow down to the implementation. Explain that ProjectAtlas checks the files while the agent interprets their role. Refresh the sample after a publication and reject stale reads. Distinguish missing, invalid and unavailable input. Explain recovery for an empty index. Keep a valid proposal accessible while the catalog needs repair.

#### Scenario: Independent applications

- **WHEN** two services communicate only by HTTP or the project has no catalog
- **THEN** show supported boundaries and directional evidence, distinguish proposed from accepted structure and unknowns, and reflect removed evidence without inventing calls or class nodes.

#### Scenario: An agent interprets the design

- **WHEN** an API contract changes but the imports stay the same
- **THEN** the assigned agent revisits the affected views and findings using source, decisions, contracts and tests. Distinguish intentional checks at both service boundaries from inconsistent behavior. Rust verifies references. With no agent show pending work and any last confirmed model without inventing a view or diagnosis.

#### Scenario: Correct the model in conversation

- **WHEN** an agent publishes an evidence-backed model and the reader corrects a mapping in the host conversation
- **THEN** show the model immediately and update the authorized mapping in both windows without moving the reader. Keep provenance and review state in the inspector. Do not put review labels on every card, require routine approvals or count proposals as findings in Architecture Monitor. Preserve a conflicting reviewed decision until an authorized change is confirmed.

#### Scenario: Point to a connection without changing the selection

- **WHEN** a reader selects a component and explicitly allows one connected relationship as the highlight target
- **THEN** check both revisions, evidence and assignment before sharing. Only the named relationship can be highlighted. Confirm it after rendering in the authorized window and keep the selection and cameras unchanged. Reject unrelated, expired or changed targets. Apply the same restrictions to the local CLI and embedded renderer.

#### Scenario: Agent activity

- **WHEN** a lead and workers share Orders across worktrees and one moves or expires
- **THEN** aggregate counts at ancestors, show individual and all-agent scopes, highlight the followed target clearly, expire stale activity and preserve independent reader focus.

#### Scenario: Follow a collapsed component

- **WHEN** a current agent reports a file inside a closed branch on a different outline page
- **THEN** resolve the file across the verified model. Mark the nearest visible ancestor and the matching outline entry without opening the branch. Withhold an ambiguous, stale or incomplete match. Keep the inspector and other windows independent. A manual pan, scrollbar, keyboard scroll or zoom pauses Follow. Stopping Follow offers a return to the previous camera.

#### Scenario: Follow in Code and Docs Graph

- **WHEN** a reader switches from Architecture to the file network, a local graph or its list with a selected agent
- **THEN** preserve the selected assignment and Follow choice in this window. Match an active report only to visible, indexed identities in the same checkout and snapshot. Require a verified declaration for a symbol report. Keep file markers live with Follow off. Pause on hidden, stale or filtered targets. A manual camera gesture stops motion. Never change the reader's inspector, content filters or another window.

#### Scenario: Context and memory

- **WHEN** an authorized host reads a selection or an agent resumes
- **THEN** identify the exact field, symbol, range or relationship and revision. Reconcile published handoffs, OpenSpec tasks and GitHub status with provenance and conflicts, excluding private drafts.

#### Scenario: A manual issue refresh races a checkout check

- **WHEN** a reader requests fresh GitHub status and the controller cannot confirm the displayed model before queuing the read
- **THEN** allow one retry for the same visible assignment, approved connection and model. Never repeat a denial or an uncertain delivery. Explicitly show an unconfirmed refresh without advancing the last checked time.

#### Scenario: An agent finishes a task with a failed check

- **WHEN** a host reports a failing check and the assigned OpenSpec task is checked in only one worktree
- **THEN** show the named failure, blocker and reported branch on that assignment. Keep the other worktree’s checklist independent and distinguish the GitHub mirror. Only show a live marker while the report is current. Closing details suspends handoff checks and reopening requires fresh confirmation.

#### Scenario: Explain at any depth

- **WHEN** a reader requests Explain on a node, edge or leaf
- **THEN** route the scoped request to the paired agent and render its evidence, reasons, patterns, trade-offs and uncertainty. Separate recorded rationale from inference and keep late replies off unrelated selections.

#### Scenario: A question stays with its selected evidence

- **WHEN** a reader asks a paired agent about a saved diagram, component or directed edge and changes selection before the reply
- **THEN** the assigned recipient can claim the question in its private inbox, acknowledge it and answer once. Allow an identical retry. Keep the answer off the new selection. Show observations, stated intent, interpretation and unknowns separately when the reader returns.
- **AND** deny a substitution of the checkout, evidence path, recipient or reply. Withhold answers after an evidence change, disconnection, reassignment, cancellation or expiry. Do not copy the question or reply to a workspace publication, history or another agent.

#### Scenario: Learn from a working design

- **WHEN** a reader explores a deployment boundary or a component that creates several implementations
- **THEN** hover, keyboard focus and tap offer the same dismissible preview from authorized saved context without contacting an agent. Keep neighboring cards and links clickable when an adjacent preview fits without overlap. Offer Explain by visible action, context menu and keyboard. Show what is known when offline.
- **AND** Learn in Architecture Monitor distinguishes observed use, a potential improvement and a teaching example. Explain purpose, evidence, trade-offs and verification at the selected level. Compare a Factory with a shared function and leaving responsibilities separate. Do not create a finding solely because a pattern is absent or add lessons to cards.

#### Scenario: Return from a discussion without losing the lesson

- **WHEN** a reader opens Learn, expands a project observation and a teaching example and chooses Discuss
- **THEN** show the selected component or connection and the assessment in context. Keep the question local until explicit delivery. Return to the same observation, example and findings filters.
- **AND** share the bounded current observation list with `atlas architecture monitor --status observed`. Exclude unclassified, superseded and stale assessments. A new review changes the lesson without adding a finding unless the reviewer explicitly reports one.

#### Scenario: A checkout check interrupts a graph selection

- **WHEN** a reader opens Network or chooses a graph anchor and a source notification interrupts the request
- **THEN** suspend the graph and discard the response. Read that selection again only after confirming the same visible checkout and graph snapshot. A different checkout, changed snapshot or hidden tab cancels the interrupted choice. Never reopen a source dialog automatically.

#### Scenario: A file has more links than fit on screen

- **WHEN** a reader opens a file or declaration with one, 24 or 201 links
- **THEN** show the anchor and a connected result together on first paint. Keep direct links aligned with their targets. For a uniform group, show the relationship once and keep each edge accessible by keyboard and pointer. Mark partial results and fetch a continuation only on request. Preserve manual position across an unchanged live refresh.

#### Scenario: Start with the repository network

- **WHEN** a checkout contains a cycle, a shared dependency, an isolated file, a document backlink and an unresolved import
- **THEN** show verified directed file links, include the isolated file when it fits, and retain separate source occurrences. Show unresolved references in local evidence. Calculate groups, neighbor counts and PageRank in Rust for the displayed scope. Identify partial input or evidence, refuse stale source reads and avoid claims about runtime reachability.

#### Scenario: Compare graph modes

- **WHEN** a reader switches Network, Dependencies, Focus and List, then uses 3D and returns to 2D
- **THEN** preserve selection, history, filters, presets and direction. Support Auto, Always and Off arrows, bounded expansion, exact source, analytics, partial coverage and accessible fallback.
- **AND** search and sort the loaded list by source, target or relation. Keep the sample boundary visible and page through it without changing checkout, requesting new data or losing the selected evidence. Only a separate continuation reads a new graph page. Keep the active filter and insertion point across a live update. Stopping Follow in List restores both the previous list scroll position and graph camera.

#### Scenario: Reach dense graph controls at narrow widths

- **WHEN** a reader opens the default 2D Network at 420 px with a full sample
- **THEN** preserve every file and its evidence. Keep targets at least 24 CSS pixels across or provide equivalent spacing. Stop zooming out at Fit in the 2D Network. Keep 3D depth and let the reader select overlapping files by keyboard in List.
- **AND** keep one banner in standalone and integrated views. Include the visible label in the accessible name of each tab and health check, including the displayed count or status.

#### Scenario: Explore a four-hop call path

- **WHEN** a reader focuses a declaration or document and chooses four hops
- **THEN** center the exact selection, follow bounded Rust pages on the same revision and expose any remaining continuation. Keep an unresolved target distinct. Show the active direction, content, relationship and depth with the filter panel collapsed. A cycle cannot create duplicate objects. Show its return link with distinct source evidence when both endpoints are visible. If the evidence exceeds the read limit, mark the result partial and omit the affected links. A later hop must reproduce its own source page.
- **AND** a superseding selection or checkout change cancels all remaining reads. Changing the diagram or arrow visibility never changes relation direction or source evidence. Back restores the previous network camera.

#### Scenario: Reopen a named graph preset

- **WHEN** a reader saves a 3D network and a local backlinks preset, edits a theme and restarts the Center
- **THEN** restore the named settings independently of the theme. Apply local settings only to an explicit current selection. Reject duplicate names, stale writes and unsupported data. A saved preset cannot identify a previous checkout or disclose its paths.

#### Scenario: Retire a component or relationship

- **WHEN** an operator explicitly confirms retirement against the current revision
- **THEN** remove the subject from the live hierarchy and preserve its earlier revisions and decision history. Reject unauthorized or stale requests, unresolved dependents and active claims. Deleting a source file alone never retires a proposal.

#### Scenario: History and diagrams

- **WHEN** a reader replays a branch across reindexing and pruning
- **THEN** mark gaps and reconstructible revisions, keep Live distinct and apply the documented relationship, sequence and type notation independently of activity. Show the previous name, parent or directed endpoints when a subject moves or is removed. Keep earlier decisions with the proposal they concerned. Identify the publishing agent on the selected revision without exposing its assignment. Distinguish architect decisions and verification from agent reports. Offer keyboard scrubbing and pausable chronological playback of one page. Wait for each read. Do not advance through a gap or a lost checkout confirmation. Return to Live restores the selection and camera.

#### Scenario: Read declared relationships

- **WHEN** a reader uses a diagram or searches its connection list
- **THEN** use the declared relationship type and the same readable endpoints, meaning and evidence in both places. Offer a key for the visible notation without covering the diagram during ordinary use.
- **AND** distinguish calls, contract dependencies, contextual associations, synchronous requests and returns, asynchronous messages, implementation and generalization. Show unresolved evidence separately. An unknown kind stays a generic directed link. Do not infer a type from text or agent activity.

#### Scenario: Replay a review during a branch switch

- **WHEN** a reader keeps a revision selected as another review arrives or a cited file changes, disappears or returns
- **THEN** preserve that revision and its recorded names. Compare its original evidence with the verified index, discard superseded replies and mark any observed change of checkout context. Allow projects without Git. Resume the live diagram at its prior selection and camera when still available.

#### Scenario: Limit optional history metadata

- **WHEN** the local operator previews a retention policy and confirms it against the same checkout, revision and cleanup boundary
- **THEN** remove only eligible source metadata in a bounded atomic batch. Preserve the latest publication, decisions, receipts and recorded model. Reject a stale preview, roll back a failed write and show the loss of source context separately from a gap in authored history.

#### Scenario: Opportunities in Architecture Monitor

- **WHEN** a finding spans two validators and carries DRY and Factory tags
- **THEN** count it once, filter by scope, quality, security, performance or pattern, jump to affected architecture and return to the same list. Show evidence, impact and a suggested improvement in Monitor and the selected component’s details. Keep suggestions off the cards. Highlight the affected path only on request. Require justification and alternatives before proposing a pattern.

#### Scenario: Health checks and evidence

- **WHEN** a reader opens Architecture Monitor from Architecture or Graph
- **THEN** show an open findings trend and labeled horizontal bars for Security, DRY, YAGNI, Patterns, Dead code and Architecture above Opportunities. Include impact, coverage and last check. Distinguish unchecked, partial, pending and stale results from zero. A comparable classified observation can establish a zero when the trend resumes. A branch switch alone cannot. Selecting a bar or time point reveals the corresponding authorized findings and evidence. Provide the same values and actions by keyboard and in a labeled semantic table. With charts shown or hidden, screen readers can identify scope, topic or period, count, impact, coverage, last check and selection. Announce the filtered result count without moving focus.

#### Scenario: A reviewer revisits an intentional design

- **WHEN** a reviewer claims a previously observed boundary and finds a supported problem in unchanged code
- **THEN** admit a current claim and count its first explicit finding once. Refuse an observation that would silently remove an open finding. Keep unclassified notes out of the verified totals. Compute all category counts before paging. Never project a current status filter onto history.

#### Scenario: Candidate with no visible callers

- **WHEN** an unused helper, a public export and a dynamically registered handler have no visible callers
- **THEN** reuse Atlas dead code analysis and preserve its coverage limits. Keep candidates and inconclusive results distinct from assessed findings. Require agent review of external and dynamic uses before recommending removal.
- **AND** let a reader check an exact declaration from Code & Docs Graph. Show the result separately in the live Dead code topic. Discard it on a checkout or index change. Do not start a background scan, change assessment counts or attach a live result to History.

#### Scenario: Open findings over time

- **WHEN** one finding is reported, fails verification, passes verification, reopens and receives an accepted exception in successive periods
- **THEN** the step line shows 1, 1, 0, 1, 0. Record one new finding, one verified fix, one reopening and one exception. A dismissal also counts separately from a fix. Ignore duplicate deliveries. Show only comparable recorded observations, with a single point for one sample and gaps for unavailable history. Preserve the same totals after restart.

#### Scenario: Findings at a branch boundary

- **WHEN** a finding on one branch is followed by a review of a different subject on another branch
- **THEN** keep the current finding visible. Withhold the trend and historical selection across the break until affected subjects have a comparable assessment. Begin with a baseline count. Missing or removed metadata alone cannot establish that the branch changed.

#### Scenario: Live changes without interrupting the agent

- **WHEN** an editor saves repeatedly while two windows show the same finding
- **THEN** show pending evidence in both windows and coalesce the affected review. Saves, polling and chart interactions start no model work. After a requested review or assigned checkpoint, update the scoped charts, table and list together. Preserve each window’s filters, focus and historical selection. Recheck access before showing counts or details.

#### Scenario: Controlled Apply

- **WHEN** the operator chooses Apply or corrects a mapping and the host disconnects mid-request
- **THEN** require review against current evidence, preserve intent and drafts, deduplicate effects across restart and expose unknown outcomes. Verify behavior before recording resolution.

#### Scenario: A proposal is open while the checkout refreshes

- **WHEN** a reader prepares a request or a replacement for a canceled approval and the checkout stops being current
- **THEN** keep the draft and steering key in the open dialog even if a pending preview fails during refresh. Announce the interruption politely. Pause review and Apply until the same model is current. Allow a status check and cancellation. Require reopening if the model changed. Never send or replay an action on reconnect.

#### Scenario: An approved change survives a lost response

- **WHEN** a second window or a restarted Center asks about the same approved change
- **THEN** show the recorded state without another execution. Do not copy approval into another worktree. Reject changed content under the same ID. Require new approval after cancellation. A host report alone cannot verify a fix.

#### Scenario: Savings report

- **WHEN** the user changes date range or worktree coverage
- **THEN** reconcile accessible charts, table and inspector against Rust overview and gross trend with signed estimates, missing origins and sync time.

#### Scenario: Inspect daily token savings

- **WHEN** the reader chooses seven or thirty days and changes between Saved, Rate, Calls and the table
- **THEN** use the same Rust estimate for each retained UTC day and its details. Show measured compression and modeled navigation beside the deduplicated estimate. Label gross daily values separately. Keep the rate scale at or below 100% and show negative rates in full. Leave missing days unknown and show the effect of a new lookup across windows without resetting focus.

#### Scenario: Focused workspace

- **WHEN** the reader opens any view on a desktop or in a narrow window
- **THEN** give the main content priority. Keep navigation, the selected scope and actionable warnings visible. Reveal evidence, revisions, agent lists and secondary actions on demand. Preserve keyboard access, focus, selection and reading position across a live update.

#### Scenario: Center identity

- **WHEN** the local or embedded header appears in a light or dark theme
- **THEN** show Ani in the original README colors beside AtlasArchitect when space permits. Expose one accessible product name. Preserve navigation and project controls in narrow windows and when artwork is unavailable.

#### Scenario: Real project scope

- **WHEN** a reader switches checkouts, opens a plain directory without Git or loses access to a worktree
- **THEN** the header and diagram resolve the same permitted scope. Show the real project name or safe directory label. Omit unknown branch or project type information. Use the same checkout label for the agent list, instructions and copied handoffs. Keep internal routing IDs stable. Never substitute example project names, categories, counts or architecture from the mockup.

#### Scenario: Portable themes

- **WHEN** the user imports Tokyo Night Sky, selects it and reopens the app
- **THEN** persist a selectable gallery entry with preview, edit, export and Codex round trip. Reject unsafe input locally, preserve the prior choice and offer Classic reset and paste fallback.

#### Scenario: Concurrent theme changes

- **WHEN** another window saves a theme while this window is editing a draft
- **THEN** preserve the draft, reject a stale write and leave the newer gallery intact. Never write import files or preferences to the checkout. Verify that a restarted listener can load the same gallery on a different port.

#### Scenario: Desktop lifecycle

- **WHEN** the app starts cold or a second launch finds a session
- **THEN** reuse only the authorized matching session, support a removed monitor, browser fallback and reconnect, and share the same renderer with the embedded profile.

#### Scenario: Wrong root

- **WHEN** an explicit project_path conflicts with the checkout or grant
- **THEN** fail closed without falling back to the process directory or reading a sibling store.

#### Scenario: Missing index

- **WHEN** a read targets an uninitialized worktree
- **THEN** return an actionable missing-index result for that exact worktree without creating an index or scanning.

#### Scenario: No implicit mutation

- **WHEN** a caller inspects selection, status or evidence without write authority
- **THEN** leave project files, decisions, tasks, indexes and host grants unchanged. Require an explicit authorized operation for changes.
