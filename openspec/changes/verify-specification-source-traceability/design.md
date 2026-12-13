# Design

## Context

See [proposal.md](proposal.md) for intent and release scope. #440 introduced classified documentation relations and #461 established canonical file anchoring, retained heading occurrences and explicit no-candidate coverage. Current source already contains a `documented_by` inbound view and query-time purpose projection. #751 verifies their real specification/source integration; it does not start from an assumed parser or storage defect.

The planning baseline is accepted `main` at `84a00144bc1f35ab2c6ff4770181ed0a0983d774`. Implementation must rebase onto the accepted RC1 release baseline under task 1.2 and recheck affected facts. A spot check against an indexing specification returned a truncated page with an unresolved reference and unavailable purpose; that is insufficient evidence of absence or a product bug.

## Goals / Non-Goals

**Goals:** expose the actual declared specifications and their exact implementation targets through a usable bounded agent recipe; project each endpoint's accepted purpose correctly; distinguish authoring gaps, unsupported references, stale projections and defects; preserve root, generation, compatibility and failure contracts.

**Non-goals:** semantic inference, automatic proof of conformance, a new graph engine, new schema, duplicate inverse storage, a mandatory new tool or direction enum, or unrelated agent-workflow redesign. General post-compaction and code-reflection guidance is a separate release/skill concern.

## Existing ownership and architecture

Reuse the existing views:

