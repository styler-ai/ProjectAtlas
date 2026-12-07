## Context

v0.4.5 is the stable baseline. v0.5.0 combines confirmed correctness repairs, bounded content/analysis capabilities, cross-platform distribution, structural maintenance, evaluation, and a real installed release proof. These issues share contracts but are not one serial implementation: the release graph records genuine prerequisites, while #492 is the native parent and direct final blocker for every other accepted issue.

The accepted Rust shape remains seven crates with concrete modules, typed values/enums, bounded iterators/frontiers, and caller-owned cancellation/transactions. SQLite remains the project-local storage and publication authority. No task may invent an initiative-named crate, generic framework, second database, or stringly action surface.

Delivery follows the [accepted release scope](proposal.md#accepted-release-scope); retained planning for excluded issues does not add RC acceptance requirements.

## Goals / Non-Goals

**Goals:**

- Make every issue packet implementation-decidable with one owner, exact dependencies, positive/negative/failure/compatibility/platform proof, and one truthful architecture view.
- Require exact published-default-branch OpenSpec and architecture evidence before an issue becomes ready, enters a release, or reaches implementation.
- Preserve strict identity, freshness, typed errors, exact source evidence, bounded output, one-generation publication, authored state, and platform security.
- Keep independent graph lanes parallel while requiring accepted predecessors on `main` before dependent implementation/merge.
- Finish with complete installed CLI/MCP/host/public-surface execution, a hard-gated in-place v0.4.5 database update, holistic packaged E2E, RC remediation, separate stable-promotion handoff to #602, and #492 closes-last RC acceptance.

**Non-goals:**

- Visual clients, Memory Atlas, v0.6 route rationalization, generic extensibility frameworks, speculative persistence, or product fixes in release acceptance.
- Weakening trust boundaries, replacing real behavior with help/schema/unit proof, or carrying partial work through disposition.

## Decisions

### Release hierarchy communicates scope; blockers control order

#492 is the sole native parent of all other `v0.5.0-00` issues and has no parent. Every non-release issue appears once as its direct sub-issue. `release_graphs.v0.5.0-00.issues[*].blocked_by` is the execution authority; no separate children array duplicates hierarchy. #492 is directly blocked by every child, implements no feature/bug, and closes last.

### Candidate specification proof does not authorize readiness

A candidate checkout is the authority for proposed OpenSpec structure, issue mirrors, Markdown headings, locked-parser Mermaid syntax, rendered communication, and semantic review. It is not publication proof for a durable `/blob/main/` issue link. Sol first lands those artifacts through a planning PR without a native closing issue, then reads them from an exact clean checkout of the live default-branch revision. The snapshot admits only the addressed Git top-level root with a well-formed local HEAD equal to the well-formed live default-branch ref SHA and no tracked changes; ignored untracked notes remain outside tracked publication identity. Root mismatch, malformed local or remote identity, Git timeout/process/OS failure, or default-branch movement before final merge authorization fails closed. Only that stable published snapshot may authorize `status:ready`, a release milestone, native parent/blocker relationships, or Luna implementation handoff. Planned-issue, implementation-reference, merge-authorization, milestone, and release paths fail closed on candidate-only, stale, dirty, missing, or malformed evidence. This preserves the documentation bootstrap without allowing a candidate worktree to impersonate published state.

### IssueOps derives transitions before mutation and repairs reverse drift

The relationship mutation route first reconciles the selected declaration with live native state and derives the exact bounded transition set. A request is admitted only when its relation kind, orientation, issue, related issue, and add/remove operation equal one missing-or-extra declared transition. This gate also precedes an idempotent zero-mutation result: the source of `blocked_by` belongs to exactly one release graph, while the source of `sub_issue` is exactly one graph's declared release issue. Unknown, unowned, or multiply owned sources fail even when the requested native relation already exists or is already absent. Post-mutation readback and complete graph reconciliation remain mandatory. Generic rollback is deliberately not used as compensation for avoidable prevalidation failure.

Issue-event repair derives reverse direct-blocker adjacency solely from the declared release graphs. A closed issue with an open direct blocker is reopened. When a blocker reopens, a graph-bounded queue visits its closed reverse dependents, reopens or fails each dependent whose blocker remains open, and continues through newly reopened dependents so downstream closed state cannot remain falsely accepted. Affected pull requests are selected only through repository-qualified closing references; before every status or auto-merge mutation, IssueOps rereads the pull request's current exact head and complete closing references. Foreign same-number references fail, while a raced head or reference set is skipped for bounded retry and fails closed. Invalidation first revokes the protected `issueops-merge-authorized` context and uses the existing auto-merge disable safety where applicable, then attempts `issueops-implementation`; all exact targets and both contexts are attempted with aggregated failures instead of short-circuiting after one failed call. Total GitHub API failure is reported fail-closed and does not falsely guarantee remote revocation. Issue-map ownership selects the target graph even after a `demilestoned` event removes the live milestone, so milestone drift remains observable and fails.

### Native identity is one typed value and codec

#481 owns a concrete native project-root identity and lossless/versioned SQLite encoding. CLI, MCP, configuration, watcher, worktree, telemetry, graph, and persistence consume it; UTF-8 display is terminal and never feeds comparison. Legacy metadata repairs only after native equivalence proof in one transaction. #484 reuses the same type/codec for worktree root, Git common directory, and Git administrative directory; public UTF-8 adapters return stable alias plus typed display-unavailable state rather than replacement text.

### Graph admission stays strict and publication stays atomic

#476 preserves `GraphIdentityText` validation. One shared source-graph admission result classifies every parser-derived package/symbol/parent/relation/resolution-key input. Valid rows and bounded typed rejection provenance publish under the same generation; rejected text never becomes an identity. #480 validates whole-publication duplicate/target invariants, then processes prepared chunks no larger than `GraphLimits::MAX_ROWS` inside one existing publication transaction/generation. Fault/cancellation exposes no partial current state.

### Rust and parser capability have single authorities

`rust-toolchain.toml` becomes the sole numeric declaration for exact Rust 1.98.0. Rust 1.93.1 remains historical reproduction evidence only; every local/CI/parser-pack/package/release entry point preflights expected versus actual rustc/cargo/clippy/rustfmt before expensive or mutating work. Floating stable and duplicate literals are forbidden.

`PackPlatform` or one closed equivalent enum owns optional-parser containment, tuple selection, installer, lifecycle, supervisor, runtime/MCP capability, fallback, feature gates, and tests. macOS arm64 optional parsing is unavailable in v0.5; install/update/verify/select/start fail before mutation and built-in parsing remains truthful. #486 consumes this authority and changes cfg ownership only for diagnostics reproduced on Rust 1.98.0; a clean matrix closes with no-change evidence.

### PHP and document intelligence are pinned and conservative

#477 pins `tree-sitter-php` 0.24.2 against Tree-sitter 0.26.13 and owns PHP 8 grammar registration plus conservative exact namespace/import/include/call relations. Dynamic PHP and mixed HTML gaps remain typed partial coverage. #339 follows #477 and publishes exactly one evidence-derived PHP guidance profile from the registry, generated support, fixtures, representative repositories, and installed skill.

#465 supports only PDF and DOCX. The fixed `pdf-extract` 0.12.0+projectatlas guest with `lopdf` 0.44.0, the `wasmi`/`wasmi_core` 2.0.0 host, `quick-xml` 0.42.0, and `zip` 9.0.3 (ZIP default features disabled, only `deflate-flate2-zlib-rs` enabled) are pinned and their locked transitive trees are audited before adoption. DOCX admits only stored or DEFLATE `word/document.xml` and rejects encrypted or unsupported compression; PDF runs no script/external reference. Evidence locators are page/text span or part/paragraph/run/text span. Input, expansion, entries, recursion, time, memory, output, cancellation, coverage, and sparse-link policy are explicit; any necessary SQLite delta lands before adapters.

PDF parsing uses one fixed, embedded WASI guest interpreted by pinned `wasmi` 2.0.0 inside the existing symbols crate. Native `lopdf` callbacks cannot bound allocations or cancellation inside object loading and font/text parsing; the guest provides that missing containment boundary. The seven native workspace crates remain unchanged; `packaging/pdf-parser` is the separately built source of this one artifact, with its own audited lockfile and no runtime module-selection API. The retained canonical text formatter handles page and Form text; narrowly documented source patches preserve font resource scope, reject incomplete character codes and content streams, and skip image pixels. Every declared page-tree edge is validated, and non-image streams share an aggregate expansion ceiling before formatting. The host grants only bounded entropy and an empty environment; output and exit imports trap, and no filesystem, network, clock, or process capability is linked. Each document owns an isolated store capped at 64 MiB linear memory, a 1 MiB interpreter value stack, 256 call depth, and 500 million total fuel with cancellation checks between resumable slices. The resource limiter preserves resumable allocation-side fuel exhaustion while trapping actual memory denial. A local ten-second ceiling covers per-document Store setup, guest execution, and output and respects any earlier caller deadline. Trusted fixed code is eagerly translated once under the original caller control, checked before and after initialization; a caller supplying no deadline leaves initialization without a wall-time deadline. Eager translation remains necessary because lazy translation can fail outside resumable fuel execution. The document staging envelope is not a process RSS claim: shared translation and native allocator overhead require separate measured platform proof. Locked guest rebuild verification compares embedded bytes; ordinary native builds do not invoke nested Cargo or install a target.

### Analysis is typed, bounded, and measurement-led

#342 measures the existing reverse-caller query/service path and changes it only for a material winner with exact alias/fairness/plan compatibility. #358 evaluates existing worker pools under one process budget and accepts only an exact-graph resource win. #456 accepts a released-main baseline only for measured net benefit, exact revision/digest/schema identity, private writable copy, and safe full-init fallback.

#384 adds a non-persistent typed `EntrypointProfile` request with exact relation anchors/families and bounded node-simple traversal; outcomes are reachable, evidence-backed unreachable candidate, or inconclusive, never deletion authority. #464 replaces only the optional community projection with deterministic weighted label-propagation v1 over resolved local non-containment relations, stable ordering/tie-breaks/IDs, fixed weights and bounds, no persistence, and explicit convergence/coverage/truncation.

### Distribution reuses one verified runtime

#388 is deferred to v0.6.0 as a thin npm adapter with one package identity, exact tuple/asset/version/SHA-256 authority, explicit Node/npm floor, scripts-disabled route, proxy/offline semantics, process-safe cache locking, staged verification, and atomic activation. It never owns another runtime or database.

The proposed package name is `projectatlas`. Confirm publishing authority through the registry before accepting the name. The consumer floor is Node 22.21 and npm 9, with startup checks for the native launch capabilities. npm installs both `projectatlas` and `atlas` shims. The explicit `materialize` npm script is available under the installed package with `npm explore projectatlas -- npm run materialize`, including the corresponding global npm prefix. Installation runs zero lifecycle hooks. The shims and the explicit script share one materialization routine with diagnostics on stderr. On success the explicit script prints the verified executable path and the shims launch the runtime. Test the lowest supported consumer versions with scripts disabled and enabled. [npm bin contract](https://docs.npmjs.com/cli/v11/configuring-npm/package-json/#bin) · [Node proxy support](https://nodejs.org/download/release/v22.21.0/docs/api/http.html#new-agentoptions) · [Node process replacement](https://nodejs.org/api/process.html#processexecvefile-args-env)

The package carries an immutable manifest generated from the accepted package build. It binds its version to each native asset name, source revision, archive SHA-256, exact executable member, executable SHA-256 and expected sizes. Supported tuples are Linux x64 on glibc, Windows x64, macOS x64 and macOS ARM64. Materialization uses the matching GitHub Release asset or an explicitly supplied local copy that matches the same manifest. `PROJECTATLAS_NPM_OFFLINE=1` or `npm_config_offline=true` selects zero-network behavior for the installed command itself. Both modes try verified local inputs first. Offline mode reports a typed cache miss when those inputs are unavailable.

Use the Node HTTPS agent's `proxyEnv` option. npm's explicit HTTPS proxy and exclusion settings take precedence when present, followed by `https_proxy` and `HTTPS_PROXY`, and `no_proxy` and `NO_PROXY`. Apply a configured npm CA file when present. Otherwise use Node's normal certificate chain, including `NODE_EXTRA_CA_CERTS`. Requests have an explicit time and byte bound. Follow bounded HTTPS redirects from GitHub to its asset service with TLS verification and without forwarding authorization across origins. Both local and downloaded archives pass the same checks. Read only the single expected regular executable member into a private fixed location. Verify the bytes and native runtime version before use.

Stage each download and executable in the user's ProjectAtlas npm cache namespace. Use a generation key derived from the exact platform tuple, version and executable digest so independent versions coexist. A per-key process lock coalesces staging, publication and repair. Link the receipt into a newly reserved slot and publish the verified executable through an atomic no-clobber link. Reverify the receipt and executable on every npm-shim launch. Repair an interrupted or damaged generation in an available slot, preserving earlier files and foreign entries even if a stale owner resumes during publication. Search at most 32 slots per key. npm uninstall removes npm's package and shims. Verified generations remain available for reuse. An operator can remove the scoped cache and abandoned staging files while its commands and hosts are stopped. Project files, native installer registrations and agent host settings stay under their existing owners.

Admit the cache directory chain before creating staging or lock files. On POSIX, verify directory ownership and write modes. A trusted sticky ancestor may protect a user-owned child in a shared temporary directory, and a trusted symlink may resolve to an independently admitted directory. On macOS also check ACLs and ownership enforcement on writable volumes. On Windows, the inbox Windows PowerShell rejects ambiguous trailing dots or spaces and checks for a local NTFS or ReFS drive. It waits on a private pipe while the running npm process verifies that the drive resolves to the same physical root. After that proof, PowerShell checks ownership and DACLs and protects newly created cache roots at creation. Reuse an existing generation only when its directory, receipt and executable have trusted write authority. Test a private location, refusal of a shared writable ancestor, and repair of a digest-matching executable with weak write permissions on each release platform.

Forward the original argument vector and working directory to the verified executable. POSIX process replacement preserves the native process and standard streams. Windows launches the native executable directly with inherited streams. Test the npm-installed Windows shim with literal and empty arguments, unchanged working directory, exact stdio, exit status, Ctrl+C and MCP EOF and shutdown. A Windows MCP host can launch the verified native path without a shell. The acceptance fixture also checks contention, offline and proxy success and failure, disabled scripts, mismatched assets and cache repair, supported and unsupported tuples, and actual CLI and stdio MCP. [Windows process launch](https://nodejs.org/download/release/v22.21.0/docs/api/child_process.html#spawning-bat-and-cmd-files-on-windows)

Establish authority for the exact npm name before publishing either channel. Verify the public GitHub release assets first, then publish the same npm tarball that passed the installed matrix. A new npm name requires maintainer authorization for its real first RC publication. The maintainer can publish with CI provenance and configure Trusted Publishing for later versions. Existing configured names can use Node 22.21 or later and npm 11.5.1 or later for Trusted Publishing. Registry staging for a new name creates a public placeholder and requires its own publication decision. The RC uses the npm `next` dist-tag. #493 verifies the registry tarball integrity, source provenance, native asset hashes, version and npm tags against the accepted build. GitHub Latest keeps the stable version captured at the RC freeze. [npm provenance](https://docs.npmjs.com/generating-provenance-statements/) · [npm trusted publishing](https://docs.npmjs.com/trusted-publishers/) · [npm staged publishing](https://docs.npmjs.com/staged-publishing/)

#390 verifies installer-generated Claude Code/OpenCode configuration through actual host readers in isolated homes/config roots, including MCP initialization and exact source-evidence readback. It never automates authentication or mutates unrelated global state.

#491 installs one collision-safe `atlas` forwarder to the same runtime while preserving `projectatlas`. Ownership is bound to an independent installer-created provenance record containing the canonical forwarder/runtime pair plus a random capability held in the installer state directory; public forwarder text alone is never sufficient. Replacement files are staged and verified, published with platform-native no-clobber creation, and prior owned pairs are retired by same-directory quarantine, byte verification, and identity-safe deletion so a concurrent foreign replacement is preserved. `atlas health [report flags]` is the read-only report; `atlas health resolve ...` retains administration; `health-check` remains a compatibility alias.

### Maintenance follows proven responsibility

#372 adds only the existing GitHub Actions `timeout-minutes` field to the reported filtered custom-harness step and its narrow contract assertion. #487 uses the accepted five-domain E2E move map and extracts only multiply-owned support. #488 accepts or rejects cohesive moves from an explicit caller/state/data/SQL/transaction/cancellation/test map, preserving seven crates and permitting no-change. #489 removes only the named 42,809,126-byte raw trace from the current tree and extends the narrow existing policy. #490 gap-audits and reuses the existing equal-arm harness, retaining failures and publishing only bounded sanitized evidence.

### Release acceptance composes rather than repairs

#492 freezes one exact revision only after every child and required review is complete and the exact live default branch resolves every accepted issue's mapped OpenSpec task source and architecture URL, heading, and Mermaid. It derives/reconciles the complete installed CLI command/nested-command and MCP tool inventory, then safely executes every route—including unchanged and administrative/mutating routes—against isolated fixtures. A holistic installed E2E spans binary/plugin/host installation, database lifecycle, navigation, PHP/documents/analysis, worktrees/watchers, parser capability, update/repair/uninstall, concurrency/cancellation/failure/rollback. A separate publication hard gate starts from an exercised v0.4.5 installation and database, updates that same state to the exact candidate on every supported platform, preserves project identity, authored purposes, telemetry, worktree registrations, roots, generation, and source evidence, and proves injected-failure refusal, repair/retry, and compatible rollback without destructive reinitialization. Confirmed defects, including missing or stale published issue evidence, return to their specification or implementation owner and invalidate the candidate; #492 does not repair them. RC1 is independently read back and #492 closes last after RC acceptance and synchronization. Stable promotion, repeated installed and hosted proof, Latest movement, and downstream pins remain unperformed in #602 and require separate explicit authorization; v0.4.5 stays Latest.

## Risks / Trade-offs

- Native identity migration could bind an unrelated root. Mitigation: native equivalence, constraints, one transaction, concurrency/fault proof, and no implicit init.
- Parser/document inputs could exceed resources or invent evidence. Mitigation: single typed authorities, pinned/audited dependencies, pre-mutation refusal, exact locators, hard admission/output bounds, and typed incomplete state.
- Measurement issues could optimize fixtures instead of products. Mitigation: frozen representative shapes, plans/profiles, material thresholds, and valid no-change closure.
- Refactors could change contracts while moving code. Mitigation: accepted move maps, intermediate runnable owners, inventory comparison, and compatibility/fault/platform proof.
- Candidate-local specifications could be mistaken for durable issue evidence. Mitigation: publish through a non-closing planning PR, bind readiness and release gates to an exact clean live-default-branch snapshot, and read every mapped task source and architecture target back.
- Release proof could mutate ambient state, hide a route, or publish despite a broken v0.4.5 database update. Mitigation: isolated fixtures, independent inventories, behavior execution, an explicit pre-publication update gate with injected failure/retry/rollback, cleanup, and defect return.

## Migration Plan

Parallel delivery waves derived from the exact graph:

Before wave 1, the planning PR publishes the shared OpenSpec and architecture sources, the exact live default branch passes the published-readiness gate, and every accepted issue link/task mirror is read back. No Luna implementation worktree starts from candidate-only specification evidence.

1. Independent foundations and disjoint lanes: #372, #390, #464, #477, #482, #487, #488, #489, #491, #495, #544, and the #517 workflow gate.
2. After #482: #480, #481, and #483 may proceed independently.
3. #342 follows #488; #476 follows #481; #486 follows #482/#483.
4. #358 and #465 follow #476/#480/#488; #484 follows #476/#481.
5. #339 and #384 follow #477; #456 follows #358/#465/#477/#484; #485 follows #484/#486.
6. #490 was deferred to v0.6.0; its current direct prerequisites are #310 and #563. Earlier v0.5 prerequisites are historical baseline context, not current dependency edges.
7. #492 follows every child issue, runs RC remediation and independent readback, hands unperformed stable promotion to #602, and closes last.

Each dependent worktree refreshes/rebases onto accepted predecessors on `main` and reruns affected proof. Independent, disjoint lanes remain parallel.

## Dependencies / Cross-Issue Impact

The authoritative direct blockers are exactly those in `openspec/issue-map.json.release_graphs.v0.5.0-00`. #492 is the hierarchy root and release-acceptance issue, not an implementation predecessor. #310/#314 remain v0.6 children of separate release owner #493.

Database-first transitions apply to #481, #476, #484 only if its own storage inventory proves another migration is required, #480, #465 when extraction state needs a delta, and #456 only if the baseline wins. #476 owns the schema 20 to 21 to 22 sequence. #484 remains blocked by #476 and rebases after it; only if #484 proves another migration is required does it take the next actual schema 22 to 23 slot, otherwise it preserves schema 22 without a speculative bump. Other issues preserve database/schema identity and prove continuity.

## Open Questions

None.

## Deferred v0.6 evaluation planning (#490)

### Ownership and dependency reconciliation

Moving the milestone did not move the issue body, native graph or task contract. Preserve the deliberately scheduled v0.6 target and the accepted shared owner table: #490 retains its sole 24.1–24.4 task slice, updated in place for v0.6, with every row unchecked. All other owner mappings, task text and completion states remain unchanged; Git retains the previous v0.5 wording. #493 is its sole parent and is directly blocked by it. #310 and #563 are genuine current prerequisites because final execution uses the settled agent interface and language-navigation scenarios. Planning can proceed in parallel; no artificial #314/#388 dependency or RC1 dependency is added. The issue, graph and release-owner scope must match before readiness.

### Evaluation and safety contract

Before either arm runs, freeze representative tasks from accepted v0.6 behavior, repositories, exact baseline/candidate/runtime/tool identities, equivalent prompts and capabilities, success and stop rules, cold/warm conditions, rotated order, repeats, metrics, uncertainty, privacy and output bounds. Retain success, failure, timeout, invalid/setup trace, uncertainty and self-audit outcomes. Report preregistered exclusions explicitly; publish only bounded sanitized results and distinguish observed correctness, time, calls, wrong-file work and context from modeled token estimates. Null, negative or no-product-code outcomes are acceptable. Changed candidate inputs invalidate affected proof. Existing explicit root selection and initialization contracts apply; no ambient indexing, unsafe publication or implicit mutation is permitted.

Audit and reuse the existing equal-arm harness and published evaluation first, correcting only demonstrated gaps with causal and positive compatibility proof and applicable locked Rust/database/workspace checks. Architecture disposition: N/A: evaluation ownership and the existing equal-arm, offline, bounded artifact pipeline are unchanged; planning introduces no runtime, database, host or protocol architecture. #493 consumes the reviewed result before final release acceptance without duplicating the experiment. No evaluation execution or completion is claimed by this reconciliation.

Risks are stale planning authority, selection after observing results, omitted unfavorable outcomes and unsafe artifact publication. Mitigations are exact task/issue/native graph synchronization, preregistration before observation, retention of every outcome class, and independent metric/sanitization/bounds review. Rollback affects only planning metadata and cannot change product indexes, approved purposes or releases. No unresolved design question or schema migration applies.
