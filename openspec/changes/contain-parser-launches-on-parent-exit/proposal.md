# Close parser processes after an interrupted launch

## Why

On Windows a parser launch deadline can leave a suspended process behind after its parent exits. A developer sees the error but the command capturing its output never finishes.

## What Changes

- Keep ownership of the exact child from creation until successful transfer or cleanup, including when a launch returns late or the caller exits.
- Preserve the original deadline, cancellation, failure reason, containment policy and single recovery attempt. Refuse further launches when cleanup is uncertain.
- Keep other ProjectAtlas launches from inheriting parser pipes. Refuse overlapping creation without waiting on a blocked launch.
- Have an outside process verify that the child exits, both captured streams close and unrelated processes survive.

## Capabilities

### New Capabilities

- `parser-launch-lifetime` covers the interval between a launch request and the running parser session taking ownership.

## Impact

[#871](https://github.com/styler-ai/ProjectAtlas/issues/871) targets RC2 under [#493](https://github.com/styler-ai/ProjectAtlas/issues/493). The CLI parser supervisor, process tests and Windows launch boundary own the change. Check installed workers and index preservation if the shared runtime changes. Ready for implementation after OpenSpec and release mapping review.

## Non-Goals

No changes to parser protocol, production timeouts, worker limits, language selection, index schema or CI scheduling. No process-name cleanup or extra recovery attempts.
