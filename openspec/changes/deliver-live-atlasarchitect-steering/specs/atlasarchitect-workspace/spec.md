## ADDED Requirements

### Requirement: Make the Architecture Steering Center a live project map that coding agents can inspect and improve

AtlasArchitect SHALL support evidence-backed architectural navigation, agent collaboration and reviewed steering using the V3 interaction model.

#### Scenario: Enter one level

- **WHEN** a reader opens Storefront by double-click or keyboard and continues to Checkout
- **THEN** advance exactly one component layer, restore each parent and camera on Back, and reserve wheel zoom for the current layer. Open source only on explicit request.

#### Scenario: Large outline

- **WHEN** a reader searches a collapsed 408-item hierarchy and a branch moves
- **THEN** reveal only the selected ancestry and immediate children, preserve stable selections and pins, and explain deleted or ambiguous nodes without flattening the tree.

#### Scenario: Independent applications

- **WHEN** two services communicate only by HTTP or the project has no catalog
- **THEN** show supported boundaries and directional evidence, distinguish proposed from accepted structure and unknowns, and reflect removed evidence without inventing calls or class nodes.

#### Scenario: An agent interprets the design

- **WHEN** an API contract changes but the imports stay the same
- **THEN** the assigned agent revisits the affected views and findings using source, decisions, contracts and tests. Distinguish intentional checks at both service boundaries from inconsistent behavior. Rust verifies references. With no agent show pending work and any last confirmed model without inventing a view or diagnosis.

#### Scenario: Agent activity

- **WHEN** a lead and workers share Orders across worktrees and one moves or expires
- **THEN** aggregate counts at ancestors, show individual and all-agent scopes, highlight the followed target clearly, expire stale activity and preserve independent reader focus.

#### Scenario: Context and memory

- **WHEN** an authorized host reads a selection or an agent resumes
- **THEN** identify the exact field, symbol, range or relationship and revision. Reconcile published handoffs, OpenSpec tasks and GitHub status with provenance and conflicts, excluding private drafts.

#### Scenario: Explain at any depth

- **WHEN** a reader requests Explain on a node, edge or leaf
- **THEN** route the scoped request to the paired agent and render its evidence, reasons, patterns, trade-offs and uncertainty. Separate recorded rationale from inference and keep late replies off unrelated selections.

#### Scenario: Compare graph modes

- **WHEN** a reader switches Network, Dependencies, Focus and List, then uses 3D and returns to 2D
- **THEN** preserve selection, history, filters, presets and direction. Support Auto, Always and Off arrows, bounded expansion, exact source, analytics, partial coverage and accessible fallback.

#### Scenario: History and diagrams

- **WHEN** a reader replays a branch across reindexing and pruning
- **THEN** mark gaps and reconstructible revisions, keep Live distinct and apply the documented relationship, sequence and type notation independently of activity.

#### Scenario: Opportunities in Architecture Monitor

- **WHEN** a finding spans two validators and carries DRY and Factory tags
- **THEN** count it once, filter by scope, quality, security, performance or pattern, jump to affected architecture and return to the same list. Require justification and alternatives before proposing a pattern.

#### Scenario: Health checks and evidence

- **WHEN** a reader opens Architecture Monitor from Architecture or Graph
- **THEN** show an open findings trend and labeled horizontal bars for Security, DRY, YAGNI, Patterns, Dead code and Architecture above Opportunities. Include impact, coverage and last check. Distinguish unchecked, partial, pending and stale results from zero. Selecting a bar or time point reveals the corresponding authorized findings and evidence. Provide the same values and actions by keyboard and in a labeled semantic table. With charts shown or hidden, screen readers can identify scope, topic or period, count, impact, coverage, last check and selection. Announce the filtered result count without moving focus.

#### Scenario: Candidate with no visible callers

- **WHEN** an unused helper, a public export and a dynamically registered handler have no visible callers
- **THEN** reuse Atlas dead code analysis and preserve its coverage limits. Keep candidates and inconclusive results distinct from assessed findings. Require agent review of external and dynamic uses before recommending removal.

#### Scenario: Open findings over time

- **WHEN** one finding is reported, fails verification, passes verification, reopens and receives an accepted exception in successive periods
- **THEN** the step line shows 1, 1, 0, 1, 0. Record one new finding, one verified fix, one reopening and one exception. A dismissal also counts separately from a fix. Ignore duplicate deliveries. Show only comparable recorded observations, with a single point for one sample and gaps for unavailable history. Preserve the same totals after restart.

#### Scenario: Live changes without interrupting the agent

- **WHEN** an editor saves repeatedly while two windows show the same finding
- **THEN** show pending evidence in both windows and coalesce the affected review. Saves, polling and chart interactions start no model work. After a requested review or assigned checkpoint, update the scoped charts, table and list together. Preserve each window’s filters, focus and historical selection. Recheck access before showing counts or details.

#### Scenario: Controlled Apply

- **WHEN** the operator chooses Apply or corrects a mapping and the host disconnects mid-request
- **THEN** require review against current evidence, preserve intent and drafts, deduplicate effects across restart and expose unknown outcomes. Verify behavior before recording resolution.

#### Scenario: Savings report

- **WHEN** the user changes date range or worktree coverage
- **THEN** reconcile accessible charts, table and inspector against Rust overview and gross trend with signed estimates, missing origins and sync time.

#### Scenario: Portable themes

- **WHEN** the user imports Tokyo Night Sky, selects it and reopens the app
- **THEN** persist a selectable gallery entry with preview, edit, export and Codex round trip. Reject unsafe input locally, preserve the prior choice and offer Classic reset and paste fallback.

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
