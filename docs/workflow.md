# Purpose: Document ProjectAtlas local workflow troubleshooting and verification commands.

# Workflow and Troubleshooting

ProjectAtlas is designed to run locally with a project-local SQLite atlas and on-demand map responses.

## Recommended workflow

1. `projectatlas init` (first-time setup, initial scan/index, generated MCP configs, and purpose handoff).
2. Refresh with `atlas_watch_once`, `atlas_scan`, `projectatlas watch --once`, or `projectatlas scan` only when the SQLite index may be stale.
3. For task-directed MCP work, call `atlas_session_brief` once with the task and `compact: true`, then follow its returned summary, search, relation, health, or slice request directly.
4. Use `atlas_overview` → `atlas_folders` → `atlas_files`, or their CLI equivalents, only when session brief is unavailable, returns no actionable candidate, or broad repository structure is itself the task.
5. Copy returned selectors into `atlas_slice`; use the manual CLI summary/outline/slice funnel only as a fallback.
6. Run `projectatlas config --print` when effective scan, purpose, or exclusion policy is unclear.
7. Run `projectatlas lint --report-untracked --purpose-level low`.
8. Run `projectatlas map` only when the current AtlasMap response is explicitly needed.
9. Open a PR that references the GitHub issue (CI requires `#NNN` in title or body).
10. Install git hooks by copying or linking files from `.githooks/` into `.git/hooks/`.

For long local sessions, run `projectatlas watch` from the project root. It uses event-backed `notify`
watching with debounce/exclude handling and falls back to portable polling when the platform watcher is
unavailable. Ordinary file edits use partial SQLite/symbol refresh; directory/root/ignore-rule events use a
full scan for correctness. For bounded agent refreshes after edits, use `projectatlas watch --once` or MCP
`atlas_watch_once`.

Continuous watch retries a briefly absent selected source root up to three times,
waiting the configured interval between attempts under the original refresh budget.
After replacement, native watch restores recursive coverage and reconciles the full
source state. Keep the database and configuration outside a root that will be
replaced. Persistent absence, unrelated I/O failures and identity mismatches remain
errors; explicit one-shot CLI/MCP refresh retains its normal refusal and retry behavior.

Exact line slices validate the file through the atlas database, then read the current file from disk. Symbol slices
use the stored symbol ranges, then read current disk content, so keep the watcher running during active edits if
symbol-level slices matter.

## Local and complete verification

The pre-push hook validates the exact clean candidate first, then uses
`.github/scripts/affected-ci-proof.py` to run only the repository, Rust package
or test target, dependency, and local ProjectAtlas checks that can detect a
defect in that change. Unknown paths and changes to shared proof authorities
select a full plan. The hook reuses installed Mermaid dependencies
and runs `npm audit` only for dependency inputs or explicit drift checks.

Candidate pushes keep formatting, compilation, Clippy, unit and binary tests,
documentation, short integration checks and the filtered parser harness.
The hook prints any selected `e2e_*` suites that still need hosted verification.
Opening or updating a PR starts those tests. A branch without a PR has only
local results. Direct pushes to main require the full workspace locally.
A direct dev push also keeps its selected end-to-end tests local.

To reproduce a selected test locally, use its name from the hook or job log.
For example, the following runs the entire navigation target.

```bash
cargo test --locked -p projectatlas-cli --all-features --test e2e_navigation
```

Run the complete local suite only for an explicit drift or release boundary:

```bash
cargo fmt --all --check
cargo check --workspace --all-targets --all-features --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
cargo test --doc --workspace --all-features --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --locked
cargo run --locked -p projectatlas-lints --bin cargo-projectatlas-lints -- strict-strings
cargo deny --locked --all-features check -D warnings
npm ci --ignore-scripts --no-audit --prefix .github/mermaid-parser
npm test --prefix .github/mermaid-parser
npm audit --omit=dev --audit-level=low --prefix .github/mermaid-parser
python3 .github/scripts/issue-checklists.py --self-test
python3 .github/scripts/test-optional-parser-proof-inputs.py
python3 .github/scripts/issue-checklists.py --repo "$(gh repo view --json nameWithOwner --jq .nameWithOwner)" --root . --issue-map openspec/issue-map.json
cargo run --locked -p projectatlas-cli -- --format json scan .
cargo run --locked -p projectatlas-cli -- lint --report-untracked --purpose-level low
```

The shared Rust preflight prefers canonical Cargo-home proxies and accepts native
package-managed bundles only after exact Rustup backing checks. On macOS,
installation can prepare Homebrew's native libexec aliases after matching every
selected wrapper to that exact formula. Version, override and commit checks remain
required. Successful hosted preparation carries the native path and Homebrew
fallback settings to later steps; read-only checks and offline self-tests do not
publish environment changes.

## Rust dependency management

The root `[workspace.dependencies]` table owns every direct dependency version used by the seven ProjectAtlas workspace crates. Member manifests inherit those entries with `workspace = true`; fixture manifests remain independent because they model repositories ProjectAtlas scans rather than packages ProjectAtlas builds.

