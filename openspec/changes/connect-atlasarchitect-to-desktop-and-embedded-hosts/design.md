# Open AtlasArchitect beside local ChatGPT and Codex chats and embed the same view in ChatGPT

## Goals / Non-Goals

AtlasArchitect SHALL use one view and one set of Rust operations across local desktop and embedded ChatGPT sessions.

No mandatory tunnel, public project hosting, automatic disclosure, second renderer, duplicated chat, implicit account linking, replacement of the regular CLI or reliance on an undocumented host interface.

## Decisions

Detect launch, shell, embedding and connectivity independently. Bind each grant to the selected project, checkout, host session and window. Separate observation, navigation and reviewed mutations. Treat a rendered acknowledgement as the success boundary for UI commands.

Implementers may adapt internal boundaries, command spelling and test harnesses to repository evidence. Record the reason and verify equivalent behavior. Escalate changes to authority, privacy, user-visible scope or acceptance criteria for review.

## Risks / Trade-offs

A browser may support manual navigation without an agent launch API. Keep a documented fallback. A reused tab may belong to a different worktree or expired session. Recheck identity before reuse. A suspended tab may show obsolete progress. Clear stale highlights until fresh evidence arrives.

## Migration Plan

Start disconnected. Verify local pairing before enabling the opt-in embedded bridge. On rollback revoke grants and restore local standalone operation.

## Dependencies / Cross-issue Impact

Required for **v0.6.0-rc2** under #859. Prove a working path through both local commands and the embedded resource in the first implementation stage. #797 owns CLI migration, #857 installed host verification and #493 release sign-off. The profile ships in RC2 and remains optional to enable.

Issue #823 supplies evidence to #493 through #857.

## Open Questions

None.

## Implementation and verification detail

Deliver two ways to use the **same AtlasArchitect UI** in RC2. Prefer the shortest path the active host supports. Codex and ChatGPT own the conversation and execution.

