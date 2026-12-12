# Proposal

## Why

An agent inspecting source relations must be able to find the specification that actually documents that source and each endpoint's accepted purpose. Generic Markdown extraction, a supported `documented_by` view, or a passing synthetic fixture does not prove that actual OpenSpec files are correctly connected and visible in the normal agent workflow.

## What Changes

- Verify representative actual OpenSpec/source pairs through the existing canonical `documents` fact and its inbound `documented_by` view, including file-first traversal, exact provenance and multiple applicable specifications.
- Make the supported source-dependency plus specification navigation recipe explicit, including classification, direction, filters, bounds and continuations. Preserve omitted-selection legacy behavior; require no new endpoint or broad default change merely for this verification.
- Verify that source and document purposes are projected from their own authoritative owners at query time, with correct approval/provenance and truthful unavailable or non-local states.
- Distinguish missing authored references, unsupported syntax, stale indexes, partial coverage, parser/resolver defects, filtering and purpose projection. Fix confirmed defects at their existing owners, including equivalent affected variants.
- Reconcile real repository references, focused skill guidance, architecture and causal full/incremental/platform proof. If the existing implementation is correct, retain it and add only missing references, guidance or proof.

## Capabilities

### New Capabilities

- `specification-source-traceability`: observable, purpose-aware, bidirectional specification/source navigation and its end-to-end acceptance contract using the existing documentation graph.

### Modified Capabilities

None. Existing classification, canonical document relations, purpose ownership, bounds, root isolation and publication contracts remain constraints. Their implementation is reused rather than duplicated.

## Impact

Markdown extraction in `projectatlas-symbols`; document normalization/resolution/publication in the CLI runtime; normalized graph and purpose reads in `projectatlas-db`; bounded relation composition in `projectatlas-service`; CLI JSON/TOON and MCP; actual OpenSpec references, tests and focused shipped graph-navigation guidance. No new dependency, crate, schema, database, persisted inverse edge or inference service is planned.

## Release Scope

#751 is the first Architecture Steering Center prerequisite in v0.6.0-rc1. Reconcile the accepted main baseline and native release graph before implementation. Verify explicit links in both directions before #466 and #767 consume them. #493 owns installed release acceptance.

## Non-Goals

- Inferring implementation ownership or conformance from prose, embeddings, matching names, file age or purpose text.
- Treating every documentation mention as a normative specification or forcing one specification per source file.
- Replacing canonical `documents` storage, adding a second inverse graph, or copying separately authored purposes into graph rows.
- Resetting an atlas, merging sibling state, narrowing supported local paths, or hiding missing/partial/stale evidence.
- Expanding this issue into general post-compaction or dead-code-review skill design; that separate requested guidance is owned by RC1 release/skill work.
