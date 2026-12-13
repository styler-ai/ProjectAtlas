# Project memory-bank

This directory holds versioned development guidance. [Memory Atlas](../docs/agent-integration.md#worktree-memory-and-scoped-reflection) stores scoped decisions and agent checkpoints in each checkout. Link to the owning guidance instead of copying it into a checkpoint.

Read [active-context.md](active-context.md) at startup and after compaction. Keep it concise and current: accepted scope, design choices, verified results, and remaining work. The live tracker, OpenSpec, current source, and test results remain authoritative. Never mark tasks complete based on memory alone.

Use `.worktrees/` for issue and PR checkouts, each with a private ProjectAtlas index. Use the stable version-matched Codex plugin to navigate and refresh the selected checkout. The primary agent implements with the applicable Rust and database skills. Use GPT-6.1 Terra at high for independent code and visual review. Sol at xhigh can provide a second architecture opinion.