Use Cargo and the committed `Cargo.lock` as the complete dependency inventory:

```bash
cargo metadata --locked --offline --format-version 1
cargo tree --workspace --all-features --locked
cargo tree --duplicates --workspace --all-features --locked
cargo deny --locked --all-features check -D warnings
```

The offline metadata command is a deterministic inspection step after the normal locked fetch or build path. It is not a network bootstrap command, and its output is not committed as a second dependency ledger.

For a bounded manual update or Dependabot review:

1. Trace ownership with `cargo tree -i <crate> --workspace --all-features --locked`.
2. Change the version once in root `[workspace.dependencies]`, or run `cargo update -p <crate> --precise <version>` when only the lockfile resolution changes.
3. Review `git diff -- Cargo.toml Cargo.lock` and every affected member manifest.
4. Check the repository Rust toolchain and the dependency's MSRV, default and added features, license, advisories, registry or Git source, duplicate paths, upstream changelog, and breaking changes.
5. Run the focused repository-policy E2E test, the dependency inventory and deny commands above, and the ordinary locked workspace gates.

Weekly Cargo and GitHub Actions Dependabot updates target `main`; only Cargo minor and patch updates are grouped, majors remain separate, and no repository automation merges them. Dependency pull requests follow the same review and locked workspace gates as other changes. Obsolete automated pull requests against the retired `dev` release line are explicitly closed or superseded rather than merged into a release milestone as cleanup.

## Lean implementation and IssueOps

ProjectAtlas uses the implementation loop that produced v0.3.26:

1. Implement a meaningful compiling behavior slice.
2. Add or update the smallest focused unit, integration, E2E, smoke, or validation test appropriate to the risk. One coherent test may cover several related tasks.
3. Run the ordinary locked Rust/workspace gates.
4. Commit and integrate significant working slices into `main` through reviewed pull requests.
5. Use normal CI and review, then synchronize the local OpenSpec checklist with its mapped GitHub issue.

Task completion does not require unique test identifiers, task-level verification plans or ledgers, commit receipts, rendered evidence comments, hosted links per checkbox, or post-merge issue sealing. When useful, keep one compact shared behavior-coverage row in the issue with clickable owning test definitions and the passed test command. One test may cover several tasks, and several tests may jointly cover one coherent task. GitHub Actions already records normal hosted outcomes.

Open mapped issues keep the concise v0.3.26 #305 planning shape: `Why`, `What Changes`, `Capabilities`, `Architecture Diagrams`, `Release Scope`, `Non-Goals`, `Pre-Mortem`, exactly one `Implementation Tasks` section, and exactly one canonical `Acceptance and Review Tasks` section. Generic issue forms collect the substantive packet but deliberately omit both authoritative task sections; add them only after a real OpenSpec mapping supplies task authority. `Implementation Tasks` mirrors the mapped local `openspec/changes/<id>/tasks.md` owner slice exactly; it does not need to end with the historical architecture-review row, while any existing row remains preserved. Implementation tasks are live progress: check each row immediately after its behavior and required task-level proof pass, and reopen it immediately when review finds the implementation partial, resetting all acceptance/review rows. The acceptance section has exactly five ordered outcome-oriented review tasks and remains unchecked until implementation is complete, then advances only as a checked prefix. `Architecture Diagrams` either contains a durable HTTPS link to a versioned `docs/*.md#user-content-heading` view on `main` in this repository or records exactly `N/A: <reason>` as a conscious no-architecture-change decision. The `user-content-` prefix targets GitHub's rendered heading ID directly instead of relying on client-side fragment rewriting. Every linked heading's own section must contain a closed fenced `mermaid` block that passes the repository-locked Mermaid syntax parser; a heading, prose, empty or declaration-only fence, or invalid Mermaid does not satisfy the gate. The acceptance specification/architecture task compares the completed implementation with those diagrams and updates either side until they agree, or reconfirms the reasoned `N/A`. The pre-mortem lists likely failures and visible mitigation checkboxes. Each mitigation ends with its owning task IDs, for example `(Implementation tasks: 2.1, 4.3)`, and is checked exactly when all referenced tasks are checked. Already closed mapped issues remain untouched and inert without retroactive acceptance or body validation; reopening an old issue requires the current two-list contract. This reuses the implementation checklist; it does not create mitigation-specific tests, receipts, or evidence artifacts.

