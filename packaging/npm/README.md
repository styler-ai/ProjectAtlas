# ProjectAtlas for npm

Requires Node 22.21 or later and npm 9 or later. Native runtimes are available for Linux x64 with glibc, Windows x64, and macOS x64 and ARM64.

Install the exact release with `npm install projectatlas@<version>`. Run `npm exec -- atlas --help`, or run `atlas` directly after a global install. Both `atlas` and `projectatlas` run the same native CLI. npm installation runs no lifecycle scripts. The first invocation verifies and caches the matching GitHub Release executable.

To prepare the executable explicitly, run `npm explore projectatlas -- npm run materialize`. Add `--global` to `npm explore` for a globally installed package. The script verifies the executable and prints its full path. A Windows MCP host can use the `.exe` path and pass `mcp` as an argument. Refresh that host configuration after removing or repairing the selected cache slot. For verification on every launch, configure the host with the absolute Node executable and pass the installed package's absolute `bin.mjs` path followed by `mcp`.

At a PowerShell prompt, invoke the installed command normally. For an MCP host with redirected stdin, use one of the shell-free commands above. When `pwsh -File` starts the npm-generated `.ps1` directly, PowerShell can keep reading redirected input after Ctrl+C until it reaches EOF. [PowerShell input handling](https://github.com/PowerShell/PowerShell/blob/v7.6.10/src/Microsoft.PowerShell.ConsoleHost/host/msh/Executor.cs#L183-L218)

For offline use, set `PROJECTATLAS_NPM_OFFLINE=1`. On a cache miss, set `PROJECTATLAS_NPM_ARCHIVE` to the absolute path of the matching release archive. The adapter verifies its digest in either mode. It honors npm's HTTPS proxy, proxy exclusion, and CA file settings. The underlying Node process also supports the standard proxy environment and `NODE_EXTRA_CA_CERTS`.

Use the operating system's per-user cache or a private absolute cache location. ProjectAtlas checks ownership and write permissions before staging or launching. On Windows this uses the inbox Windows PowerShell to check the ACLs on a local NTFS or ReFS path. Use the physical directory path for a relocated cache. On macOS, writable cache volumes must enforce ownership.

Uninstalling removes npm's package and command shims. The verified executables remain in `projectatlas-npm` under the operating system's per-user cache directory. You can remove that directory, including abandoned staging files after an interruption, while its commands and MCP hosts are stopped.

See the [installation and command guide](https://github.com/styler-ai/ProjectAtlas#readme).
