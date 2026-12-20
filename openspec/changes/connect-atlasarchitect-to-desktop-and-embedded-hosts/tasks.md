## 1. Contract planning (#823)

- [x] 1.1 Specify atlasarchitect-hosts behavior, failure controls, dependencies and non-goals for #823.

## 2. Implementation and verification (#823)

- [ ] 2.1 Extend the owning OpenSpec change. Link proposal, design, scenario deltas, tasks and test commands to #859 and #857. Define the local, embedded and disconnected behavior before coding.
- [ ] 2.2 Implement discovery and explicit pairing to the existing Center session. Separate context reads, navigation permission and review authority. Show where to revoke access.
- [ ] 2.3 Route short Atlas commands to the live window through authenticated local IPC or loopback. Return the resulting target, window, revision and request ID only after the view confirms the action. Refuse ambiguous, wrong-root, expired and stale requests.
- [ ] 2.4 Register local desktop launch and agent guidance for Codex CLI and ChatGPT Desktop. Prefer Atlas commands even if an MCP connection is available. Verify the app can be used without opening a new chat or copying a secret.
- [ ] 2.5 Package the same view as an MCP Apps resource. Implement the restricted bridge, capability detection, bounded updates, refresh, lifecycle and host-specific fallbacks. Verify the general tool catalog is absent.
- [ ] 2.6 Verify #860 with two windows and a second host. Show an up-to-date graph while assessment is pending. Reconnect after a missed publication, revalidate revisions and confirm one visible review with no duplicate agent invocation. Hidden tabs pause view work without suspending active peers.
- [ ] 2.7 Automate window targeting, reconnect, access denial, echo prevention and theme persistence. Run the installed two-monitor and embedded scenarios in Acceptance criteria. Send exact evidence to #857.
- [ ] 2.8 Run `openspec validate connect-atlasarchitect-to-desktop-and-embedded-hosts --strict` and `cargo test --workspace --all-features --locked`. Record focused reproduction, installed results and limitations under #823.
- [ ] 2.9 Review the final implementation against the architecture diagrams, update the diagrams or implementation until they agree, or reconfirm the reasoned N/A.
