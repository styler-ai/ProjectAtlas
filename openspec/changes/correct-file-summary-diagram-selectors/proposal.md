# Link the file summary diagrams to the service entry point actually called by MCP

## Why

A developer following an MCP request from Flow into Sequence reaches the legacy wrapper instead of the selected-source service method. The viewer correctly verifies that the authored symbol exists. That does not establish a call edge.

## What Changes

Reconcile both selectors and explanations in atlas.architecture.json against the current handler and add a real repository navigation check.

## Capabilities

- `file-summary-navigation` adds requirements to identify the selected-source entry point used by the file summary handler.

## Impact

Repository-owned Flow and Sequence catalog, verified declaration navigation and Follow.

Owner [#854](https://github.com/styler-ai/ProjectAtlas/issues/854) under #493. RC2 planning proposal. Ready for implementation after planning review and acceptance of the mapping. Implementation and installed verification remain open.

## Non-Goals

No runtime call inference or removal of the compatibility wrapper.
