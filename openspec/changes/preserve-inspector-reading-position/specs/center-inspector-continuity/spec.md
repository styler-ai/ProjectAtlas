## ADDED Requirements

### Requirement: Keep the diagram inspector at the reader’s scroll position during live reports

Unrelated activity SHALL preserve scroll position and keyboard focus in an unchanged inspector.

#### Scenario: Expected path

- **WHEN** five or more unchanged reports arrive while the final field is focused
- **THEN** keep the final field visible and focused across pointer and keyboard navigation without freezing activity.

#### Scenario: Verification in progress

- **WHEN** a heartbeat temporarily reports that the checkout is being verified
- **THEN** withdraw live actions and previews. Restore the reading position and focus only after the same publication and selection are current again, unless the reader has moved on.

#### Scenario: Delayed and open previews

- **WHEN** a source preview is open or its response is pending and the reader changes components, opens About, changes checkout or Follow selects a different component
- **THEN** close the previous preview and discard late results even within the same checkout revision.
- **AND** keep the preview available through an unrelated activity update for the same verified selection. Moving the activity marker or camera alone does not change the selection. Other windows keep their own reading positions.

#### Scenario: Task confirmation expires

- **WHEN** an agent inspector with an expanded group loses confirmation of its task source
- **THEN** remove unverified rows. Retain only the open group identifiers for the same window and assignment until the next confirmed checklist.
- **AND** discard this state when the panel closes or the assignment changes.

#### Scenario: Failure control

- **WHEN** the reader changes selection, collapses details or the layout narrows
- **THEN** present the correct new content and sensible focus without restoring a stale offset onto a different element.
