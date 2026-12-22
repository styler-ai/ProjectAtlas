## Why

The same project can have German-speaking readers and English-speaking contributors. English controls mixed with local dates and numbers are hard to scan. A translated control must still act on the right component and leave the team's wording intact.

## What Changes

- Resolve the interface language from a registry of local catalogs. Ship English and German for RC2. Use a single choice in the existing settings for Automatic or an installed language.
- Translate controls, messages, accessible names and formats throughout the Center, standalone graph and embedded views. Keep the model and authored text unchanged.
- Have the coding agent review and improve every translation in context before release. Verify live switching, offline packaging and readability in the installed app.

## Capabilities

### New Capabilities

- `center-interface-language`: Choose and display a supported language without changing project data or interrupting live work.

## Impact

[Issue #880](https://github.com/styler-ai/ProjectAtlas/issues/880) covers the Center assets, local presentation settings and installed browser tests. [#857](https://github.com/styler-ai/ProjectAtlas/issues/857) verifies packaged behavior and [#493](https://github.com/styler-ai/ProjectAtlas/issues/493) requires the language review for RC2. Preserve existing CLI, MCP, SQLite and host contracts.

## Release scope and non-goals

Required for RC2. Ready for implementation when the release mapping reaches main. Keep the scope to the interface. Do not send project content for translation, start a model on a language change or translate user-authored text.
