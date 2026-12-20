## ADDED Requirements

### Requirement: Bound Center polling and explain recovery when Reconciling persists

Center clients SHALL bound retries and distinguish pending verification from a missing catalog.

#### Scenario: Expected path

- **WHEN** one or two hosts observe an unchanged verified checkout with an existing catalog
- **THEN** reach usable Current views without redundant polling, with measured request counts and time to Current.

#### Scenario: Failure control

- **WHEN** verification stalls or a real edit invalidates the frame
- **THEN** retain labeled stale data, expose a safe reason and next action and avoid recommending catalog creation or treating unverified content as current.
