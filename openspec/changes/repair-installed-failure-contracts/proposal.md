## Why

Installed MCP clients cannot distinguish ordinary tool failures from successful results, while parser-worker diagnostics hide the cause of failures and inherited-only Linux capabilities prevent an otherwise unprivileged host from using the optional parser pack. These confirmed installed-product findings block stable 0.5.1 acceptance.

## What Changes

- Return MCP tool-error envelopes for every actual command error at the shared conversion boundary, retaining typed recovery bodies and successful results.
- Retain a bounded actionable worker diagnostic independently of its 32-byte protocol fence, without waiting indefinitely for EOF or weakening fail-closed protocol handling.
- Normalize inherited-only capabilities in the spawned Linux worker before exec/admission, preserving parent state and rejecting privileged launch states; retain the worker's zero-capability and non-root admission policy.

## Capabilities

### New Capabilities

- `mcp-tool-error-results`: truthful shared tool execution error conversion and compatibility.
- `parser-worker-failure-boundary`: bounded actionable diagnostics and unprivileged child launch normalization.

### Modified Capabilities

None. Existing fail-closed containment and public tool inventories are preserved.

## Impact

The existing CLI crate's MCP adapter, parser supervisor, platform launch and owning unit/stdio/installed parser tests. No database or dependency version change, extra crate or public command is required. This is implementation-ready after specification review, native release-graph admission and IssueOps validation, under release owner #715.

## Release Scope

Required stable 0.5.1 implementation child of #715. Normal integration depends on the clean dependency baseline from #768. Stable promotion waits for normal acceptance, merge and exact packaged proof. The next 0.6.0 candidate inherits the fixes.

## Non-Goals

No parent/global privilege changes, weakening containment, disabling parser capabilities, new memory features, retries of failed numerical campaigns, or unrelated adapter/worker redesign.
