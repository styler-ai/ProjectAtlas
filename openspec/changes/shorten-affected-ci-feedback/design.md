# Design

## Context

The [planner on #861](https://github.com/styler-ai/ProjectAtlas/actions/runs/50652494527/job/156296978528) named only `openspec/issue-map.json` as shared test authority. IssueOps owns that map. The Python planner owns test selection. A delivery test also checks schema 2, the absence of the retired list of closed issues and the original Rust quality gate mapping.

## Goals / Non-Goals

Reduce time to a trustworthy merge result. Keep the existing crate graph, test domains, branch rules, runner images, checks, time budgets and package isolation. Avoid shared build artifacts and extra work on review events.

## Decisions

1. Route ordinary edits to the exact map through IssueOps. Keep the map invariants in the existing Python checks. Preserve fallback for structural changes and every additional owner selected by the diff. This keeps local and hosted selection together.
2. Keep normal native tests in the existing platform matrix. Run document measurements for each selected platform when the symbols crate is selected. Compile and run optimized current-read tests there only for compile rows. Both use the same release dependencies. Run the independent Windows shipping constructions together in their own job only for Windows compile rows.
3. Derive scheduling and verification from the trusted plan. Each job checks out its exact revision, installs the pinned toolchain and retains failure diagnostics. Keep the aggregate compatible with the accepted base and its bootstrap path. Preserve the existing metadata check for an unchanged base and head.
4. Compare the original diff and real hosted runs. Account for queueing, time to required results and summed runner time. Report limits when runner availability or the cost of a single test prevents a shorter wait.
5. Check the current PR head and resolve its owner before launching the matrix. The six dependency PRs from December 15 spent a combined 1,479 runner-minutes on Rust and native jobs after their repository checks failed. Reuse the IssueOps parser and live issue lookup. Keep milestone validation in the protected workflow so attaching a milestone never invalidates source work.

## Risks / Trade-offs

More jobs repeat checkout and setup. Sharing a Cargo target between independent shipping builds would invalidate the comparison. Keeping release tests on one runner limits duplication. A missing, skipped or failed required job must fail verification even if unrelated work succeeds.

## Migration Plan

The workflow edit selects complete proof under the accepted planner. After merge the updated planner can select a narrower run for ordinary OpenSpec edits. Revert the workflow, planner and policy changes together if coverage or scheduling regresses. No data migration is needed.

## Dependencies / Cross-Issue Impact

[#555](https://github.com/styler-ai/ProjectAtlas/issues/555) and [#560](https://github.com/styler-ai/ProjectAtlas/issues/560) established the planner and metadata behavior. #862 has no open prerequisite. Release owner #493 depends on it. The [CI diagram](../../../docs/projectatlas-3-architecture.md#affected-ci-proof-routing-and-release-backstop) owns the job flow.

## Open Questions

None.
