## 1. Contract planning (#859)

- [x] 1.1 Specify atlasarchitect-workspace behavior, failure controls, dependencies and non-goals for #859.

## 2. Implementation and verification (#859)

- [ ] 2.1 Extend the owning OpenSpec changes before coding. Link proposal, design, spec deltas and `tasks.md` to #797, #823 and #857. Map each acceptance row to an owner, test command and evidence. Run strict validation.
- [ ] 2.2 Before wider UI work, pass #860’s Rust reuse, review and token tests. Prove Orders selection → CLI control → confirmed highlight with MCP off, then embedded via #823. Test headless reads.
- [ ] 2.3 Build the versioned hierarchy, persistence, history and recovery. Test rename, deletion, restart and conflicting revisions.
- [ ] 2.4 Connect live agents, Memory Atlas, GitHub and OpenSpec across worktrees. Test deduplication, private memory and stale activity.
- [ ] 2.5 Deliver architecture views, all graph modes, 3D, presets, timeline and analytics. Verify semantic zoom, Follow, accessible alternatives and #857 budgets.
- [ ] 2.6 Implement and verify Explain, steering, opportunities, reviewed Apply and restart recovery. Test a late reply, denied action and duplicate delivery.
- [ ] 2.7 Complete desktop and embedded hosts, themes, token reports and installed acceptance through #857. Record the revision, limitations and independent review under #493.
- [ ] 2.8 Run `openspec validate deliver-live-atlasarchitect-steering --strict` and `cargo test --workspace --all-features --locked`. Record focused reproduction, installed results and limitations under #859.
- [ ] 2.9 Review the final implementation against the architecture diagrams, update the diagrams or implementation until they agree, or reconfirm the reasoned N/A.
