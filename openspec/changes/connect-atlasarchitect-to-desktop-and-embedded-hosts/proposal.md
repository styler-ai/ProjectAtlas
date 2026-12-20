# Open AtlasArchitect beside local ChatGPT and Codex chats and embed the same view in ChatGPT

## Why

A developer watching several agents should be able to ask “Open Atlas Architecture here” and follow their work beside the conversation. Copying a private session URL between windows adds friction. Typing it into a chat also risks sharing local access.

## What Changes

Detect launch, shell, embedding and connectivity independently. Bind each grant to the selected project, checkout, host session and window. Separate observation, navigation and reviewed mutations. Treat a rendered acknowledgement as the success boundary for UI commands.

## Capabilities

- `atlasarchitect-hosts` adds requirements to use one view and one set of Rust operations across local desktop and embedded ChatGPT sessions.

## Impact

Required for **v0.6.0-rc2** under #859. Prove a working path through both local commands and the embedded resource in the first implementation stage. #797 owns CLI migration, #857 installed host verification and #493 release sign-off. The profile ships in RC2 and remains optional to enable.

Owner [#823](https://github.com/styler-ai/ProjectAtlas/issues/823) under #493. RC2 planning proposal. Ready for implementation after planning review and acceptance of the mapping. Implementation and installed verification remain open.

## Non-Goals

No mandatory tunnel, public project hosting, automatic disclosure, second renderer, duplicated chat, implicit account linking, replacement of the regular CLI or reliance on an undocumented host interface.
