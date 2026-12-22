## ADDED Requirements

### Requirement: Bound Center polling and explain recovery when Reconciling persists

Center clients SHALL bound retries and distinguish pending verification from a missing catalog.

#### Scenario: Expected path

- **WHEN** one or two hosts observe an unchanged verified checkout with an existing catalog
- **THEN** reach usable Current views without redundant polling, with measured request counts and time to Current.

#### Scenario: Failure control

- **WHEN** verification stalls or a real edit invalidates the frame
- **THEN** retain labeled stale data, expose a safe reason and next action and avoid recommending catalog creation or treating unverified content as current.

#### Scenario: An unrelated notification arrives while the graph is focused

- **WHEN** a sibling outside the verified checkout changes and the observer can rule out any change to the checkout or its policy
- **THEN** keep the verified view, focused filter and selection without repeating the graph read
- **AND** invalidate promptly for a source or ignore change, root replacement, lost events or ambiguity.

#### Scenario: A graph-only window observes another process publishing an index

- **WHEN** the first search follows an external scan that changed the published generation
- **THEN** return a result verified against that generation or a bounded pending response with a recovery action
- **AND** reject the older result if another edit invalidates its evidence before use.

#### Scenario: The workspace is still checking a draft target

- **WHEN** a user asks to review a draft as verification starts
- **THEN** preserve the local draft and explain when review is available again
- **AND** require an explicit retry and matching, verified evidence before sending anything. A changed target invalidates the previous review.

#### Scenario: Two tabs follow the same series of saves

- **WHEN** multiple windows observe the same pending revision after a save
- **THEN** promptly show the invalidation, bound repeated reads and cancel obsolete work when the window leaves
- **AND** allow a newly verified revision to wake the readers without extending the authority of the old one.
