## ADDED Requirements

### Requirement: Keep live Center test participants current during slow diagram navigation

The installed browser fixture SHALL distinguish active participants from deliberate expiry.

#### Scenario: Expected path

- **WHEN** navigation to Reader is delayed 16.2 seconds and both participants still report
- **THEN** show two current markers through the UML transition and Back with restored focus and camera.

#### Scenario: Failure control

- **WHEN** the lead stops reporting while the worker remains active
- **THEN** expire only the lead and capture sanitized ages and status on failure without changing the production freshness window.
