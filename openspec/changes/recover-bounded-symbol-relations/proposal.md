# Return actionable recovery for default symbol relations on the RC1 MCP handler

## Why

A navigation request recommended by the installed skill fails on a real symbol even when reduced to one row. The failure looks like invalid caller input and supplies no next call.

## What Changes

Distinguish an exhausted internal decode budget from malformed limits. Return a bounded page when possible, otherwise give an accurate typed recovery with a safe next step on both adapters.

## Capabilities

- `symbol-relations-recovery` adds requirements to distinguish valid requests exceeding the decode budget from malformed caller limits.

## Impact

Detailed graph navigation through atlas and atlas_symbol_relations.

Owner [#849](https://github.com/styler-ai/ProjectAtlas/issues/849) under #493. RC2 planning proposal. Ready for implementation after planning review and acceptance of the mapping. Implementation and installed verification remain open.

## Non-Goals

No unbounded legacy reads or automatic global limit increase.
