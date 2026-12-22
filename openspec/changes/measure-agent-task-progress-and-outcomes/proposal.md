# Follow live tasks and compare verified outcomes

## Why

An architect loses the component in view when opening an agent’s work list. A checked box alone cannot explain how long work took, which model contributed or whether the result passed verification.

## What Changes

- Offer **Tasks** beside **Architecture** with live completion marks, collapsible subtasks and the current agent’s public plan. Preserve Follow and selection. Leave Code & Docs Graph unchanged.
- Keep the same list in **Agents & Tasks**. Give its all-agent overview a separate **Task Monitor** with accessible counts, history, task durations, model comparisons and advice that cites comparable outcomes or explains why it must abstain.
- Support projects with only a shared plan, an authorized issue or an OpenSpec checklist. Keep source, verification and uncertainty visible. Report unsupported host signals honestly.

## Capabilities

### New Capabilities

- `agent-task-outcomes` covers public task identity, time, verification, live presentation and comparisons across authorized sessions.

## Impact

[#878](https://github.com/styler-ai/ProjectAtlas/issues/878) is required for RC2 under [#493](https://github.com/styler-ai/ProjectAtlas/issues/493). Ready for implementation after planning review and admission. Extend the existing Rust task projection, checkout-local SQLite store and Center controllers. Reuse [#859’s workspace](../deliver-live-atlasarchitect-steering/design.md), [#823’s host boundaries](../connect-atlasarchitect-to-desktop-and-embedded-hosts/design.md) and [#857’s installed acceptance](../verify-installed-rc2-architecture-workflows/design.md).

## Non-Goals

No analytics in Architecture, new graph mode, task editing, private chat collection, inferred completion from edits, automated model switching, external scoring service or individual rankings.
