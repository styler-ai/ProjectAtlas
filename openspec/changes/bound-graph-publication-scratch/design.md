## Evidence and ownership

The Center workload uses VS Code at `1b6a188127eeaf9194f945eb6eb89a657e93c54c`. With a populated policy 30 checkout, the policy 31 Linux development runtime ran `atlas --format json watch --once` for roughly 31 minutes before the publication deadline. Generation 300 remained active. A 3.7 GiB database, 1.6 GiB graph stage and WAL coexisted with a temporary file measured at 19.99 GiB. Process writes reached 55.95 GiB. Concurrent pre-push checks affected timing. The temporary files cleared on exit.

SQLite subjournal records had a four-byte page number and 4096 bytes of page data. The middle and late sampled page numbers corresponded to graph tables and indexes in the retained generation. Stage probes on the smaller control located the growth during clearing, copying, resolution key insertion and rebuilding read indexes. The graph-wide savepoint retained earlier rollback records as more statements ran.

## Goals / Non-Goals

Reduce repeated rollback writes and temporary disk use. Keep the parser budget, atomicity, foreign keys, staging threshold, work deadline and durability policy. The frozen #490 results remain unchanged.

## Decisions

The [transactional publisher](../../../docs/projectatlas-3-architecture.md#index-and-transactional-publication-flow) owns a guard from BEGIN IMMEDIATE through completion. Transfer that guard to the full graph operation. Only success returns it. On failure its destructor rolls back the generation, including earlier scan, symbol and text changes. A borrowed replacement can still recover and continue in the same transaction, so it needs a local savepoint. Both routes use the same validation, mutation and index definitions. Keep affected-path replacement local.

## Risks / Trade-offs

A failed owned write cannot be retried inside the same transaction. Guard ownership prevents accidentally committing a partial replacement. Preserve cancellation checkpoints during staged copying and check between index builds. One SQLite statement can still exceed a cooperative deadline.

## Verification

Generate 192 TypeScript files with 32 exported functions each. Each function after the first calls its predecessor. Initialize under policy 30 and refresh under policy 31. Sample anonymous file lengths, WAL and process writes every 20 ms. Separately record the largest anonymous file at graph stage boundaries. A diagnostic switch forced database staging on this small fixture. Each control used a fresh project identity. No instrumentation ships.

| Linux development route | Peak scratch with nested savepoint | Peak scratch using generation rollback | Process writes before / after |
| --- | ---: | ---: | ---: |
| In memory | 47,338,600 B | 7,265,846 B | 124,338,176 / 81,690,624 B |
| Database stage | 81,656,246 B | 7,265,846 B | 202,280,960 / 127,590,400 B |

These are single-run development controls. Test late failures, concurrent readers, cancellation, unchanged reuse and successful retry before accepting the change. Repeat against the large populated workload.

## Dependencies / Cross-Issue Impact

#819 triggers the one-time upgrade. #822 blocks #493 and the integrated Center resource proof. The public CLI and MCP operations retain their contracts.

## Open Questions

None.

## Migration Plan

No schema or policy change is necessary for this storage fix. Existing complete generations remain readable under their original contract. Use normal refresh after #819, preserving authored state and the prior publication if refresh fails.

## Related publishers

The shared snapshot importer owns its guard through completion for both archive import and hydration. It uses generation rollback with its existing validation and prepublication checks. A normalized root in the incremental path set also selects full replacement. Validate every path before choosing full replacement so an invalid sibling cannot be hidden behind a root. Sparse changes and callers borrowing the guard continue to get local rollback.

## Rollback and adapter checks

The Linux issue branch passed 292 database tests and 96 CLI graph projection tests. With graph savepoints denied, late index creation failure and cancellation exercised both staged and in-memory input. A pinned reader retained the prior generation. After rollback, index definitions and previous data remained available and a fresh writer could retry. Cancellation during hydration left the candidate unpublished. The suite also exercised guard binding and borrowed replacement rollback. Terra High identified the snapshot and hydration paths during review. Both now share the owned operation.

On the integrated optimized Linux build at `01bcb73a`, the 192-file CLI upgrade took 1.509 seconds with 7,265,846 bytes of sampled anonymous scratch and 81,735,680 bytes of process writes. The next refresh took 45 ms with zero parsed files. In another fresh copy, stdio `atlas_watch_once` advanced generation 1 to 2 with 192 parsed files. Both CLI and MCP relations returned the call from `read31_191` to `read30_191` in the final file. A second MCP refresh stayed at generation 2 with zero parsed and indexed files and preserved that edge.

The transactional publication diagram already places graph writes under the shared generation guard and returns failures to the prior generation. The change removes an internal rollback layer within that boundary. It adds no new durable state or public operation.

## Populated upgrade result

On Linux, the integrated optimized binary at `01bcb73a` refreshed the same VS Code checkout from generation 300 under the automatic budget in 717.734 seconds. The command exited successfully and published complete generation 301. It indexed 16,022 text entries and parsed 12,696 of 12,697 symbol candidates. One exceeded the file size limit and none timed out. The result reported 535,169 symbols and 1,284,667 relations.

Samples at 100 ms intervals used the sum of open deleted file lengths, process write bytes, WAL length, resident memory and graph stage database file lengths. These are separate high-water marks and may miss brief peaks.

| Linux observation | Failed control | Integrated retry |
| --- | ---: | ---: |
| Anonymous temporary files | 19.99 GiB observed | 393.60 MiB |
| Process writes | 55.95 GiB observed | 29.67 GiB |
| Elapsed | about 31 minutes, deadline | 11 min 58 s, success |
| Active generation after exit | 300 | 301 |

The retry also reached 4,055.75 MiB WAL, 3,166.41 MiB staged database files and 2,676.77 MiB resident memory. Anonymous files alone do not measure total scratch. The control had competing pre-push activity. Two inactive development caches were reclaimed during the retry. Free-space changes and elapsed ratios cannot isolate the effect of this fix.

Read-only checks before and after compared project identity, approved purposes, Memory Atlas rows and graph index definitions. Their combined digest was unchanged, while the publication fingerprint changed. A subsequent refresh took 1.312 seconds, remained at 301, indexed and parsed zero files, and sampled zero WAL and anonymous scratch bytes. These observations cover this Linux fixture. Installed release verification remains under #493.

## Persisted graph checks

On complete generation 301, the CLI detailed outbound response for `atlasFixture/index.ts` matched the retained generation 220 response after removing only generation fields. Both returned the resolved import of `atlasFixture/read.ts`. This comparison uses an earlier matching source state, not a reconstruction of generation 300.

A read-only SQLite snapshot at 301 verified complete coverage and 2 occurrences for that entrypoint and 260 for VS Code's `src/vs/base/common/arrays.ts`. For all 262 occurrences the check read the relation by key, verified its source and each present target against their direction indexes, and checked the corresponding entity path index. All occurrence line ranges were within the saved files. The five resolved imports matched source spans and existing targets, including arraysFind, cancellation, errors and sequence. These are targeted persistence checks. The large command counters above describe parser output and do not establish whole-graph equivalence across policy changes.
