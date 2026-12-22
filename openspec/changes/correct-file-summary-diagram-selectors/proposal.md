# Link the file summary diagrams to the service entry point actually called by MCP

## Why

A developer following an MCP request from Flow into Sequence reaches the legacy wrapper instead of the selected-source service method. The viewer correctly verifies that the authored symbol exists. That does not establish a call edge.

## What Changes

Link the resolver and both summary nodes in `atlas.architecture.json` to the functions the handler calls. Explain where the request reads the file and applies the selection. Verify the links using the installed Center and the repository source.

## Capabilities

- `file-summary-navigation` adds requirements to identify the selected-source entry point used by the file summary handler.

## Impact

Repository-owned Flow and Sequence catalog, verified declaration navigation and Follow.

Owner [#854](https://github.com/styler-ai/ProjectAtlas/issues/854) under #493. The installed RC2 candidate repeats the navigation check under #857.

## Non-Goals

No runtime call inference or removal of the compatibility wrapper.
