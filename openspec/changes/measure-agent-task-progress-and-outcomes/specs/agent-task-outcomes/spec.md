# Live tasks and verified outcomes

## Purpose

Let an architect follow a public task in its component and inspect verified task outcomes across authorized agents without losing context.

## ADDED Requirements

### Requirement: Follow tasks inside Architecture

The Center SHALL offer a foldable task list for the selected agent alongside Follow in Architecture. It SHALL preserve the user’s diagram, Outline, camera, selected component, explanation, draft and Follow setting. It SHALL keep analytics in Task Monitor within Agents & Tasks.

#### Scenario: An agent moves while the reader inspects a different component

- **WHEN** a reader opens Tasks, folds a group and the followed agent advances to a new component and completes a subtask
- **THEN** update the verified highlight and task state in place, keep the reader’s own selection and folds, and leave the diagram open without analytics controls or requests.

#### Scenario: The reader closes Tasks

- **WHEN** the panel closes, the window hides or the agent changes
- **THEN** stop the old detail subscription, refuse late updates, return focus appropriately and keep Code & Docs Graph independent.

### Requirement: Current work has an explicit source

The service SHALL expose the same authorized task projection in Agents & Tasks, Architecture and the CLI. It SHALL distinguish a public host plan, self-report, local checklist, GitHub status and verification result.

#### Scenario: A project uses only an agent plan

- **WHEN** the host supplies a public current task, child items, blocker or completion without OpenSpec or GitHub
- **THEN** show those reported facts, distinguish next and completed tasks and keep unreported fields unknown. A legacy current/next report remains usable. A disappearing task or a file change alone cannot finish work.

#### Scenario: A project uses only GitHub

- **WHEN** a reader authorizes an issue with ordinary Markdown checkboxes, no OpenSpec and no standard template
- **THEN** show issue state and supported visible items, omit examples and comments, avoid fetching unapproved links and distinguish an absent list from zero remaining tasks. Refuse history joins for unstable identities.

#### Scenario: A linked checklist disagrees

- **WHEN** the assigned checkout completes one OpenSpec item while its GitHub mirror is open and a check fails
- **THEN** count the task once, show the disagreement and failure separately, preserve the other checkout and make no write-back.

#### Scenario: A parent and its children are visible

- **WHEN** the source supplies explicit sections or parent relationships
- **THEN** let readers fold them and see completed and remaining leaf counts. Keep a checkmark, accessible state and legible crossed-off label in the original row. Reopen in place. Keep unrelated flat items independent and reject cyclic or ambiguous links.

### Requirement: Task Monitor is a separate destination

Agents & Tasks SHALL keep its all-agent overview and individual task lists. It SHALL provide a distinct Task Monitor with current totals, a selectable trend, times, model comparisons and equivalent tables. Architecture, Architecture Monitor and Code & Docs Graph SHALL remain separate.

#### Scenario: Progress changes across two windows

- **WHEN** an agent opens, finishes and reopens a task while one window follows Architecture and another shows Task Monitor
- **THEN** update each visible destination using the same Rust facts. Show distinct open and completed counts and daily transitions for 7 and 30 UTC days. Keep scope, period, gaps and unknowns explicit. A chart point reveals only its contributing records.

#### Scenario: Two agents share a task

- **WHEN** a lead and reviewer reference the same checkout and durable task ID
- **THEN** count one leaf in the all-agent total, preserve both attributions and show assigned versus overall counts. Same names or numbers across unrelated checkouts cannot join.

### Requirement: Times require trustworthy boundaries

The service SHALL retain minimal scoped attempt history in the selected checkout. It SHALL distinguish time to reported completion from time to successful verification and SHALL expose unknown, partial, canceled and reopened work.

#### Scenario: Completion, verification and reopening

- **WHEN** a task starts at 10:00 UTC, finishes at 10:04, fails a check, passes fresh verification at 10:07 and reopens at 10:09
- **THEN** preserve the four-minute elapsed time, the seven-minute time to verification and the failed check. Count the task as open again and require a new explicit start for another measured attempt.

#### Scenario: Delivery repeats or timing is unknowable

- **WHEN** two windows receive duplicate events, an older report arrives, a process restarts, a clock goes backward or a checked item predates tracking
- **THEN** avoid duplicate intervals, reject conflicting replay and suppress unsupported durations. Preserve valid outcomes on restart and disclose missing coverage.

### Requirement: Model comparisons explain their evidence

Model comparisons SHALL use explicitly reported attribution and comparable task conditions. They SHALL show sample sizes, median verified durations, verification, failed checks, cancellation, reopening and excluded work. Advice SHALL follow the documented conservative eligibility rule and never change model selection.

#### Scenario: A supported recommendation

- **WHEN** two identified models have ten verified, distinct, comparable tasks each, complete seven-day follow-up, medians of four and five minutes respectively and equal quality outcomes
- **THEN** the four-minute model qualifies for a scoped suggestion. Show the difference, denominators, conditions, observation window and links to the supporting tasks. Make no general claim about model ability.

#### Scenario: Faster but less reliable

- **WHEN** a faster model has worse quality, the median advantage is below 20%, or tasks differ in difficulty, host conditions or verification policy
- **THEN** show the observed results with appropriate scope and explain why no recommendation is justified.

#### Scenario: Incomplete evidence

- **WHEN** one model has nine verified samples, attribution changes during work, a time is missing, evidence is stale or the follow-up period is incomplete
- **THEN** show exclusions and coverage, keep mixed or unknown work separate and withhold the affected recommendation.

### Requirement: Access and recovery remain bounded

The service SHALL check consent and the exact assignment before exposing records or aggregates. It SHALL preserve existing authored data through supported upgrade, failure and retry. It SHALL keep rendering, polling and source edits free of automatic model calls.

#### Scenario: Access ends

- **WHEN** a grant is withdrawn, a task is reassigned or a host disconnects
- **THEN** remove unauthorized details and their contributions, identify still-authorized historical rows and refuse stale replies. Resume only after fresh confirmation.

#### Scenario: A transaction fails

- **WHEN** a migration or event commit is interrupted and retried
- **THEN** prove atomic refusal or publication, preserve authored knowledge, avoid partial counts, verify rollback behavior and label any gap from retention or eviction.

### Requirement: Visual quality gates release

The installed Center SHALL preserve the existing interaction design, restrained hierarchy, accessible controls and theme support. Review SHALL cover the Apple Design skill and V3 patterns with current build captures.

#### Scenario: Narrow, dense or empty presentation

- **WHEN** the reader uses keyboard, screen reader, increased scale or reduced motion at desktop and narrow widths in light, dark or imported themes
- **THEN** maintain visible focus, contrast and readable layout. Provide non-color status, equivalent chart data and a clear empty state. No clipped controls, overlapping targets, repeated announcements or dashboard in Architecture are acceptable.
