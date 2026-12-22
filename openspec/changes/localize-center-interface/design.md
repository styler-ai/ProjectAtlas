## Context

The Center serves local browser windows, a standalone graph and a restricted embedded view. Rust owns project data and authorization. The view owns wording, format and layout. The [language flow](../../../docs/architecture-steering-center.md#interface-language) keeps those responsibilities separate.

## Goals / Non-Goals

Support more languages without changing a screen or producing separate builds. Ship English and German for RC2. Preserve exact identifiers, evidence, numbers and navigation. Exclude translation of project content, CLI or protocol changes and external translation services.

## Dependencies / Cross-Issue Impact

#859 owns the Center views and #878 adds task controls and charts. Both use the same catalog. #823 supplies the embedded host preferences when available. #857 verifies the installed languages and preserved project content before #493 can close.

## Decisions

### Resolve one preference

Use the existing settings entry. Show **Automatic** and each registered language by its own name. Each catalog supplies a stable language tag, display name and messages. Derive the options and matching from that registry. Adding a third language requires its catalog and registration only. No two-language switch, duplicate screen, network download or per-project language table.

Store only the explicit choice using the existing user preference boundary. Automatic follows the ordered, permitted host or browser preferences. Try the exact supported tag and its language fallback for each preference in order. Skip malformed or unsupported entries. Default to English. A supported override wins until the reader returns to Automatic. With storage denied, keep the choice in memory and make session-only persistence clear. Do not query another origin or broaden host permissions. Reuse the existing preference propagation path for other local windows.

### Present the verified result

Keep stable action, entity and status identifiers. Map typed Rust results and known failure codes to user-facing text at the presentation boundary. Never route a request by translated text or translate raw diagnostic strings. Use the same message for the same meaning. A compact variant belongs with its full label. A different meaning gets a different key even if the English word is identical.

Translate whole messages with named parameters. Format numbers, plurals, times and percentages using the selected locale. Preserve UTC buckets and distinguish unavailable data from zero. Use text nodes for untrusted values. Keep project names, paths, branch names, symbols, agent-authored text, published diagram names, evidence and user input byte-for-byte intact. Never translate a command or a value sent to a host. Set the document language and make the visible wording part of the accessible name.

A language change updates presentation from the current verified data. Preserve focus, selection, zoom, Follow, filters, folded groups, scroll and pending drafts. It cannot grant access, send an action, create a review, restart a watcher or cause an extra model call. A stale selection remains stale. Keep the same protections for the restricted embedded view.

### Review language in context

For every key, the coding agent reads the actual action, nearby controls and resulting state. Draft native phrasing in the target language. Prefer a short verb for an obvious action. If the selected agent is named beside the control, **Folgen** can stand alone. Check whether a line can be removed entirely. Explain technical details only where readers need them. Omit a redundant sentence before shrinking text. Keep the consequence explicit where an action can change files or permissions. Distinguish proposing, deciding, applying and verifying.

Review all translated text, including plural forms, compact labels, errors, empty states and spoken announcements. Rewrite clumsy or misleading text, check it again in the running UI, and capture representative before-and-after examples in #880. Check the full workflow with keyboard and screen reader. A matching set of keys cannot prove good German. The release stays open until the coding agent has completed this review and resolved the defects.

## Risks / Trade-offs

- A translated label becomes a routing key. Test a third catalog with deliberately identical labels on unrelated actions. Verify the actual target and stable IDs.
- Live updates lose input or repeat commands. Change languages during a delayed response, Follow and approval preview. Compare selection, network calls and drafts.
- Long translations cover a decision. Inspect real installed controls at 420 px, scaled text and desktop widths in light, dark and imported themes.
- A missing message or permission blocks launch. Check all keys and placeholders in CI. Fall back to the English message at runtime without exposing internal keys or private data.

## Migration Plan

Ship the same local assets through the normal installer and restricted embedded resource. Existing profiles start in Automatic. An unavailable saved language falls back safely. Older builds can ignore the preference. No project data migration is needed. Verify offline upgrade, restart and prior-version compatibility with #857.

## Open Questions

None.
