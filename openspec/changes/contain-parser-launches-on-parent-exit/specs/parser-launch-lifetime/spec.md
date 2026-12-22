## Purpose

Keep parser processes and their output streams under the control of the caller even when the caller exits during startup.

## ADDED Requirements

### Requirement: Bounded launch ownership

On Windows the supervisor SHALL keep each parser launch under independent lifetime control from process creation until shutdown. Cancellation and time limits MUST remain effective while the operating system is starting the process. Cleanup MUST affect only processes and streams owned by this launch.

#### Scenario: The caller stops before creation

- **WHEN** cancellation or an expired deadline prevents a launch
- **THEN** report that cause within the existing limit, leave no child or open output stream and release the launch capacity

#### Scenario: A late Windows child outlives the launch request

- **WHEN** a process has been created but startup has not returned before the deadline and the test parent exits immediately
- **THEN** an outside observer sees the original launch timeout, parent and child exit and end of file on both captured streams, while an unrelated process stays alive

#### Scenario: Containment is unavailable

- **WHEN** Windows denies job setup or attachment at creation
- **THEN** the launch fails without running an uncontained child or leaking redirected streams

#### Scenario: Another ProjectAtlas process starts during inheritance

- **WHEN** a ProjectAtlas command tries to start a child while the native parser endpoints are inheritable
- **THEN** refuse overlapping creation without waiting and allow a fresh launch after the endpoints close, even if Windows denied job attachment

#### Scenario: Normal handoff succeeds

- **WHEN** a valid child is accepted before the deadline
- **THEN** the session takes ownership once, releases the launch capacity, completes its normal protocol and cleans up on shutdown

#### Scenario: The caller stays alive after cancellation

- **WHEN** cancellation wins and the child arrives later
- **THEN** the caller stops within the existing bound, the late child is reaped and the held launch capacity is released after cleanup

### Requirement: Safe recovery

The supervisor MUST retain the initiating failure, include cleanup failures known before return and refuse reuse when cleanup is uncertain. Failed launches SHALL preserve the last published index.

#### Scenario: A worker stalls during admission

- **WHEN** the worker stalls and cleanup succeeds
- **THEN** return the existing typed failure, allow the one healthy recovery probe and verify its process and streams also close

#### Scenario: Cleanup fails

- **WHEN** reaping the owned child fails before the caller returns
- **THEN** return the original error with the cleanup diagnostic, refuse unsafe recovery and keep the previous index readable

#### Scenario: A late cleanup fails

- **WHEN** the caller has already returned a timeout and the outstanding attempt cannot confirm cleanup
- **THEN** hold capacity while cleanup is pending, preserve the timeout and refuse subsequent launches with the recorded cleanup failure