Assign an open issue to a canonical `vMAJOR.MINOR.PATCH-00` release milestone only when it has exactly `status:ready`, exactly one accepted `complexity:*` label, a local OpenSpec mapping, exactly one non-empty copy of every required proposal and design section, complete delta-spec/task artifacts, explicit dependency and cross-issue impact, no unresolved open questions, checked contract tasks, synchronized implementation and acceptance sections, and architecture evidence. The issue-event IssueOps workflow enforces this implementation-ready boundary. `--milestone` remains the strict all-issues-closed closeout gate. The release workflow uses `--publication-version <canonical-tag>` instead: it derives the stable milestone and permits only the declared release owner to remain open while every child is closed. The existing `release_graphs` declaration must be valid and exactly match native milestone membership. A closed release owner is admitted only for an existing non-draft release with matching tag/classification and a remote tag commit equal to the candidate. Historical milestones without a release graph retain all-closed behavior. Both modes retain native closed-history handling and the active two-list contract for open mapped work; publication admission never completes the owner's remaining release tasks. The publish job repeats the complete admission check immediately before both release creation and asset upload, so readiness changes during packaging fail before mutation.

Ordinary pull requests require exact local/GitHub checklist synchronization but do not require the whole release milestone to be complete. Full milestone checklist completion is a release-only gate. SHA-pinned Actions, locked Cargo commands, least privilege, parser/package/signature/digest validation, release checksums, and other executable integrity controls remain independent of task bookkeeping.

Pull-request IssueOps resolves exactly one owning issue from the existing PR reference syntax. It compares that open issue's candidate implementation-task slice with mutable live state, while requiring every unrelated open mapped task slice to remain identical to the accepted PR base and excluding closed unrelated history; missing or ambiguous ownership and unreadable base authority fail closed. Pushes to `main` and milestone/release validation retain the complete active live-state comparison plus the applicable publication or closeout state gate, while ordinary issue events retain their affected-issue `--planned-issue` scope.

Local candidate-branch IssueOps consumes Git's four-field pre-push ref-update records. Exactly one update targeting `refs/heads/main` selects global validation regardless of the checkout branch; exactly one non-main `refs/heads/*` target may select candidate mode when its non-zero local object ID equals the validated checked-out `HEAD`. Zero or multiple updates, including mixed main/candidate pushes, plus deletions, malformed, or unsupported records fail closed before owner or base extraction. A candidate worktree must also have no tracked, staged, or non-ignored untracked changes and no tracked index entries marked `assume-unchanged` or `skip-worktree` as early mutation guards. Candidate content authority is the submitted Git tree: the checker validates object IDs against the repository's SHA-1 or SHA-256 object format and reads the issue map, mapped task files, and linked regular Markdown architecture documents directly from their exact tree blobs. The candidate route then validates every post-base commit subject, including issue-owned merge commits, requiring exactly one well-formed same-owner `(#NNN)` reference with no unmatched `(#` fragment before resolving exactly one mapped open owner and running the same owner/live and unrelated/base comparison with `--candidate-issue`. Empty, blank, unreferenced, malformed, unmatched, multiple, or different references, closed or unmapped ownership, missing or unreadable accepted-base authority, dirty candidate state, hidden tracked index state, or a linked document absent from the candidate tree fail closed. The hook keeps the planner self-test, IssueOps, and every selected quality gate mandatory; it does not run unrelated builds or tests.

Commit identity is provenance, not a general test invalidation key. After a commit-only or metadata-only change, rerun cheap OpenSpec, IssueOps, review, topology, and release-policy checks, then reuse passed expensive proof whose behavior-relevant source, dependency, lockfile, toolchain, workflow, packaging, configuration, platform, and immutable artifact identities are unchanged. Unknown changes fail closed and every affected test or construction reruns.

## Issue hygiene

- Every issue should carry a `type:*` label plus a `priority:*` and `status:*` label.
- Every open issue, including unmapped backlog work, carries exactly one of `complexity:low`, `complexity:medium`, `complexity:high`, or `complexity:very-high`. IssueOps validates only vocabulary and cardinality; it does not infer complexity or select a reviewer/model.
- Use `status:backlog` for unscheduled work.
- Any issue referenced by a PR must be assigned to the target release milestone (CI enforces this).
- Keep public issues/PRs/release notes free of private or internal-only details (release notes are generated from PR text).
- Keep issue completion free of commit/SHA permalink evidence and OpenSpec commit-link blocks; immutable Action pins and release checksums/signatures remain required integrity controls.

## Review expectations

- At least one approval is required before merging.
- Automated reviews (Codex/Copilot) should be checked via `gh pr view <PR> --comments`
  or `gh pr view <PR> --json reviews`.

## Documentation site

- `04-Docs` builds the public landing page with agent-integration, worktree-continuity, and architecture entry points, Rust API docs, plus the generated Language & Ecosystem Support page from the same catalog identity as `docs/language-support.md`, then deploys `target/doc` to GitHub Pages.
- Each Pages deployment selects the documentation archive uploaded by its own run attempt. A retry can leave earlier artifacts in the same run. For a run that predates attempt-specific names, dispatch a fresh workflow on current main if multiple archives prevent a retry.
- GitHub Pages should be configured for GitHub Actions deployment.

## Branching

