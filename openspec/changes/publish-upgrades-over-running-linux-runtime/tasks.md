## 1. Contract planning (#846)

- [x] 1.1 Specify runtime-upgrade-publication behavior, failure controls, dependencies and non-goals for #846.

## 2. Implementation and verification (#846)

- [ ] 2.1 Reproduce the live and stopped predecessor upgrade using release-only mode and capture running and new binary identities.
- [ ] 2.2 Stage, verify, recheck ownership under serialization and publish atomically with bounded cleanup and rollback.
- [ ] 2.3 Exercise concurrent writers, interruption, unowned destination, final-check failure and supported macOS and Windows behavior.
- [ ] 2.4 Run `openspec validate publish-upgrades-over-running-linux-runtime --strict` and `cargo test --workspace --all-features --locked`. Record focused reproduction, installed results and limitations under #846.
- [ ] 2.5 Review the final implementation against the architecture diagrams, update the diagrams or implementation until they agree, or reconfirm the reasoned N/A.
