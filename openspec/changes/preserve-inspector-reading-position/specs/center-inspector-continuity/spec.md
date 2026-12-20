## ADDED Requirements

### Requirement: Keep the diagram inspector at the reader’s scroll position during live reports

Unrelated activity SHALL preserve scroll position and keyboard focus in an unchanged inspector.

#### Scenario: Expected path

- **WHEN** five or more unchanged reports arrive while the final field is focused
- **THEN** keep the final field visible and focused across pointer and keyboard navigation without freezing activity.

#### Scenario: Failure control

- **WHEN** the reader changes selection, collapses details or the layout narrows
- **THEN** present the correct new content and sensible focus without restoring a stale offset onto a different element.