- Open change branches and pull requests against `main`; `main` is the active integration and release authority.
- Retain `dev` only while durable historical links or an explicit migration require it; dependency and release automation do not target it.
- Update the Cargo workspace version in `Cargo.toml`.
- Pushes to `main` automatically dispatch a release for an exact stable `MAJOR.MINOR.PATCH` or candidate `MAJOR.MINOR.PATCH-rcN` workspace version when the tag is absent and the clean optional-parser handoff is input-compatible with the exact pushed commit. Merge-commit, squash, and rebase histories use that same commit-bound rule. Canonical Cargo development versions `MAJOR.MINOR.PATCH-dev.N` do not dispatch; malformed versions fail closed.
- Publish at least `-rc1` before promoting a release series to its final stable version. The release gate refuses a final version unless the highest published non-draft RC for the same base version is an ancestor of the final head, and refuses a late RC after that stable tag exists. RCs are non-draft GitHub prereleases created with Latest disabled, so GitHub Latest stays on the preceding stable release. The final stable release is a normal release and becomes Latest.
- Keep exact hosted tag/release/Latest verification in the release operation after all mapped milestone implementation issues are closed. Implementation checklists prove generic policy and prepublication packages; they must not require the hosted release whose prepublication milestone gate they block.
- Release notes for every RC and the final stable promotion use the preceding stable tag as their baseline. Later candidates and the final notes therefore remain cumulative across the entire release series without duplicating an RC as the history baseline.
- Release archives are published with a `SHA256SUMS` asset. If the clean-main seed producer supplies the optional exact-tag `projectatlas-main-atlas-seed-<tag>-<snapshot-digest>.tar.zst` and matching `.manifest.json`, release staging validates the pair and checksums both without opening or modifying the seed. Verify downloaded assets with `sha256sum -c SHA256SUMS` or `shasum -a 256 -c SHA256SUMS`.

### GitHub page and documentation site updates

README text, artwork, charts, and documentation-site content can be updated through normal pull requests without a new product release. Keep the workspace and plugin versions unchanged for these page-only updates. GitHub renders the README when the change merges, and `04-docs.yml` republishes the documentation site from `main`. For an already published version, the tag-exists check in `03-auto-release.yml` skips another release dispatch.

Marketplace plugins install from a release tag. Changes to bundled agent skills and references reach installed users through a plugin release.

### First publication with tag-dependent native proof

The automatic `03-auto-release.yml` dispatch uses `prepublish_only=false`. The native Codex plugin-convergence checks require the release tag. The publication workflow refuses a missing or mismatched remote tag before packaging, and checks it again before creating a release or repairing assets. Run the package diagnostic first. Create the tag only after the required proof passes and publication is authorized. For example:

```bash
RELEASE_VERSION=v0.5.0
```

1. Keep the exact reviewed, merged `main` commit fixed, with its child issues accepted. Dispatch a clean parser-pack build:

   ```bash
   gh workflow run optional-parser-pack.yml --ref main \
     --field clean_construction=true --field target=all
   ```

   Record the successful run ID and confirm its `headSha` matches the reviewed `main` SHA. Set `PARSER_PACK_RUN_ID` to that run ID.

2. Run the package diagnostic on `main` with `prepublish_only=true`:

   ```bash
   gh workflow run release.yml --ref main \
     --field version="$RELEASE_VERSION" \
     --field prepublish_only=true \
     --field parser_pack_run_id="$PARSER_PACK_RUN_ID"
   ```

   This builds and checks packages but skips native Codex installation, the publication checklist, and the publish job. It is diagnostic only, not native acceptance.

   When a repair changes the behavior-relevant runtime or lockfile after the
   candidate was measured, run the prepublication diagnostic for the exact
   stable `v0.5.1` packages with `run_indexing_performance=true`. Use the
   existing full campaign for any affected platform that requires it and
   retain its original samples, limits, and controls. Reconcile the measured
   runtime and package digests with the final publication as usual.

   When candidate provenance changes the persisted 0.5.0 index contract, add
   `--field run_indexing_performance=true --field indexing_performance_scope=semantic-upgrade`
   to select the existing affected upgrade cohort on all four exact packages. It keeps
   the checksum-verified 0.5.0 baseline, three paired samples, original latency/RSS
   targets, complete parsing/graph/Python checks, identity and purpose preservation,
   one publication, next-open no-op and rollback. The default scope remains `full`;
   a `semantic-upgrade` report proves only that cohort and supplements reusable
   accepted measurements. Both scopes retain the explicit prepublication-only guard.
   Preserve the separate 0.4.5 schema-upgrade proof. Re-freeze changed reviewed inputs
   after normal merge before binding these results to publication.

   To obtain only missing or invalidated platform measurements, add
   `--field indexing_performance_platform=macos-arm64-posix` (or another supported
   native platform label). The default `all` keeps all four measurement routes.
   Unknown labels and a non-`all` selection without explicit performance opt-in
   fail before packaging. This filters only measurement preparation/execution and
   reports; all four package and installed-platform gates remain required. A skipped
   cohort needs a retained matching report with original provenance, positively
   reconciled runtime bytes, container/checksums, baseline, harness/fixtures/targets,
   interpreter/OS/toolchain/configuration and actual measurement behavior. Routing-only
   condition edits require explicit diff proof; unexplained drift invalidates affected
   evidence. Never repeat unchanged numerical samples for bookkeeping or treat this
   selector as a waiver for a missing platform result.

