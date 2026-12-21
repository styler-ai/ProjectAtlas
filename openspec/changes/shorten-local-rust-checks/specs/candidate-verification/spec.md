# Candidate verification

## Purpose

Give developers useful feedback before a branch push while keeping integration failures visible and blocking on pull requests.

## ADDED Requirements

### Requirement: Candidate pushes give bounded local feedback

Pre-push SHALL validate the exact checkout, pushed object, accepted base, issue state and affected plan before running a fixed set of formatting, compilation, lint and fast test commands. It SHALL identify integration work awaiting hosted verification. This refines the earlier complete local fallback for candidate branches. An invalid binding or unvalidated plan still blocks the push.

#### Scenario: The first push has no pull request

- **WHEN** a developer pushes a clean candidate branch with affected integration tests
- **THEN** the hook names the deferred checks and explains that a PR is required to run them
- **AND** a later push of the same branch receives the same checks for the same inputs

#### Scenario: A local check fails

- **WHEN** the issue, revision, formatting, compilation or a selected local test fails
- **THEN** the hook refuses the push and reports the failing check

#### Scenario: A direct main push has no PR workflow

- **WHEN** the destination is main
- **THEN** complete local verification remains mandatory even for a small change

### Requirement: Integration coverage follows the trusted plan

Source CI SHALL require the five deferred end-to-end suites on Linux and Windows whenever selected, including selections without production crates or a Windows platform row. The remaining integration targets keep their local and hosted Rust checks, with platform-specific tests on their supported systems. A full plan SHALL include every ordinary integration target and retain independent privileged, installed and release checks.

#### Scenario: Only a test changes

- **WHEN** the accepted planner selects a test target and no owning product build
- **THEN** the test is compiled before push and exercised on its required runners

#### Scenario: A required result is unusable

- **WHEN** a selection is empty, the wrong revision ran, a selected job is missing, skipped, failed or cancelled, or an unexpected job supplied a result
- **THEN** verification refuses the change

#### Scenario: Nonportable behavior can differ

- **WHEN** a change affects installers, platform-specific source, the Center browser or native host integration
- **THEN** keep the matching native contracts including Intel Mac where sensitive
- **AND** combine the owners of mixed inputs and use full coverage for unknown paths, shared dependencies and changes to test selection

#### Scenario: Whole product verification

- **WHEN** a merge group, full scheduled run or release is tested
- **THEN** preserve Linux, Windows, Apple silicon and Intel Mac coverage

### Requirement: Browser setup fails early

A plugin job SHALL prepare the locked Chromium tests once after Node setup and before native builds. It SHALL retain the installed browser exercises and the Windows package checks.

#### Scenario: Browser provisioning fails

- **WHEN** the package or browser installation fails
- **THEN** that job fails before native builds and verification stays blocked

#### Scenario: No plugin checks

- **WHEN** a native job has no plugin contract
- **THEN** it skips browser provisioning
