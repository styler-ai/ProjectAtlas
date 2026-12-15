## Goals / Non-Goals

Reduce the text every agent must process on startup and after compaction. Preserve the command guide, discovery order, trust and recovery boundaries. Do not infer a model-specific performance improvement from document length or rewrite project-owned instructions.

## Dependencies / Cross-Issue Impact

#818 relies on accurate recovery guidance. #466 and #767 add browser commands and navigation. Leave room for those additions and enforce the combined budget in the package checks. #493 verifies the installed skill and command guide. Preserve the #490 benchmark inputs and results.

## Risks / Trade-offs

Over-compression can bury recovery or coverage guidance. Keep the principal routes and typed refusal handling in the mandatory text. Check the delivered skill for both size and required behavior. Count normalized UTF-8 bytes so Windows line endings do not change the result.

## Migration Plan

Ship the revised files through the existing version-matched plugin update. Verify the installed files and readiness receipt on each platform. Reinstalling the prior matching package restores its guidance without changing any worktree database.

## Open Questions

None.

## Decisions

Every agent reads the whole installed skill on startup and after compaction. Remove repeated command inventories and consolidate specialist advice in the same asset. Preserve the existing command and language references without creating another required file. The package check normalizes checkout line endings to LF before measuring UTF-8 bytes.

At `0d75c0e9` the skill was 47,501 bytes and the short guide was 6,720 bytes. Limit the skill to 30,000 normalized bytes and the combined skill and command guide to 37,500. The combined budget allows new commands such as the Center to have guide entries. Measure both before and after the edit. The historical evaluation remains frozen. Byte counts cannot establish a latency, billing or accuracy effect.

## Architecture diagrams

N/A because the same host loads the same assets through the same verified installation paths. No runtime, data flow or ownership boundary changes.

## Candidate verification

With the Center and Memory Atlas recovery included, the same checkout needs 48,184 bytes before consolidation and 28,620 after (40.6% smaller). The 7,043-byte command guide brings the combined read from 55,227 bytes to 35,663 (35.4% smaller). Both fit the original budgets. The packaged route and source inventory checks passed on Linux with these files.

Linux passed the packaged route, installer version, installed harness configuration, readiness hook, source inventory and repository guidance checks, formatting and CLI, core and service Clippy with tests. Independent review identified missing document coverage and timeout guidance. The skill and checks now preserve both. The warm no-op estimate in the integration guide and skill matches the five-second base plus measured discovery in the native runtime. Hosted platform verification is still required.