3. Before any ref mutation, require the publication checklist to pass and verify `main` still points at the reviewed SHA:

   ```bash
   python3 .github/scripts/issue-checklists.py \
     --repo styler-ai/ProjectAtlas \
     --publication-version "$RELEASE_VERSION"
   ```

   Also check that both the tag-ref and release-by-tag API reads return HTTP 404:

   ```bash
   gh api --include "repos/styler-ai/ProjectAtlas/git/ref/tags/$RELEASE_VERSION"
   gh api --include "repos/styler-ai/ProjectAtlas/releases/tags/$RELEASE_VERSION"
   ```

   `gh api` exits nonzero for the expected 404 responses; inspect the HTTP status itself. A 404 confirms absence. If the tag exists, skip step 4 only when it points to the exact reviewed commit. Use release repair only when that exact tag and the release classification match the derived RC policy. Stop if a tag points elsewhere, a release lacks its matching tag, or release metadata is invalid; never move the tag to repair those states. Stop on every other status or error.

4. Create only the lightweight tag ref through the authenticated GitHub API; the repository pre-push hook accepts branch updates, so do not use `git push` to create a tag. Keep the exact SHA check and ref readback in a fail-fast shell:

   ```bash
   set -euo pipefail
   MAIN_SHA="$(gh run view "$PARSER_PACK_RUN_ID" --json headSha --jq .headSha)"
   test "$(gh api repos/styler-ai/ProjectAtlas/commits/main --jq .sha)" = "$MAIN_SHA"
   gh api repos/styler-ai/ProjectAtlas/git/refs --method POST \
     -f ref="refs/tags/$RELEASE_VERSION" -f sha="$MAIN_SHA"
   test "$(gh api "repos/styler-ai/ProjectAtlas/git/ref/tags/$RELEASE_VERSION" --jq .object.type)" = commit
   test "$(gh api "repos/styler-ai/ProjectAtlas/git/ref/tags/$RELEASE_VERSION" --jq .object.sha)" = "$MAIN_SHA"
   ```

5. Rerun `release.yml` on `main` with `prepublish_only=false` and the same parser-pack run ID:

   ```bash
   gh workflow run release.yml --ref main \
     --field version="$RELEASE_VERSION" \
     --field prepublish_only=false \
     --field parser_pack_run_id="$PARSER_PACK_RUN_ID"
   ```

   This verifies native Codex marketplace convergence on Linux, Windows, macOS Intel, and macOS ARM before publishing. The workflow requires the tag to match the exact `main` head. It publishes RCs with Latest disabled and makes a newly published stable release Latest.

- If a publish run fails after creating a tag or leaves a GitHub release with missing or stale assets, rerun the release workflow for the same exact version. Repair is accepted only when the existing non-draft release classification and tag head match the derived stable/RC policy; replaceable assets may then be repaired without moving the tag or changing classification, while validated immutable seed assets are never clobbered. If interruption left exactly one seed-pair member, recovery also requires the complete staged pair and exact byte equality, then uploads only the missing companion. The workflow rechecks release metadata, exact head, and requires the previously captured Latest release to remain unchanged during repair.

### npm prerelease publication

Before dispatching a real prerelease, configure the GitHub `npm-release` environment to accept only the `main` branch. The first publication of `projectatlas` requires an authorized npm maintainer's short-lived granular token with publish permission and bypass 2FA enabled. Set it in that environment as `NPM_TOKEN`. After the first successful publication, remove the bootstrap secret and configure npm trusted publishing for `styler-ai/ProjectAtlas`, `release.yml`, and the same environment before the next release. [npm publication options](https://docs.npmjs.com/creating-and-publishing-unscoped-public-packages/) · [npm trusted publishing](https://docs.npmjs.com/trusted-publishers/)

All four npm smoke jobs check the same staged tarball digest. The GitHub publish job checks its proposed native archive bytes against the staged package before a release or repair. If that npm version already exists, its immutable tarball integrity must also match. After both hosted installer jobs pass, the npm job verifies the four hosted archives, publishes the staged bytes under `next`, and checks the public npm version and the signed provenance for the exact workflow and release commit.

A rerun accepts the matching signed version and preserves a newer `next` tag. The GitHub release and npm publication are separate writes. If the registry stage fails, keep the exact release refs and resolve the npm failure before rerunning the failed job. Accept the candidate only after independently verifying both endpoints.

## CI behavior

### Which checks run

