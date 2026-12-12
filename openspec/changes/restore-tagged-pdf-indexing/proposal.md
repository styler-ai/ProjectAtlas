# Restore tagged PDF indexing

## Why

An ordinary four-page tagged PDF can exhaust the parser's execution budget during initial indexing and block publication for every source file in the project. The published v0.5.1 and later held baseline reproduce this with tagged exports from Chromium and LibreOffice Writer. The untagged copies render the same text and index successfully. Adding the tagged Chromium copy to a verified repository also blocks refresh, and the error omits the PDF path. A separate safely admitted document produces incomplete coverage, but direct search omits that information when reporting matches in persisted text. [Issue #796](https://github.com/styler-ai/ProjectAtlas/issues/796)

## What Changes

Repair the measured parser cost so ordinary tagged documents can complete within a justified finite budget. Preserve strict validation of selected page content and reachable Form content. Identify the repository-relative document when extraction stops and expose the stored coverage gap when that document is included in a search.

## Capabilities

- `rc3-document-index-continuity` covers tagged PDF admission, ordinary source publication and actionable document-local diagnostics.

## Impact

#796 affects the bounded PDF guest, its native execution boundary, document failure reporting during full and incremental indexing, and coverage reporting for lexical search. The issue is planned before the accepted #490 evaluation baseline and integrated #493 release verification.