| Where the architect works | How the Center connects |
| --- | --- |
| Codex CLI, local Codex in ChatGPT Desktop, or a worktree with shell access | Run installed `atlas` commands in the selected checkout. Open or focus the local Center beside the conversation. No MCP dependency. |
| Desktop browser without a cooperating agent | Show the local map. Report that sharing and steering are disconnected until explicitly paired. |
| Inline or fullscreen embedded ChatGPT app | Serve the shared UI as an [MCP Apps resource](https://developers.openai.com/plugins/build/chatgpt-ui). Adapt only the host bridge, layout and transport. |
| Supported remote host without an authorized local shell | Use a scoped, authenticated connection only when explicitly configured. Otherwise report local session unavailable. A cloud checkout is a separate environment. |

Opening the desktop browser, running a command and embedding an interactive resource are separate capabilities. Check each on the actual host. Do not select MCP simply because the product is ChatGPT.

### Capabilities

- Open the exact checkout selected by the user. Reuse an eligible session for that checkout, preserving the selected agent, zoom and position.
- For #878, verify which public plan changes, task times, check results and model identities each paired host actually provides. Test missing fields and revocation. Never read a private plan or infer a model from the app name. Keep Architecture and its Follow control available beside live tasks. See [the task outcomes contract](../measure-agent-task-progress-and-outcomes/design.md).
- Reuse the installed Center UI, local observer, SQLite-backed graph, architecture bindings and per-agent activity from #767 and #466. Keep one source of truth.
- Detect whether the host supports local browser navigation. Give clear local launch guidance when automated opening is unavailable. Explain when live agent reporting needs a host connection.

#### Shared Rust dependency

Implement host integration against #860’s existing runtime and shared Rust operations. Keep transport and presentation local to the adapter. The local browser and embedded view must consume the same authorized revisions, pending assessments and token reports. An additional view must not launch its own source analysis, worktree synchronizer or review queue. Preserve separate camera, permissions and selection per window.

#### Host contract

1. Discover the installed CLI, checkout identity, runtime compatibility, browser and embedding capabilities. Open the correct running session or start the trusted local runtime. Use documented host actions where available. If programmatic focus is unsupported, offer a local launcher or explicit browser fallback.
2. With permission, pair the named view to an agent. Resolve shared selection with the same Rust controller used by `atlas center context`. Bind every request to the approved checkout and window, object, context revision, graph generation and model revision. Keep windows independent unless explicitly linked. Never forward a transcript, browser key, keystrokes or unsent draft.
3. For an embedded view, negotiate available display modes, theme and size. Use the MCP Apps bridge for tool calls and `ui/update-model-context` for approved selection summaries where supported. Recheck context before acting. Supply bounded updates, refresh on resume and explicit stale, denied and disconnected states. Use the host composer.
4. Reuse #797’s existing Rust transport code under a restricted Center profile. Document a host requirement and an Atlas equivalent for every exposed tool. No generic CLI execution, arbitrary source export, index maintenance, worktree administration or raw memory access. Separate evidence reads, navigation and reviewed mutation permissions.
5. Where a remote connection is required, use a supported authenticated [private MCP connection](https://help.openai.com/en/articles/12584461-connecting-custom-mcp-servers-in-chatgpt) with explicit operator consent, a restricted endpoint and revocation. Keep the local listener private. Do not assume a cloud host can reach desktop loopback. Never auto-start a tunnel or auto-enable remote access. No remote dependency for local operation.

### Architecture Diagrams

```mermaid
flowchart TD
    Local["Codex CLI or desktop local session"] --> Commands["Short Atlas commands"]
    Web["Shared UI in local browser"] --> HTTP["Local HTTP adapter"]
    App["Same UI embedded in ChatGPT"] --> Bridge["MCP Apps bridge"]
    Bridge --> Profile["Restricted Center MCP profile"]
    Commands --> Rust["Rust controllers"]
    HTTP --> Rust
    Profile --> Rust
    Rust --> Model["Shared services and AtlasStore"]
    Rust --> Window["Authorized window and host inbox"]
```


- [Architecture navigation and activity](https://github.com/styler-ai/ProjectAtlas/blob/main/docs/architecture-steering-center.md#user-content-architecture-navigation-and-activity)
- [Explicit steering delivery](https://github.com/styler-ai/ProjectAtlas/blob/main/docs/architecture-steering-center.md#user-content-explicit-steering-delivery)

### Affected surface

Installed Atlas commands and skill guidance, local launch/session lifecycle, Codex and ChatGPT desktop browser support. Verify the supported desktop versions and Linux, macOS and Windows availability before promising automatic opening. [Desktop browser guidance](https://learn.chatgpt.com/docs/browser#use-the-desktop-browser) describes local web apps and manual tabs. Programmatic launch from each host remains to be verified.

### Agent workflow

From a local project chat, ask to open the Center. Use a supported private handoff to display the live workspace. When the browser is unavailable, keep the ordinary local browser workflow usable. Opening a view alone grants no new agent or steering authority.

### Acceptance criteria

- Verify a real desktop walkthrough for each claimed host. Record versions and distinguish local desktop support from cloud tasks. Standalone Chromium checks alone cannot prove host integration.
- Exercise all five diagram types, mouse-wheel zoom, pan, drill-down, Back, narrow layouts and source links. Follow a parent and subagent, change a file and verify automatic highlighting without a reload.
- Reopen the same project, switch to a different worktree with identical filenames, hide and resume the tab, then stop or expire the session. Confirm correct source, selection and historical state.
- Verify that repeated opens avoid duplicate observers, public hosting, a second database and a second diagram implementation. Keep private session links out of chat transcripts and logs.

#### Two-monitor walkthrough with MCP disabled

1. On display two open AtlasArchitect, select Orders → Checkout and enable context sharing for the intended host. Keep a second worktree open with identical component names.
2. On display one ask local Codex in ChatGPT Desktop “Which callers depend on Payments? Highlight their paths here.” Repeat in Codex CLI. Verify the agent uses short Atlas commands. Example route from #859, subject to CLI inventory review, is `atlas center context --session <id>`, a scoped architecture read and `atlas center navigate --session <id> --input -`.
3. Compare the returned selection and highlighted paths with the actual UI and evidence. Acknowledge only after rendering. Preserve manual selection, zoom, drafts and the second worktree. Confirm a denied request cannot move the camera. Explicitly authorize a one-level drill-down and confirm the breadcrumb changes in the correct window.
4. Ask why the boundary exists, redirect a proposal in chat, review it and verify an actual checked result in the map. Stop sharing, retry the same request and verify denial. Close the window and confirm headless reads still work.

#### Required host proof

- With all ProjectAtlas MCP registrations disabled and no remote endpoint, use both a real Codex CLI and local ChatGPT Desktop project. Select Orders and ask about its validation rule. Verify the agent reads the named view through Atlas, highlights the Orders → Payments edge and returns evidence without moving an unrelated camera. Repeat in a linked worktree.
- With only the restricted profile, load the actual embedded UI in a supported ChatGPT host. Exercise compact and available fullscreen modes, selection, Explain, navigation, evidence refresh, review and revocation. Compare the same revision with CLI results. Verify a paired change appears on the other surface and an unpaired window stays independent.
- Record host build, OS, execution environment, plan or workspace capability and observed result for each route. Test missing CLI, denied execution, unsupported embedding, network loss and expiry. A browser tab does not prove embedding. A mock host does not prove live integration. Report unavailable required proof as blocked under #857.