Use the **Affected CI proof** summary on the `plan` job to see the selected and
omitted tests for a particular diff. The accepted base supplies the planner.
An edit to the planner itself gets a full run before its new rules take effect.
Each checkout takes its commit directly from the triggering event. Pull requests
use the submitted head. Merge groups, scheduled runs and manual runs use the
event commit. Planning and verification check the actual Git revision. Rust
and native build jobs leave no checkout credentials for subsequent commands.

| Input | What runs |
| --- | --- |
| Open, reopen, push or retarget a PR | The planner inspects both sides of the base-to-head diff. IssueOps checks the owner against GitHub and unrelated work against the base. The locked Mermaid parser and Rust source-policy linter also run. |
| Ordinary OpenSpec edits, including edits to `openspec/issue-map.json` | Those repository checks suffice. The hosted `rust` job runs the linter. There are no product crate or platform builds. The local hook also runs the checkout's Atlas scan and lint, which may build the CLI on a cold machine. |
| Inputs read by tests | The relevant integration targets run too. For example, `docs/workflow.md` selects delivery, lifecycle and maintenance. Two specification files used as navigation fixtures select navigation. Center browser scripts and manifests select installed browser checks. |
| Rust production source | The owning Cargo package, reverse dependencies, integration targets and applicable native checks run. For example, an edit to the filesystem crate selects worktree checks and Linux Btrfs coverage. Target-specific code can add compile jobs. |
| Rust tests only | A known standalone CLI test selects its test binary and platform checks. Updating shared test support, including the frozen source contract, requires the full run. |
| Mixed or uncertain changes | Combine all affected tests. Unknown paths, ambiguous ownership, replacement or removal of the issue map, shared core, schema, workspace manifests, lockfile, toolchain, workflow and planner changes require full proof. |
| Dependency inputs | Cargo manifest, lockfile or policy edits add Cargo dependency checks. Mermaid package or lockfile edits add the npm audit and delivery checks. |
| PR title or body edit | Verify the existing source result for that PR, base and head. Check current issue ownership and milestone separately. Review conversations must be resolved. |
| Merge queue, weekly schedule or ordinary manual dispatch | Run the full suite. Scheduled and manual runs include both dependency audits. A diagnostic dispatch with an explicit navigation run ID only inspects that run. |
| Release candidate | The release workflow checks installation, upgrade and packaging on Linux, Windows, Intel Mac and Apple silicon. Narrow PR results cannot replace it. |

Before starting builds, the plan reads the current PR at the submitted head.
It requires one open issue mapped in the candidate. This also applies to
dependency updates. If upstream release notes mention other issues, add an
explicit `Refs #NNN` line naming the owner. After correcting an invalid
reference, rerun the failed source workflow. Editing the description alone
only checks metadata. The protected `pr-state` job checks the milestone.

The platform matrix starts alongside the Rust and repository jobs. Plugin
rows prepare the locked Chromium tests after Node setup, before Rust builds.
The Windows npm checks keep their separate selection rule.

The Rust job runs the selected integration tests on Linux. Windows also runs
each selected end-to-end suite with all features. Navigation runs independently
of delivery, lifecycle, maintenance and worktrees. Grouping by target keeps
these tests mandatory even if no native Windows smoke job was selected.
A suite with zero passing tests fails the Windows job. The additional runners
repeat some compilation to overlap the two longest suites. Native jobs still
own privileged, installed and default-feature cases.
When the symbols crate is selected, each selected platform also starts an
`optimized` job. It builds the document tests, measures the shipping CLI and
reuses release dependencies for current-read tests on compile rows. A Windows
compile row also starts `windows-shipping` with two fresh target directories.
The `verify` job checks each result against the plan, including expected skips.
A missing or unsuccessful required job blocks the merge.

### Runner and release constraints

Windows developers can run the pre-push checks without elevation. Tests that
create symbolic links or require a privileged token run explicitly on Windows
runners. The filesystem suite, project state and map tests, document observation
and managed lifecycle checks include these fixtures. The state, worktree, watcher, observer, document
and navigation jobs reject an empty selection on their guarded steps. The
worktree checks select the owning binary or library so Cargo can skip
unrelated test executables. Nested Windows policy checks also require one
passing child test. Use a capable Windows host
to run these tests locally with `--include-ignored` on the specific test or module.

On a busy Windows host, set `RUST_TEST_THREADS=2` for the push if concurrent
process launches interfere with the elapsed-time checks. This limits the
number of tests running together. The same tests, internal concurrency and
deadlines still apply.

Windows CI exercises the older SQLite layouts used by the text, graph and
telemetry upgrade tests. The fixtures remove newer tables before the upgrade
and use separate databases for names that differ only by case.

