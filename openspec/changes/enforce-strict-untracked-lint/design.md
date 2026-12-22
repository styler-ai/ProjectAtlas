# Make strict untracked lint enforce its check without the report flag

## Goals / Non-Goals

Strict untracked lint SHALL enforce policy independently of optional reporting or explicitly reject an unsupported combination.

Do not delete project assets, weaken ignore policy or silence findings.

## Decisions

CLI and MCP pass both flags to the same Rust lint function. Check the non-source registry once. Collect the inventory only when either flag is set. Use that result for both enforcement and optional reporting. Strict mode alone returns a diagnostic on failure and keeps the inventory field null. Only a requested report includes counts and disallowed paths. Preserve predecessor adapter evidence before catalog retirement.

Implementers may adapt internal boundaries, command spelling and test harnesses to repository evidence. Record the reason and verify equivalent behavior. Escalate changes to authority, privacy, user-visible scope or acceptance criteria for review.

## Risks / Trade-offs

A CLI-only flag implication leaves MCP inconsistent. Normalize shared options and test each public adapter with independent inputs.

## Migration Plan

Capture the published RC1 failure in isolation, then rerun the same control and negative case against the installed candidate. Revert the affected change on regression and retain the evidence. Preserve existing project data.

## Dependencies / Cross-issue Impact

v0.6.0-rc2 candidate for #857 with #493 as release owner. Check existing CI and documentation for the same assumption.

Issue #858 supplies evidence to #493 through #857.

## Open Questions

None.

## Implementation and verification detail

## Reproduction steps

On installed Linux v0.6.0-rc1, initialized 37c3b5a1, compare `atlas --format json lint --strict-untracked`, report-only and both flags. Repeat atlas_lint with strict_untracked true and report_untracked false then true.

## Expected behavior

A strict request enforces the same policy with or without the optional report.

## Actual behavior

Strict alone returned ok true, exit_code 0, untracked null. Both flags returned ok false, exit_code 1, total 53, allowed 14 and disallowed 39. Report alone showed the inventory with success. These are Atlas non-source classifications, not Git status. No judgment about whether those 39 paths should be reclassified is needed.

## Acceptance criteria

Test all four flag combinations on clean, permitted and disallowed fixtures through CLI JSON, TOON and MCP. Assert the exit status, payload and stable counts. Keep default lint, purpose levels and Git handling intact.
