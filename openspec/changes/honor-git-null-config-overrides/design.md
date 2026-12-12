# Honor Git null-device configuration overrides

## Goals / Non-Goals

Match Git's documented configuration disable convention within ProjectAtlas's supported direct system and global configuration selection. Keep the existing rules for content-bearing files, excludes, default configuration, cancellation, and publication. Full Git configuration loading and additional null-device spellings are outside this change.

## Decisions

`ConfigEnvironment` captures the original native values. Interpret the exact literal `/dev/null` alongside the existing empty-value handling in `ExternalGitConfig::from_environment_recorded`. Record the original environment values before selection. Handle the token before path resolution or filesystem access. The token expresses a source-selection decision for these two variables and supplies no content path to read, fingerprint, or watch.

This leaves `GIT_CONFIG_NOSYSTEM` precedence intact. An explicitly disabled global config omits both ordinary XDG and home global config sources. The other level remains eligible. If no selected config supplies `core.excludesFile`, use the existing default excludes policy. Keep native path resolution and regular-file validation for selected configuration and excludes files.

Git for Windows maps the documented `/dev/null` spelling in its compatibility layer. The native source and installed-candidate suites both compare Git's direct selectors and exercise the ProjectAtlas CLI and MCP with the retained config and both disabled levels on Linux, both macOS architectures, and Windows. The selector uses exact native-string equality. [Git compatibility source](https://github.com/git/git/blob/master/compat/mingw.c)

The existing selector boundary owns configuration interpretation and its policy evidence. Source admission, document resolution, watch coverage, and publication still use those same owners. No architecture diagram change is required.

## Risks / Trade-offs

A comparison after path resolution could suppress real inputs or treat aliases and alternate spellings as policy exceptions. Check exact native strings before resolution and verify ordinary files with a `null` leaf and the existing regular-symlink behavior. Keep the device and stream refusal controls for actual config and excludes inputs.

Test each disabled level with an effective opposite level, returning both to the same explicit configuration in a fresh process. Prove that captured environment changes trigger reconciliation, while repeated use of the same selected policy reaches a verified no-op. Confirm that outside file changes still reach the watcher when an ordinary input remains selected.

## Migration Plan

Keep the current index schema and use the existing policy capture and refresh mechanisms. Test a new root and a compatible already-published root. Toggle the selected config level across process starts, confirm the expected source and documentation outcomes, preserve identity and approved purposes, and verify a second unchanged refresh. Check whether a predecessor on any supported platform could publish different source or documentation outcomes under the same token. If so, prove that the existing verification and publication path repairs that outcome or update the derivation contract at its owning boundary.

An isolated Linux predecessor check mounted a regular config file at the token path in a private namespace. The predecessor published its exclusion. Under the same raw environment, the corrected runtime published the newly admitted source and resolved its documentation link. The project identity and approved purpose survived the refresh, and a second refresh reused the publication. Native Windows same-token predecessor behavior remains a separate verification case.

## Dependencies / Cross-Issue Impact

The existing `reconcile-external-git-excludes` specification and closed #739 define the supported policy boundary. #563 exposed the issue through its packaged CLI and is closed. #802 is a prerequisite for the real-task baseline in #490 and the installed RC1 acceptance in #493.

## Open Questions

None.