- Rust and native platform jobs use limited dev/test debug metadata (`CARGO_PROFILE_DEV_DEBUG=1`, `CARGO_PROFILE_TEST_DEBUG=1`) to bound hosted disk while independent executable copies and release artifacts coexist. This debug-metadata setting retains debug assertions and unoptimized code; it does not change release profiles, source/test selectors or time budgets.
- Native release packaging allows 90 minutes on Intel Mac and 60 minutes on the other platforms. The retained Intel failure completed a 25m29s shipping build and 23m32s integration-test build, then reached the former one-hour limit while compiling the separate CLI unit-test executable. All optimized builds, tests, independent target trees and shipping-binary digest guards remain required. These construction budgets do not change product deadlines or performance acceptance limits.
- Ordinary Windows x64 MSVC Cargo builds use the target-specific `/Brepro` linker option. Source CI and Windows packaging build the default-feature shipping executable in two fresh target trees and require equal complete SHA-256 hashes and sizes. Their `windows-shipping-reproducibility` artifact retains the result, plus both executables on a mismatch. No PE rewriting, metadata masking or benchmark-only compiler flags are used. Windows packaging keeps its 60-minute bound and separate contract target; publication must still match the exact measured runtime. A changed Windows link configuration requires the existing full Windows campaign with its original controls; other platforms retain only positively reconciled evidence.
- Supplemental native detailed-navigation resource attribution runs only for an explicitly selected `full` indexing campaign, which produces its nine detailed samples per runtime and navigation fixtures. A `semantic-upgrade` campaign retains its own complete resource and correctness gates and report without claiming supplemental full-navigation proof. An incomplete full report still fails the profiler; original failed workflows and valid individual reports remain separate evidence.
- Native source CI constructs the optimized document integration-test executable before the existing document resource step, with 60 minutes on Intel Mac and 30 minutes elsewhere for construction. The resource step keeps its original shipping build, default features, samples, limits, selectors and 30-minute bound. Rebuilding the default shipping CLI after test construction preserves the measured runtime's intended feature graph. Completed resource reports are uploaded even if a later check fails; a successful resource step still fails its required-output gate if the report is missing.

- The accepted-base planner owns logical platform and contract selection; the
  current workflow owns supported runner provisioning. CI provisions the
  `macos-arm64` row on the explicit `macos-15` ARM image even when an older
  accepted planner retains a retiring image pin. Intel stays on
  `macos-15-intel`. The submitted planner, bootstrap matrix, release package,
  installed/post-publication and unsupported parser-pack matrices retain those
  same separate architectures. Image maintenance does not narrow proof coverage.

- `01-CI` plans from the exact base-to-head diff, runs selected repository,
  affected Rust package or test-target, and platform contracts concurrently, and
  accepts omissions only through the always-run fail-closed `verify` aggregate.
  Unknown paths and shared workflow, planner, toolchain, lockfile, manifest,
  schema, or test-support authorities select complete normal-PR proof. A base
  retarget replans against the new base even when the head is unchanged; a title
  or body edit runs no source job and cannot cancel or rerun source proof. Its required `verify` job
  reads the existing source run instead: the latest source run for this PR/head
  must match the event's captured base and have successful native `plan` and
  `verify` jobs. Source run names capture PR/base/head at event creation; an old
  run's mutable PR association is not historical proof. Metadata fetches only
  the verification helper at the captured accepted base, without checkout, planning, builds,
  tests, or source aggregation. It rechecks the live PR before passing and waits
  up to 120 minutes for pending source work. Missing, failed, stale, inaccessible,
  or incomplete proof fails closed, including discovery beyond 100 head-matching
  runs. Missing accepted-base verification support fails closed; the submitted
  head is never a fallback authority. This keeps native protected readiness truthful after metadata edits.
- The lightweight required `pr-state` workflow owns exactly-one-open-issue
  reference validation and requires the PR milestone to match that issue's
  milestone. GitHub native required conversation resolution owns all
  human and automated review threads. Review activity starts neither workflow
  and cannot launch or cancel unchanged source proof.
- Automatic cancellation applies only to an older source-verification run
  superseded by a newer run for the same pull-request number. Push, merge-group,
  dispatch, schedule, `pr-state`, IssueOps, release, publish, and deploy use
  isolated non-cancelling namespaces.
- Normal CI deliberately has no mutation, coverage, or nextest campaign.
  Dependency audits run for changed dependency manifests and scheduled/manual
  drift proof. The release-candidate workflow retains complete installed-product
  proof on Linux, Windows, macOS Intel, and macOS ARM.
