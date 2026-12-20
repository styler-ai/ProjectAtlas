# Native proof scheduling

## Purpose

Maintainers get feedback from the checks that can catch a defect in the proposed change. Independent native builds can overlap without dropping tests or weakening release checks.

## ADDED Requirements

### Requirement: Issue planning keeps repository checks

Local and hosted plans SHALL keep IssueOps, diagram and source policy checks for ordinary issue-map edits without selecting a Rust or native build solely for such an edit.

#### Scenario: Planning changes only

- **WHEN** a pull request edits issue ownership, release dependencies and OpenSpec tasks
- **THEN** repository checks validate the map and the affected tasks without a platform build

#### Scenario: A change also touches executable behavior

- **WHEN** the same diff includes production code, a test or a platform contract
- **THEN** all checks for that input remain selected, including affected crates and both sides of moves

#### Scenario: Input is unsafe to narrow

- **WHEN** ownership is unknown, the issue map is removed or replaced, test selection changes or a full run is requested
- **THEN** the complete plan applies and invalid issue authority still blocks acceptance

### Requirement: Invalid ownership stops scheduling

A source run for a pull request SHALL check that its current head has one open issue mapped in the candidate before starting builds. Human and automated submissions use the same rules. The full issue checklist and protected milestone checks remain independent requirements.

#### Scenario: An upstream changelog mentions several issues

- **WHEN** a pull request has ambiguous references and no explicit owner
- **THEN** the plan fails before any build is scheduled

#### Scenario: A maintainer corrects the owner

- **WHEN** the maintainer declares one valid owner and retries the failed source run for the same head
- **THEN** the plan reads the current description and selects all tests required by the source changes

### Requirement: Independent builds can run together

Native builds SHALL run against the same source with isolated outputs and retain their original operating systems, toolchain, test conditions, deadlines and reports.

#### Scenario: A full platform run starts

- **WHEN** source verification selects all platforms and crates
- **THEN** the Windows shipping builds and each platform's optimized resource checks can start alongside ordinary platform work
- **AND** both Windows builds use independent targets and each platform reuses its own optimized dependencies

#### Scenario: A build selects its source

- **WHEN** a pull request starts a build
- **THEN** check out the submitted head directly from the event. Use the event commit for merge groups, manual and scheduled runs. Leave no checkout credentials in build jobs and refuse verification if the planned and checked out revisions disagree.

#### Scenario: Only part of a platform is selected

- **WHEN** a platform is selected without a compile check
- **THEN** the symbols crate still selects document measurements there, while optimized current-read and Windows shipping builds stay omitted

#### Scenario: The Windows developer lacks privileges

- **WHEN** a local test fixture requires symbolic links or a privileged Windows token
- **THEN** ordinary tests remain runnable without elevation and the required Windows platform checks explicitly execute the privileged fixtures
- **AND** native project-state, worktree, watch and observer checks reject an empty or entirely ignored test selection
- **AND** each privileged Windows policy subprocess runs exactly one test

### Requirement: Every required result gates the merge

Verification MUST reject a missing, skipped, failed or cancelled required result. Metadata changes MUST retain exact source and current issue checks. Release acceptance MUST retain the full installed matrix.

#### Scenario: A separated build fails

- **WHEN** ordinary platform work succeeds but a required independent build fails
- **THEN** source verification fails

#### Scenario: Only the pull request description changes

- **WHEN** the base and head are unchanged
- **THEN** verification checks that exact source result without launching another build
