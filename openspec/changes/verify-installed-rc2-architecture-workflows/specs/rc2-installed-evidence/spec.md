## ADDED Requirements

### Requirement: Verify RC2 Center features, fixes and regressions in the installed ProjectAtlas release

RC2 acceptance SHALL require independently reproducible evidence from installed candidates for each architecture workflow and regression.

#### Scenario: Release coverage

- **WHEN** a candidate is presented to #493
- **THEN** trace each #859 acceptance row and #860, #797 and #823 workflow to its test, owner, artifact, host, safe evidence and independent review. Missing proof blocks acceptance.

#### Scenario: The interface language changes during live work

- **WHEN** a reader switches languages in the installed Center during Follow or an approval preview
- **THEN** verify both local windows retain their individual selections, drafts and focus. Check exact project content and unchanged action counts. Exercise standalone and restricted host fallback offline. Require the editorial, visual and accessibility checks in #880.

#### Scenario: Live tasks and Task Monitor stay separate

- **WHEN** two installed windows follow the same public work through completion and reopening
- **THEN** preserve Architecture, Follow, folds and the reader’s selection with no analytics request there. Check the same task in Agents & Tasks. Compare Task Monitor tables, charts, durations and model advice with the CLI. Require an evidence-backed suggestion and a refusal, real host coverage, visual review and revocation tests under #878.

#### Scenario: Legacy boundary

- **WHEN** the upgrade starts with the published RC1 server running
- **THEN** reproduce #846, #849, #854 and #858 on the applicable predecessor, verify replacements and retained behavior on installed RC2 without restoring retired routes.

#### Scenario: Freshness and cost

- **WHEN** one and two hosts observe sparse and populated checkouts under load
- **THEN** exercise #845, #847, #848, #852 and #853, count operations by cause and report measured percentiles, CPU, memory, storage, cancellation and reproducible failures against the documented budgets.

#### Scenario: Independent comparison

- **WHEN** a real host drives the CLI-only two-monitor case and a supported host embeds the resource
- **THEN** verify both separately against V3 and written requirements, including themes, keyboard, 3D and recovery, preserving negative controls for #850 and #855.

#### Scenario: Failure handling

- **WHEN** an authorized platform, required case or budget measurement is missing or fails
- **THEN** leave the row open, record impact and recovery and rerun affected cases on the corrected candidate before release review.

#### Scenario: Wrong root

- **WHEN** an explicit project_path conflicts with the checkout or grant
- **THEN** fail closed without falling back to the process directory or reading a sibling store.

#### Scenario: Missing index

- **WHEN** a read targets an uninitialized worktree
- **THEN** return an actionable missing-index result for that exact worktree without creating an index or scanning.

#### Scenario: No implicit mutation

- **WHEN** a caller inspects selection, status or evidence without write authority
- **THEN** leave project files, decisions, tasks, indexes and host grants unchanged. Require an explicit authorized operation for changes.