- ProjectAtlas scan, purpose, parity, and lint maintenance run locally against the developer or agent's current source state, not against the hosted Actions checkout.
- `projectatlas lint` checks purpose health and non-source declarations without requiring the optional compatibility TOON export. Add `--strict-untracked` to fail on disallowed non-source files. Add `--report-untracked` to include counts and paths. Reporting alone is advisory. These flags use Atlas file classifications, independent of Git status. A null `lint.index` means the checkout has no index. Use `projectatlas init` there to enable index checks.
- `projectatlas lint --purpose-level low` is the default first-pass agent gate: duplicate and repeated temporary-folder findings fail, while missing/suggested purpose curation for folders plus high-impact files remains advisory. Use `projectatlas purpose queue` for the actionable curation list, `--purpose-level medium` when all source files must be agent-reviewed, and `--purpose-level strict` only when every indexed file and folder must be agent-reviewed.
- PRs must reference exactly one open GitHub issue and use that issue's milestone.
- Ordinary PRs may reference an issue without closing it; use `Closes #NNN` only when the issue's complete checklist is ready to close.
- Active OpenSpec task lists must be mapped in `openspec/issue-map.json`, and their authoritative GitHub task sections must exactly mirror local text, order, ownership, and checked state.
- CI can be run manually via `workflow_dispatch` for diagnosis when checks do not auto-trigger. GitHub does not count those workflow-job checks toward protected-branch requirements, even when the commit and check names match. Use the existing `pull_request` workflow for protected integration, and verify the current head, event and trusted check source. See [GitHub's event restriction](https://docs.github.com/en/pull-requests/how-tos/merge-and-close-pull-requests/troubleshooting-required-status-checks#checks-from-some-workflow-jobs-are-not-evaluated).

Environment toggles:

- `PROJECTATLAS_ALLOW_UNTRACKED=1` allows local builds while still reporting untracked files.
- `PROJECTATLAS_NO_TELEMETRY=1` runs read/orientation commands without recording usage rows in the local SQLite index.

## Troubleshooting

### Automatic project-state ownership

If a command refuses an indirect `.projectatlas` directory or a linked conventional
database/WAL/SHM entry, restore its intended direct ownership and retry while preserving
the existing database and authored state. Explicit external storage remains available
through the existing `--db` and configuration selection. A blocked generated host
destination prevents initialization or a root transition before identity changes;
ordinary navigation can still read an otherwise valid atlas. A later unrelated I/O
failure after a committed transition retains the existing committed-state diagnostic
and repair guidance.

Generated-file publication preserves the last valid output on failure. If the state
directory changes while a private file is staged, the error reports that cleanup was
withheld; the original private stage is retained rather than unlinking a pathname under
uncertain ownership. Restore the intended directory before retrying. These failures do
not require resetting the index or deleting approved purposes.

If a changed default configuration or default JSON map sidecar is refused because
it is indirect, restore a direct file at that managed destination before retrying.
The helper commands preserve outside link targets and existing file permissions.
Replacement also preserves native access ACLs and their owner/group subjects. If
the platform cannot retain that access policy, publication refuses while keeping
the existing output; retry with the access policy and ownership intact.
Unchanged config edits and existing `.gitignore` entries remain no-ops, including a
dangling `.gitignore` link. Explicit external config and custom map output selection
remain supported through their existing options.

### Optional current map response

When you need the complete current AtlasMap, request it directly:

```bash
projectatlas map
```

This emits TOON by default or JSON with global `--format json`; neither writes a TOON file. `map --json` separately writes an adjacent JSON sidecar outside CI, or with `--force` in CI. Existing legacy TOON files remain unchanged and may still provide purpose-import input. Normal agent workflows should read from `.projectatlas/projectatlas.db` through the CLI or MCP tools.

### Missing or suggested purposes

Do not add new Purpose headers or `.purpose` files for ProjectAtlas 3. Inspect the folder/file through the atlas funnel and write the correct one-line purpose to SQLite:

```bash
projectatlas purpose queue --limit 20
projectatlas purpose set <path> "<one-line purpose>"
projectatlas purpose review --from-file reviewed-purposes.json --apply
```

The purpose queue is source-focused and folder-first by default, so binary assets, asset-only roots, and low-priority source files do not dominate the next-action list. Pass `--include-low-priority-files` only when intentionally doing broad file-purpose cleanup, and pass `--include-assets` only when intentionally curating non-source files. Generated purpose suggestions remain review-required until an agent approves or corrects them.

Purpose entries live in SQLite and are preserved across normal scans and deep index refreshes. Re-scanning preserves accepted purpose text and approval across content, symbol, summary, and graph changes; automation never invalidates or overwrites it. Deleted/excluded paths become inactive while their path-owned accepted purpose remains dormant, and a rename does not transfer approval automatically. Use the purpose queue to approve missing/generated suggestions, or use the existing purpose APIs for an explicit correction when an agent, reviewer, or user finds an accepted purpose wrong. If a repository needs reproducible strict lint from a fresh checkout, keep a reviewed batch input in the repo and replay it with `projectatlas purpose review --apply`; do not edit the SQLite database by hand.

### Legacy Purpose headers or .purpose files

Legacy Purpose headers and `.purpose` files are migration inputs. Import them with `projectatlas scan`, then remove them only through an explicit migration command:

```bash
projectatlas strip-legacy-purpose --dry-run
projectatlas strip-legacy-purpose --apply
```

### Untracked files

Use `--report-untracked` to list non-source files. Either:

- add to the SQLite purpose/index state or, for compatibility, the non-source file list (`.projectatlas/projectatlas-nonsource-files.toon`)
- add to allowlists/exclusions
- move into an approved asset root

## Schema reference

The TOON schema is documented in `docs/format.md`.