- [Canonical documentation relation projection](../../../docs/projectatlas-3-architecture.md#canonical-documentation-relation-projection).
- [Classified documentation and worktree navigation](../../../docs/projectatlas-3-architecture.md#classified-documentation-and-worktree-navigation).

No new runtime boundary is proposed, so these existing canonical views remain the architecture authority. Add or change a diagram only if a confirmed implementation fix changes that ownership or flow, and then render and visually review it.

| Responsibility | Existing owner to inspect | Required boundary |
| --- | --- | --- |
| Explicit Markdown destinations, headings and spans | `crates/projectatlas-symbols/src/markdown.rs` | Bounded parser-proven facts; no prose or name inference. |
| Target normalization, admission, resolution and affected publication | `crates/projectatlas-cli/src/runtime/graph_projection.rs` | Exact indexed identity, existing root/policy checks and atomic complete publication. |
| Canonical graph identities, adjacency, occurrences and coverage | `crates/projectatlas-db/src/repository_graph.rs` and the existing storage API | One `documents` fact; indexed outbound/inbound access; no stored inverse. |
| Detailed relation composition and purpose projection | `crates/projectatlas-service/src/relations.rs` | Typed inbound view, bounded traversal and batched authoritative endpoint purpose reads. |
| CLI/MCP rendering and continuation schema | Existing relation adapters and registries | Semantic JSON/TOON/MCP parity and exact root/generation/purpose binding. |
| Actual specifications and approved responsibilities | Repository OpenSpec files, accepted issue ownership and purpose APIs | Explicit reviewed association; document links do not prove semantic conformance. |
| Shipped graph-navigation guidance | `plugins/projectatlas/skills/projectatlas/SKILL.md` and its `references/short-cli.md` | Teach the bounded dependency/specification recipe and its purpose/coverage limits; do not edit an installed cache as a shipping change. |
| Installed/worktree acceptance | Existing CLI E2E owners, including `crates/projectatlas-cli/tests/e2e_worktrees.rs` | Real commands and MCP calls against isolated fixtures and actual repository pairs. |

These paths identify responsibilities, not a prohibition on fixing another confirmed manifestation at its shared owner. Trace current callers and registries before selecting edits.

## Decisions

### 1. Verify author intent before changing graph machinery

Inventory representative actual specification/source pairs from the repository's declared specification context and OpenSpec artifacts. Read the requirements and owning implementation responsibility to approve the pairing. A file existing at a referenced path is necessary but does not establish that it is the implementation described by the requirement.

Use supported explicit repository-local Markdown links or code references already accepted by the extractor. This change's delta spec includes ordinary relative links to the existing owners as an inspectable example. If a real specification lacks an authoritative reference, repair the actual document; do not insert a correct link only into a test fixture and claim the repository is integrated.

Keep multiple applicable specifications. A reference to historical or proposed work remains a reference, not proof of current normative authority. Use the repository's declared lifecycle context; do not manufacture status from a filename, modification time or purpose similarity. Follow the source and specification slices for semantic review.

This requires no new lifecycle classification field. Existing paths, occurrence evidence and the repository's declared specification context guide the agent; unavailable lifecycle authority remains unknown rather than an inferred wire value.

Alternative rejected: an inference layer matching document prose, names or purposes to code. It would turn uncertain ownership into false graph facts and is outside this issue.

### 2. Reuse canonical facts and purpose ownership

Keep document-file ownership of the canonical `documents` relation. Retain headings and exact occurrence spans as evidence. The inbound `documented_by` wire view is a projection of that same fact. File-first queries must not require a hidden heading lookup, and repeated headings must not multiply logical edges.

The current relation-purpose contract has `approved`, `unavailable` and `not_applicable` states. An unreviewed suggestion must not appear as approved. Resolve each local endpoint to its own accepted purpose at query time and retain its actual path, status and provenance. Editing a purpose changes authored-purpose revision, not the graph's logical identity; a new read must observe it without rebuilding the graph, while an old continuation remains revision-bound.

Alternative rejected: copying purpose strings into each graph row or persisting an inverse edge. Both create a second refresh authority and stale-data risk.

### 3. Define a usable recipe with existing directional surfaces

The inspected CLI supports `outbound` and `inbound`; it does not have a `both` direction. Reuse two bounded views rather than inventing a new enum or endpoint for this issue:

```bash
atlas symbols relations --view detailed --file <source-path> --direction outbound --content-selection source --limit 10
atlas symbols relations --view detailed --file <source-path> --direction inbound --relation documents --content-selection both --include-occurrences --limit 10
```

MCP uses equivalent `atlas_symbol_relations` arguments with the same explicit `worktree` or `project_path`, `view: "detailed"`, file and bounds. The specification branch uses `direction: "inbound"`, `relation: "documents"`, `content_selection: "both"` and bounded occurrences. Outbound traversal of the returned specification uses the same document family and exact root to confirm its implementation target.

The skill must explain when each view is needed, how to follow the returned document/source selectors, and why an outbound source-only result cannot prove that no specification exists. Preserve legacy omitted-selection behavior. Do not expand or change unrelated default output. If a future implementation already provides an equivalent composite view, verify and reuse it without requiring another API.

Do not silently merge results from different roots, generations or purpose revisions. Inspect each page's identities, relation-specific coverage and typed continuation. On staleness, perform the recommended bounded recovery and repeat only the affected view. A user-requested specification context must not end with a source-only page and no explanation or next step.

### 4. Classify failures at the owning boundary

| Observed state | Disposition and owner |
| --- | --- |
| No supported authored reference | Document-authoring gap; add a reviewed explicit reference if required by the actual specification. |
| Complete extraction with no candidates | Truthful document zero-coverage state, not proof that the requirement has no implementation. |
| Unsupported, dynamic or ambiguous reference | Preserve typed unsupported/unresolved evidence; document scope instead of guessing. |
| Stale index or purpose revision | Use existing refresh/restart guidance and preserve the prior publication. |
| Wrong normalization, target, occurrence or file anchoring | Reproduce and fix the parser/resolver/projection owner, covering equivalent callers and variants. |
| Edge stored but absent in the documented request | Repair selection, directional traversal, adapter projection or guidance at the confirmed owner. |
| Correct edge but wrong or stale purpose | Repair authoritative endpoint lookup/revision handling; preserve graph identity and approval semantics. |

If all current runtime behavior is correct, retain it. Missing authoring, documentation or coverage is sufficient work when it is the actual gap. Do not create a gratuitous production change to justify the issue.

### 5. Preserve data, resource and compatibility contracts

SQLite remains the project-local engine and normalized graph owner. Reuse current source-first/target-first indexes, prepared bounded adjacency, batch endpoint hydration and publication transactions. Do not materialize the full graph or add per-row purpose queries. A high-fan-out document and many documents pointing to one source must remain bounded with truthful continuation and work counters.

Keep approved purposes separately authored. Full/incremental refresh must publish canonical relations, occurrences, coverage and classification consistently, remove stale affected edges and preserve unrelated purposes. Source or target edit/rename/delete/ignore changes must converge with a complete rebuild. Cancellation, concurrent changes, errors and incompatible state must retain the last complete generation and an adequate retry path.

No migration or derivation bump is presumed. If a confirmed fix changes persisted derived semantics, use the existing contract-invalidation owner and prove supported upgrade, reopen, rollback/recovery and purpose retention before accepting the change. A schema or dependency proposal would require its own measured necessity and review before adoption.

### 6. Verify RC1 dependencies

#751 is the first Architecture Steering Center prerequisite in v0.6.0-rc1. Reconcile the accepted main baseline and native release graph before implementation. Verify explicit links in both directions before #466 and #767 consume them. #493 owns installed release acceptance.

## Verification matrix

| Boundary | Positive proof | Negative/failure proof |
| --- | --- | --- |
| Actual repository pairs | Unmodified copies of reviewed committed OpenSpec/source references; exact targets and both directions. | A specification with no authored link remains a reported gap; unrelated same-named files are not substituted. |
| Headings and occurrences | File-first ownership, supported heading selectors and repeated occurrences. | Wrong/unsupported fragments and duplicate names retain typed outcomes; no convenient fallback. |
| Agent recipe | Source dependency view plus inbound specifications and outbound confirmation through JSON/TOON/MCP. | Source-only defaults or wrong filters are not reported as complete specification absence. |
| Purpose ownership | Distinct accepted source/document purposes and actual provenance; update via purpose API without graph rebuild. | Missing/unapproved/non-local states; wrong-endpoint copying; stale purpose-bound continuation. |
| Lifecycle and coverage | Multiple applicable specifications, declared lifecycle context, complete document zero. | Historical/unknown authority, failed/partial parsing and bounded/truncated pages never become absence or conformance claims. |
| Incremental publication | Add/edit/rename/delete/ignore changes on both endpoints converge with full rebuild. | Injected failure/cancellation/concurrent mutation preserves prior generation, identity and purposes; adequate retry succeeds. |
| Root and platform | Plain/Git/linked projects; Windows/Linux/macOS Intel/ARM; supported native paths and aliases. | Wrong/missing root, ignored/outside/indirect targets and sibling divergence; no implicit init/reset or private-path disclosure. |
| Upgrade and resources | Supported predecessor/reopen behavior and bounded high-fan-out traversal with indexed/batched reads. | Stale derived semantics, unsupported state, byte/deadline limits and accidental N+1/whole-graph work. |

One coherent test may cover several rows. Reuse verified evidence when its behavioral inputs are unchanged; do not require a unique test ID or repeated full campaign for each row. Actual named execution and meaningful assertions are required; zero matched tests, help/schema-only output and a feature declaration are insufficient.

## Gates and handoff

Strict OpenSpec and owner-scoped IssueOps must pass for this packet. Implementation follows the repository's affected-check planner and normal hooks. Rust changes retain locked formatting, all-target/all-feature check and Clippy, appropriate unit/integration/E2E, doctests and warning-clean rustdoc. Reuse the current holistic command when relevant:

```bash
cargo test --locked -p projectatlas-cli --test e2e_worktrees holistic_agent_worktree_flow_keeps_local_atlases_isolated_across_cli_watch_and_mcp -- --exact --include-ignored --nocapture
```

Extend/reuse the owning parser, real SQLite and service tests for the matrix, plus actual installed CLI/MCP proof and all four native platforms where relevant behavior differs. Registry-derived selectors must actually run. Changes to hot query/publication work require representative bounded measurements; a prose-only/reference fix does not justify a new numerical campaign.

Before closing, reconcile the issue, tasks, spec, actual source, architecture and graph-specific shipped guidance. Complete the five ordered independent acceptance reviews only after all implementation tasks pass. Record defect root causes, broader surfaces checked, reused evidence, deliberate unsupported scope and remaining uncertainty.

## Risks / Trade-offs

- Static links do not prove semantic conformance: preserve provenance and require source/spec follow-through.
- A purpose suggestion can look authoritative: expose only the current accepted owner through the relation contract.
- Unbounded document fan-out can hide a correct link: preserve limits and exact continuations; test complete bounded traversal.
- Stale references can survive a target move: prove affected closure/full convergence and supported upgrade repair.
- Avoid premature publication by retaining #751 as a direct blocker of #493 through acceptance.

## Open Questions

None. Runtime edits are conditional on reproduced defects; the required behavior, ownership, bounded interfaces, acceptance matrix and v0.6.0 RC1 activation condition are specified.

## Source-link verification

The documentation graph and file traversal specifications described behavior without linking to the owning files. Their example paths could yield unresolved references. Neither specification supplied a backlink to the relation service. Adding five static links made the Markdown extractor, graph publisher, repository graph store and relation service reachable. No change to parser semantics, graph storage, upgrade behavior or query defaults was needed.

The packaged navigation test uses unchanged copies of the two specifications and the relation service. It checks a resolved source call, both document backlinks, exact authored spans, distinct endpoint purposes and purpose-bound cursor invalidation through the existing adapters. Follow the returned continuation even on an empty filtered page. A work limit can stop traversal before the first matching edge.

On Linux, the staged runtime resolved all five new links in both directions in the full checkout. Two linked checkouts with copies of the six files reproduced the same links. Editing, removing, restoring and ignoring a specification changed the inbound set only in the selected checkout. Renaming the target removed the binding. Restoration recovered it. Incremental and full reads agreed on the inbound set after each specification transition and target restoration. Purpose approvals were verified through the local API and remain private to that checkout. Other installations may report unavailable purposes.

### Verification boundaries

On Linux the staged native RC1 runtime with SHA-256 `12c51d1faee77993591a24f60f0af980842d4fda918a1c2f9d0e3f8c2517dc88` also passed `classified_document_navigation_agrees_across_cli_and_mcp` through the test harness's executable override. The portable fixture checks the two links to the relation service. The full-checkout and linked-checkout runs above check all five links. The linked inbound counts across edit, restore, target restoration, removal, restoration, ignore and unignore were 1, 2, 2, 1, 2, 1, 2 across the recorded comparisons. The installed release rehearsal under the parent remains separate.

The local pre-push suite at `93328de0` exercised the unchanged owners. These checks complement the repository-specific assertions.

| Boundary | Passing checks |
| --- | --- |
| Headings and occurrences | `document_rows_resolve_exact_files_and_headings_with_typed_absence` and `document_rows_use_file_identity_and_deduplicate_across_headings` |
| Partial coverage and changing targets | `partial_markdown_limit_persists_without_losing_complete_publication` and `observed_mcp_reconciles_document_only_target_changes` |
| Concurrent changes and cancellation | `publication_revalidation_rejects_source_policy_and_import_drift`, `full_stage_admits_siblings_and_reopens_typed_rejections_with_cancel_retry` and `scan_and_watch_preserve_atomic_publication_across_roots` |
| Real SQLite and bounded reads | `document_relations_require_closed_reasons_and_reuse_indexed_inbound_reads` and `high_fanout_document_refresh_has_bounded_sql_and_changed_rows` |
| Reopen and predecessor selection | `closed_resolution_states_survive_sqlite_publication_and_reopen`, `schema_twentyone_upgrade_discards_unreconstructable_rejection_identity_and_reopens` and `supported_predecessor_recovery_preserves_explicit_database_selection` |

Full CI runs the exact classified navigation test on Linux, Windows and both macOS architectures. Narrow navigation jobs retain it as well. A successful compilation alone cannot establish that the real links resolved.

### Upgrade, endpoint changes and read bounds

On Linux the published v0.5.1 executable (SHA-256 `b9975ef187de4e1473ad36bc82810f2989a47e55ee1eed593d37da21e1a4e607`) indexed both specifications and the four target files from `8c74dfd5` in a disposable checkout. The five document links resolved in both directions. The CLI approved distinct purposes for the documentation graph specification and relation service. Opening that database with the staged RC1 executable above reported the schema 23 to 24 migration and directed the operator to `projectatlas init`. Following that recovery retained the project identity, both approved purposes and all five bidirectional CLI links. A new MCP process returned the relation service pair in both directions. Decoding the TOON rows confirmed both exact paths, approved agent purposes and the inbound documented_by view at graph generation 2 and purpose revision 5.

The same checkout then exercised a source edit, deletion, restoration, ignore and unignore. After each step, the incremental outbound target set matched a full scan. Moving the specification replaced its inbound path and matched a full scan. Restoring it recovered all five links. Reopening the CLI and MCP again retained the project identity, purposes and relation service pair at graph generation 16 and purpose revision 5.

The passing local suite at `8c74dfd5` provides separate controls for each boundary.

| Boundary | Executed evidence |
| --- | --- |
| Derived graph convergence and cancellation | `incremental_refreshes_converge_with_clean_scan_results` compares graph state through fixture changes and checks preservation and retry after a deadline. |
| Purpose hydration and SQL growth | `detailed_relation_storage_statements_are_indexed_and_batch_bounded` traces one owner, one full chunk and two chunks. `cursor_hydration_is_ordered_bounded_and_fail_closed` checks ordered cursor hydration. |
| Service and rendering | `detailed_relations_are_node_simple_ranked_and_purpose_aware` checks purpose revision invalidation, bounded traversal and expiry before rendering. `confidence_and_output_limits_fail_bounded` and `detailed_relation_cli_bounds_the_exact_json_envelope` check service and encoded adapter limits. |
| Paging and classification | `detailed_relation_pages_preserve_extended_inbound_symbol_and_parallel_behavior` and `classified_relations_preserve_legacy_defaults_and_stop_cross_class_frontiers` cover paging and class filtering. |

### Native proof and architecture reconciliation

[PR #816](https://github.com/styler-ai/ProjectAtlas/pull/816) merged as `0ae61f5d` with the tested tree from `8c74dfd5`. The native specification-link step passed on [Linux](https://github.com/styler-ai/ProjectAtlas/actions/runs/49115173925/job/151083878263), [Windows](https://github.com/styler-ai/ProjectAtlas/actions/runs/49115173925/job/151083878221), [Intel macOS](https://github.com/styler-ai/ProjectAtlas/actions/runs/49115173925/job/151083878174) and [Apple Silicon](https://github.com/styler-ai/ProjectAtlas/actions/runs/49115173925/job/151083878287). The [metadata check](https://github.com/styler-ai/ProjectAtlas/actions/runs/49121668808) also passed. The PR records the independent assessment of the separate CodeQL annotation on workflow checkout.

The [navigation view](../../../docs/projectatlas-3-architecture.md#classified-documentation-and-worktree-navigation) now separates a checkout's published graph from its independently revised purposes. Review found obsolete schema labels in the existing diagrams. The database ownership, physical graph, document projection and worktree views were rendered and reviewed together. Historical migration numbers remain in the schema inventory. These checks cover source traceability. The combined RC1 installation and viewer checks remain with the release owner.

Task 3.2 follows the checklist order in the [workflow](../../../docs/workflow.md). First resolve implementation findings and verify the affected behavior and documentation. Then record the five independent acceptance decisions in order on the issue. The acceptance PR must pass its own checks before merge and native closure.
