## 1. RC2 contract (#880)

- [x] 1.1 Specify language selection, shared messages, project data boundaries, editorial review and installed acceptance. Render and review the diagram. Run `openspec validate localize-center-interface --strict` and check IssueOps.

## 2. Shared interface language (#880)

- [ ] 2.1 Implement the language registry, ordered preference matching, local override and return to Automatic. Test regional variants, unsupported and malformed preferences, denied storage, embedded isolation, two windows and restart.
- [ ] 2.2 Provide local English and German catalogs with shared full and short names, accessible text, complete messages, typed values and locale-aware formatting. Check key and placeholder parity, safe fallback and a third test locale without editing a view.
- [ ] 2.3 Apply the shared presentation rules across all Center views, the standalone graph and embedded UI. Keep Rust values, protocol IDs, project names, evidence, tasks and authored text unchanged. Test zero, plural, unknown, UTC, unsafe and long inputs. Verify localized export controls and unchanged theme JSON and host payloads.
- [ ] 2.4 Exercise language changes during Follow, history, task updates, chart inspection and approval. Use Playwright to prove selection, zoom, focus, scroll, filters, folds and drafts survive without repeated requests or submitted actions.

## 3. Editorial and installed acceptance (#880)

- [ ] 3.1 Have the coding agent review every translation in context, shorten or rewrite awkward copy and recheck each changed screen. Record representative corrections and final review under #880. Check both languages against the actual action, risk and accessible name.
- [ ] 3.2 Inspect both languages in the installed app on desktop and at 420 px with large text, keyboard, screen reader, light, dark and imported themes. Review the visuals against V3 and Apple Design. Resolve clipping and ambiguous controls.
- [ ] 3.3 Verify offline packaging, upgrade, host fallback and release acceptance with #857 and #493. Update user guidance. Run `openspec validate localize-center-interface --strict` and `cargo test --workspace --all-features --locked`. Reconcile the issue, diagram and installed results.
