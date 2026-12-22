# Center interface language

## Purpose

Let readers use the same live workspace in their preferred interface language without changing code, evidence or instructions.

## ADDED Requirements

### Requirement: Resolve registered languages

The Center SHALL select from registered local catalogs and ship English and German. Adding another catalog and its registration SHALL require no changes to any screen or business logic.

#### Scenario: Automatic and explicit choice

- **WHEN** a new profile opens the Center
- **THEN** match permitted language preferences in order using exact and base-language tags. Choose German for an unsupported first choice followed by de-AT. Fall back to English if none match.
- **AND** show the languages by their own names. Changing to an explicit language survives restart in the local profile. Returning to Automatic follows the current preferences.

#### Scenario: A third catalog and unavailable storage

- **WHEN** a test registers a third catalog and the host refuses persistent settings
- **THEN** expose its name and use its messages with the same screens. Keep the selection for the session, explain that it will not persist and make no permission request.

### Requirement: Preserve meaning across views

The interface SHALL apply one local presentation policy to headings, controls, chart labels, tables, dialogs, status, failure recovery, tooltips, announcements and accessible names in every Center view, standalone graph and supported embedded surface. It SHALL preserve project and protocol data.

#### Scenario: Identical words with different meanings

- **WHEN** controls in different contexts share an English word but perform distinct actions
- **THEN** each translation may reflect its actual effect. Controls for the same action share a message and may use a compact variant with a matching accessible name. The action and target remain unchanged even when two labels are identical.

#### Scenario: Values and untrusted text

- **WHEN** presenting zero, one, several, missing or negative values, dates and percentages alongside an agent report
- **THEN** use locale-aware complete messages and keep UTC periods, chart values and table values unchanged. Render authored names, paths, evidence, agent text and markup-like input literally. No source text is sent for translation.

#### Scenario: Export a theme

- **WHEN** a reader exports the same theme with English and German selected
- **THEN** the export control uses the selected language. Both exports contain identical JSON. Copied host commands and protocol fields retain their original values.

#### Scenario: A language changes during live work

- **WHEN** a reader switches languages in one of two local windows during Follow, a task update, history navigation or approval preview
- **THEN** update both windows using their respective verified state. Keep selection, active project, focus, camera, scroll, filters, folds and drafts. No additional project reads, agent requests, decisions or submissions result from the switch. Revoked or stale data remains unavailable.

### Requirement: Review and ship each catalog

RC2 SHALL require both automated catalog checks and a coding-agent review of each translation in context before publication.

#### Scenario: Missing messages and offline installation

- **WHEN** a key or named placeholder is missing or inconsistent
- **THEN** fail the packaging check. In a damaged runtime use the safe English message. Verify standalone and embedded offline launch, upgrade and local storage failure.

#### Scenario: Natural and concise German

- **WHEN** the installed English and German views are ready
- **THEN** the coding agent reviews every translation with the actual control and outcome, improves awkward or ambiguous text and rechecks the affected screens. Record the scope and representative corrections in #880. Include compact navigation, assistive text, destructive actions and error recovery. Verify desktop and 420 px layouts, keyboard, screen reader, scaled text, reduced motion and imported themes. Unresolved misleading wording blocks release.
