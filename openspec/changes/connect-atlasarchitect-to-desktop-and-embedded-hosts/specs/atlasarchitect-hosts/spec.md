## ADDED Requirements

### Requirement: Open AtlasArchitect beside local ChatGPT and Codex chats and embed the same view in ChatGPT

AtlasArchitect SHALL use one view and one set of Rust operations across local desktop and embedded ChatGPT sessions.

#### Scenario: Two monitors

- **WHEN** Orders is selected on display two and the paired local conversation requests the Payments path with MCP off
- **THEN** route through atlas to that window only, keep host focus and return the rendered target, window, request ID and revision. Prefer the CLI even when MCP is available.

#### Scenario: Embedded connection

- **WHEN** a supported ChatGPT host opens the resource with only the scoped profile
- **THEN** render the same UI inline and fullscreen, expose only authorized selection context, support reviewed actions and reflect changes across hosts without echo loops.

#### Scenario: Revocation or ambiguity

- **WHEN** a window is ambiguous, stale, unpaired, revoked or in a different checkout
- **THEN** refuse control without launching a replacement or disclosing private session URLs. Keep manual navigation and offer explicit pairing.

#### Scenario: Suspension

- **WHEN** a tab misses updates while another host remains active
- **THEN** pause hidden rendering, resynchronize on resume, reject late replies and show only current markers without duplicating reviews.

#### Scenario: Separate environment

- **WHEN** a cloud host has no authorized route to the desktop
- **THEN** report local unavailability and keep its checkout separate. Never imply success from a browser launch or expose a public tunnel.

#### Scenario: Wrong root

- **WHEN** an explicit project_path conflicts with the checkout or grant
- **THEN** fail closed without falling back to the process directory or reading a sibling store.

#### Scenario: Missing index

- **WHEN** a read targets an uninitialized worktree
- **THEN** return an actionable missing-index result for that exact worktree without creating an index or scanning.

#### Scenario: No implicit mutation

- **WHEN** a caller inspects selection, status or evidence without write authority
- **THEN** leave project files, decisions, tasks, indexes and host grants unchanged. Require an explicit authorized operation for changes.
