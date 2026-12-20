## 1. Contract planning (#797)

- [x] 1.1 Specify atlas-cli-migration behavior, failure controls, dependencies and non-goals for #797.

## 2. Implementation and verification (#797)

- [ ] 2.1 Reconcile the owning OpenSpec change with #859 and #823. Document the two inventories in proposal, design, spec deltas and `tasks.md`. Cover wrong root, missing index and no implicit mutation per [repository rules](https://github.com/styler-ai/ProjectAtlas/blob/main/openspec/config.yaml).
- [ ] 2.2 Record the RC1 → RC2 disposition of every tool against the installed help and plugin manifests. Show the CLI command, scope and test. Give each retained MCP operation a concrete host requirement. Remove redundant tools.
- [ ] 2.3 Test #860 through commands with no browser, hooks disabled and MCP absent. Repeat with supported hooks. Prove the same results, no duplicate assessment and no surprise writes. Include startup, resume, a material change, compaction and handoff.
- [ ] 2.4 Implement missing short commands, typed errors, compact output and authenticated routing to the live Center. Exercise simultaneous CLI processes and ensure a headless read starts no GUI.
- [ ] 2.5 Reuse Rust transport code for the opt-in profile and migrate installer-owned entries only after the replacement workflows pass. Test interrupted upgrade, rollback and running legacy processes.
- [ ] 2.6 Add positive and negative integration tests with MCP disabled and with only the restricted profile. Record exact Rust and OpenSpec verification commands and link results to #857. Obtain independent review before final legacy removal.
- [ ] 2.7 Run `openspec validate migrate-local-atlas-workflows-to-cli --strict` and `cargo test --workspace --all-features --locked`. Record focused reproduction, installed results and limitations under #797.
- [ ] 2.8 Review the final implementation against the architecture diagrams, update the diagrams or implementation until they agree, or reconfirm the reasoned N/A.
