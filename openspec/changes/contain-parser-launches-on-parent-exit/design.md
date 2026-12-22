# Parser launch lifetime

## Context

The [supervisor](../../../crates/projectatlas-cli/src/parser_supervisor.rs) runs process creation on a separate thread so the caller can stop at its deadline. A guard reaps an unaccepted child after the launch returns. The test executable can exit before that guard runs. A suspended child then retains inherited streams and the shell keeps waiting. This was observed on Windows both during healthy recovery after an admission stall and before the resident reuse test changed its input. The exact timing of the operating system call in those runs is unknown.

## Goals / Non-Goals

Keep one bounded launch, one owner per child and the existing failure classification. Protect the interval before the launching thread can return a handle. Preserve the broker’s separate worker admission, memory limits and protocol checks. The host process and unrelated children must remain outside the launch’s lifetime boundary.

## Decisions

### Launch and handoff

See [Parser launch lifetime](../../../docs/projectatlas-3-architecture.md#parser-launch-lifetime) for the ownership diagram.

- Keep the existing admission limit, deadline checks and one-way transfer. Cancellation before creation avoids launching. A timeout while creation is pending releases the caller. The outstanding attempt keeps its capacity until transfer or cleanup.
- On Windows establish lifetime control **at creation** for the exact parser launch. Use a private, non-inheritable kill-on-close job with a [creation-time job list](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute). Keep its handle alive through handoff and session shutdown. Use an explicit allowlist for inherited handles. Preserve the closed argument list, verified executable, directory, environment and three redirected streams. If containment cannot be established, fail before running uncontained code.
- The handle allowlist constrains what the parser receives. Another child could still inherit these same handles during creation. Share one process-local guard in the core crate. ProjectAtlas Git, lifecycle and verifier calls take shared access only for spawning. The native launcher takes exclusive access until the three temporary endpoints close. Conflicts return a typed busy error immediately. No waits, message processing or database work run under this guard.
- Embedders must use `projectatlas_core::process_creation::with_inherited_handles` around concurrent launches with broad inheritance. A third party that bypasses the guard can retain a pipe. The private job itself is never inheritable.
- Closing the owning process must end its launch even when the spawn thread never runs another instruction. A guard installed after process creation cannot cover that interval. Waiting indefinitely for the thread would violate cancellation. A job shared with the host would include unrelated children.
- Keep the live-parent cleanup path. Return a known cleanup failure with the triggering error. A caller that has already timed out keeps its original result. While cleanup is pending, the attempt holds capacity. Record a later failure and report it when refusing a subsequent launch. Do not retry an uncertain launch.

## Risks / Trade-offs

- A parent may already run in a job. Exercise the normal shell and hosted Windows runner. Preserve nested worker limits and verify that the unrelated sentinel survives.
- A leaked inheritable handle can keep an output stream open. Exercise both stdout and stderr independently from outside the short-lived parent. Use exact process handles and bounded waits. A test that must perform cleanup fails.
- Keep platform-specific code local. Preserve the existing supported Unix launch and cleanup paths. No index migration or new persistent state is needed.

## Migration Plan

Ship the Windows CLI and packaged worker checks together. Verify successful launches inside a job and failure before any uncontained code can run when job setup is denied. Rolling back the CLI requires no workspace changes and restores the former risk on parent exit.

## Dependencies / Cross-Issue Impact

[#871](https://github.com/styler-ai/ProjectAtlas/issues/871) has no open prerequisite. The existing Windows broker still owns worker admission. A launch failure can block verification of [#859](https://github.com/styler-ai/ProjectAtlas/issues/859). [#493](https://github.com/styler-ai/ProjectAtlas/issues/493) owns final installed checks.

## Open Questions

None.

## Verification

Run the focused supervisor tests and the unfiltered [adversarial harness](../../../crates/projectatlas-cli/tests/parser_supervisor_adversarial.rs) on Windows. Cover cancellation before launch, timeout before and after creation, a late return, successful transfer, cleanup failure and one healthy restart. Verify the prior index after an interrupted packaged worker. Repeat the Windows pre-push check and inspect the selected Windows, Linux and macOS results. Keep evidence of the original failing run separate from recovery.

For the Windows navigation check, run `memory_atlas_cli_and_mcp_share_scoped_authored_state` with two Tokio workers and the default worker count. Read empty recovery and write to a different checkout in the same MCP session. Verify the empty checkout stays at sequence 0, the destination advances to 1 and neither read discloses authored memory or ignored guidance. Concurrent requests can complete in either order.
