"""Exercise the staged npm package against the official archive on this native host."""

import argparse
import hashlib
import json
import os
from pathlib import Path
from queue import Queue
import shutil
import subprocess
import sys
import tempfile
from threading import Thread


def command_line(command, args):
    tokens = [*map(str, command), *map(str, args)]
    if os.name == "nt" and Path(tokens[0]).suffix.lower() == ".cmd":
        # These fixture arguments are complete literal tokens. Deny expansions
        # before invoking the cmd shim that npm generated for the package.
        assert all(not any(char in token for char in '"%\r\n') for token in tokens), tokens
        quoted = " ".join(f'"{token}"' for token in tokens)
        return f'cmd.exe /d /s /v:off /c "{quoted}"'
    return tokens


def run(command, *args, cwd, env, check=True):
    result = subprocess.run(
        command_line(command, args),
        cwd=cwd,
        env=env,
        capture_output=True,
        check=False,
        timeout=120,
    )
    if check and result.returncode:
        output = (result.stdout + result.stderr).decode("utf-8", errors="replace")
        raise RuntimeError(f"Command {result.args!r} exited {result.returncode}\n{output}")
    return result


def shim(shims, name):
    if os.name == "nt":
        return ["pwsh", "-NoProfile", "-File", shims / f"{name}.ps1"]
    return [shims / name]


def interrupt_console(pid, cwd, env):
    # The target and its children share a separate console. Attach only this
    # short-lived sender and deliver the same event as an interactive Ctrl+C.
    source = """
import ctypes, json, os, sys, time
from ctypes import wintypes

api = ctypes.WinDLL('kernel32', use_last_error=True)
api.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
api.OpenProcess.restype = wintypes.HANDLE
api.QueryFullProcessImageNameW.argtypes = [wintypes.HANDLE, wintypes.DWORD,
                                         wintypes.LPWSTR, ctypes.POINTER(wintypes.DWORD)]
api.GetExitCodeProcess.argtypes = [wintypes.HANDLE, ctypes.POINTER(wintypes.DWORD)]
api.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
api.WaitForSingleObject.restype = wintypes.DWORD
api.CloseHandle.argtypes = [wintypes.HANDLE]
api.FreeConsole()
if not api.AttachConsole(int(sys.argv[1])):
    raise ctypes.WinError(ctypes.get_last_error())

pids = (wintypes.DWORD * 64)()
count = api.GetConsoleProcessList(pids, len(pids))
if not 0 < count <= len(pids):
    raise RuntimeError(f'Unexpected process count in test console: {count}')
processes = []
try:
    for pid in pids[:count]:
        if pid == os.getpid():
            continue
        handle = api.OpenProcess(0x00101000, False, pid)  # SYNCHRONIZE | QUERY_LIMITED_INFORMATION
        name = ctypes.create_unicode_buffer(4096)
        size = wintypes.DWORD(len(name))
        if handle:
            api.QueryFullProcessImageNameW(handle, 0, name, ctypes.byref(size))
        processes.append((pid, handle, os.path.basename(name.value)))
    if not api.SetConsoleCtrlHandler(None, True) or not api.GenerateConsoleCtrlEvent(0, 0):
        raise ctypes.WinError(ctypes.get_last_error())
    time.sleep(0.25)
    if not api.FreeConsole():
        raise ctypes.WinError(ctypes.get_last_error())
    time.sleep(0.25)
    observations = []
    for pid, handle, name in processes:
        status = 'unavailable'
        if handle:
            waited = api.WaitForSingleObject(handle, 0)
            if waited == 258 and name.lower() == 'projectatlas.exe':
                waited = api.WaitForSingleObject(handle, 2000)
            if waited == 258:
                status = 'running'
            elif waited == 0:
                code = wintypes.DWORD()
                if api.GetExitCodeProcess(handle, ctypes.byref(code)):
                    status = f'0x{code.value:08x}'
        observations.append({'pid': pid, 'image': name, 'status': status})
    print(json.dumps(observations), flush=True)
finally:
    for _, handle, _ in processes:
        if handle:
            api.CloseHandle(handle)
"""
    return run([sys.executable], "-c", source, pid, cwd=cwd, env=env).stdout.decode("utf-8").strip()


def windows_console_command(command):
    """Run the exact argument vector in a private console with Ctrl+C enabled."""
    source = """
import ctypes, json, os, subprocess, sys, threading, time
from ctypes import wintypes

api = ctypes.WinDLL("kernel32", use_last_error=True)
api.SetConsoleCtrlHandler.argtypes = [ctypes.c_void_p, wintypes.BOOL]
handler = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.DWORD)
received = threading.Event()

@handler
def keep_bootstrap_alive(event):
    if event == 0:
        received.set()
        return True
    return False

# Reset any inherited ignore attribute before launching the tested command.
# Only this bootstrap retains the handler. Console children inherit Ctrl+C enabled.
if not api.SetConsoleCtrlHandler(None, False):
    raise ctypes.WinError(ctypes.get_last_error())
if not api.SetConsoleCtrlHandler(ctypes.cast(keep_bootstrap_alive, ctypes.c_void_p), True):
    raise ctypes.WinError(ctypes.get_last_error())
with subprocess.Popen(json.loads(sys.argv[1])) as child:
    child_pid = child.pid
    status = child.wait()
    if not received.wait(1):
        raise RuntimeError(f"No Ctrl+C receipt in console {os.getpid()} for child {child_pid}")

# The separate sender detaches after delivery. All console children must exit.
pids = (wintypes.DWORD * 64)()
deadline = time.monotonic() + 2
while True:
    count = api.GetConsoleProcessList(pids, len(pids))
    if count == 1 and pids[0] == os.getpid():
        break
    if not count:
        raise ctypes.WinError(ctypes.get_last_error())
    if time.monotonic() >= deadline:
        raise RuntimeError(f"Console {os.getpid()} still has members {list(pids[:min(count, len(pids))])}")
    time.sleep(0.025)
status &= 0xFFFFFFFF
print(f"Ctrl+C observed in console {os.getpid()}, child {child_pid}, status {status}",
      file=sys.stderr, flush=True)
api.ExitProcess(wintypes.UINT(status))
"""
    return [sys.executable, "-c", source, json.dumps(command)]


def verify_mcp(command, cwd, env, version, source, interrupt=False):
    invocation = command_line(command, ["mcp"])
    if interrupt:
        invocation = windows_console_command(invocation)
    with tempfile.TemporaryFile(dir=cwd.parent) as stderr, subprocess.Popen(
        invocation,
        cwd=cwd,
        env=env,
        text=True,
        encoding="utf-8",
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=stderr,
        creationflags=subprocess.CREATE_NEW_CONSOLE if interrupt else 0,
    ) as process:
        def diagnostics():
            stderr.seek(0)
            return stderr.read(8192).decode("utf-8", errors="replace")

        def send(**params):
            process.stdin.write(json.dumps({"jsonrpc": "2.0", **params}) + "\n")
            process.stdin.flush()

        def call(identifier, method, params):
            send(id=identifier, method=method, params=params)
            received = Queue(maxsize=1)
            Thread(target=lambda: received.put(process.stdout.readline()), daemon=True).start()
            response = json.loads(received.get(timeout=15))
            assert response.get("id") == identifier and "result" in response, response
            return response["result"]

        try:
            initialized = call(1, "initialize", {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": {"name": "projectatlas-npm-smoke", "version": "1"},
            })
            assert initialized["serverInfo"] == {"name": "ProjectAtlas", "version": version}, initialized
            send(method="notifications/initialized")
            reply = call(2, "tools/call", {
                "name": "atlas_slice",
                "arguments": {"file": source, "start_line": 1, "end_line": 1},
            })
            assert not reply.get("isError") and "npm_release_probe" in json.dumps(reply), reply
            if interrupt:
                members = interrupt_console(process.pid, cwd, env)
                try:
                    status = process.wait(timeout=10)
                except subprocess.TimeoutExpired as error:
                    raise AssertionError(
                        f"Ctrl+C timed out for {command!r}\n"
                        f"Console members after delivery: {members}\n{diagnostics()}"
                    ) from error
                output = diagnostics()
                receipt = f"Ctrl+C observed in console {process.pid}, child "
                assert any(
                    line.removeprefix("^C").startswith(receipt) and line.endswith(f", status {status}")
                    for line in output.splitlines()
                ), (command, status, output, members)
                print(output.strip())
                return status, json.loads(members)
            process.stdin.close()
            assert process.wait(timeout=10) == 0, diagnostics()
            return 0
        finally:
            if not process.stdin.closed:
                process.stdin.close()
            if process.poll() is None:
                if interrupt:
                    run(["taskkill"], "/f", "/t", "/pid", process.pid, cwd=cwd, env=env, check=False)
                if process.poll() is None:
                    process.kill()


def grant_weak_cache_write(path, cwd, env):
    if os.name == "nt":
        icacls = Path(os.environ["SystemRoot"]) / "System32" / "icacls.exe"
        run([icacls], path, "/grant", "*S-1-5-11:(M)", cwd=cwd, env=env)
    elif sys.platform == "darwin":
        right = "delete" if path.is_dir() else "write"
        run(["/bin/chmod"], "+a", f"everyone allow {right}", path, cwd=cwd, env=env)
    else:
        path.chmod(path.stat().st_mode | 0o022)


def verify_unsafe_cache(atlas, root, repository, env):
    shared = root / "shared cache fixture"
    shared.mkdir()
    grant_weak_cache_write(shared, repository, env)
    if os.name == "nt":
        variable = "LOCALAPPDATA"
        cache = shared / "projectatlas-npm"
    elif sys.platform == "darwin":
        variable = "HOME"
        cache = shared / "Library"
    else:
        variable = "XDG_CACHE_HOME"
        cache = shared / "projectatlas-npm"
    result = run(atlas, "runtime-info", cwd=repository, env={**env, variable: str(shared)}, check=False)
    assert result.returncode and not result.stdout and b"unsafe_cache_directory" in result.stderr, result
    assert not cache.exists(), cache


def executable_digest(path):
    with path.open("rb") as executable:
        return hashlib.file_digest(executable, "sha256").hexdigest()


def verify_windows_cache_drive_alias(atlas, root, repository, env):
    alias_target = root / "private alias target"
    alias_target.mkdir()
    subst = Path(os.environ["SystemRoot"]) / "System32" / "subst.exe"
    drive = next(f"{letter}:" for letter in "ZYXWVUTSRQPONMLKJIHGFED" if not Path(f"{letter}:\\").exists())
    run([subst], drive, alias_target, cwd=repository, env=env)
    try:
        result = run(atlas, "runtime-info", cwd=repository,
                     env={**env, "LOCALAPPDATA": f"{drive}\\cache"}, check=False)
        assert result.returncode and not result.stdout and b"unsafe_cache_directory" in result.stderr, result
        assert not (alias_target / "cache").exists(), alias_target
    finally:
        run([subst], drive, "/d", cwd=repository, env=env)


def verify_windows_mcp_interrupts(native, projectatlas, cmd_shim, root, cwd, env, version, source):
    native_status, _ = verify_mcp([native], cwd, env, version, source, interrupt=True)
    assert native_status != 0, native_status
    native_hex = f"0x{native_status:08x}"

    node_entry = cmd_shim[0].parent.parent / "projectatlas" / "bin.mjs"
    for launcher in (["node", node_entry], cmd_shim):
        status, _ = verify_mcp(launcher, cwd, env, version, source, interrupt=True)
        assert status == native_status, (launcher, status, native_status)

    # PowerShell's initial -File reads redirected input itself when the script
    # contains $input. Call both commands from a script with ordinary shell
    # invocation semantics so the native process owns the open MCP pipe.
    caller = root / "powershell caller.ps1"
    caller.write_text('& $env:PROJECTATLAS_SMOKE_ENTRY @args\nexit $LASTEXITCODE\n', encoding="ascii")
    launch = ["pwsh", "-NoProfile", "-File", caller]
    host_status = None
    for entry in (native, projectatlas[-1]):
        child_env = {**env, "PROJECTATLAS_SMOKE_ENTRY": str(entry)}
        status, members = verify_mcp(launch, cwd, child_env, version, source, interrupt=True)
        exits = [item["status"] for item in members if item["image"].lower() == native.name.lower()]
        assert exits == [native_hex], (entry, native_hex, members)
        if host_status is None:
            host_status = status
        else:
            assert status == host_status, (entry, status, host_status)


def verify_center(native, root, consumer, env):
    # Exercise the actual staged binary on each host. Keep SQLite on the
    # private native fixture volume even when the runner uses tmpfs.
    heartbeat = Path(__file__).resolve().parents[2] / "docs/design/architecture-steering/check_heartbeat.cjs"
    receipt = run(["node", heartbeat], native, cwd=consumer,
                  env={**env, "TEMP": str(root), "TMP": str(root), "TMPDIR": str(root)})
    print(receipt.stdout.decode("utf-8").strip())


def verify_consumer(tarball, archive, version, root, npm_cli=None):
    consumer = root / "consumer fixture"
    repository = root / "source fixture"
    consumer.mkdir()
    repository.mkdir()
    env = {
        **os.environ,
        "HOME": str(root),
        "USERPROFILE": str(root),
        "XDG_CACHE_HOME": str(root / "cache"),
        "LOCALAPPDATA": str(root / "appdata"),
        "PROJECTATLAS_NO_TELEMETRY": "1",
    }
    npm = ["npm"]
    if npm_cli:
        npm = ["node", npm_cli]
        package_parent = npm_cli.parents[2]
        env["PATH"] = str(package_parent / ".bin") + os.pathsep + env["PATH"]
        assert run(npm, "--version", cwd=consumer, env=env).stdout.strip() == b"9.0.0"
    elif os.name == "nt":
        npm_shim = shutil.which("npm.cmd")
        assert npm_shim, "The selected Node installation has no npm command."
        npm = ["node", Path(npm_shim).parent / "node_modules" / "npm" / "bin" / "npm-cli.js"]
    run(npm, "install", tarball, "--ignore-scripts", "--no-fund", "--no-audit", cwd=consumer, env=env)
    shims = consumer / "node_modules" / ".bin"
    atlas = shim(shims, "atlas")
    projectatlas = shim(shims, "projectatlas")

    env.update(PROJECTATLAS_NPM_OFFLINE="1", PROJECTATLAS_NPM_ARCHIVE="")
    missing = run(atlas, "runtime-info", cwd=repository, env=env, check=False)
    assert missing.returncode and not missing.stdout and b"offline_cache_miss" in missing.stderr, missing
    verify_unsafe_cache(atlas, root, repository, env)
    if os.name == "nt":
        verify_windows_cache_drive_alias(atlas, root, repository, env)
    provided = {**env, "PROJECTATLAS_NPM_ARCHIVE": str(archive)}

    def materialize():
        result = run(npm, "explore", "projectatlas", "--", "npm", "run", "materialize", cwd=consumer, env=provided)
        native = Path(result.stdout.decode("utf-8").strip().splitlines()[-1])
        assert native.is_file() and native.is_relative_to(root), result.stdout
        return native

    old_native = materialize()
    old_digest = executable_digest(old_native)
    grant_weak_cache_write(old_native, repository, env)
    unsafe_executable = run(atlas, "runtime-info", cwd=repository, env=env, check=False)
    assert unsafe_executable.returncode and not unsafe_executable.stdout, unsafe_executable
    assert b"offline_cache_miss" in unsafe_executable.stderr, unsafe_executable
    native = materialize()
    assert not old_native.samefile(native) and executable_digest(old_native) == old_digest, native
    info = json.loads(run(atlas, "--format", "json", "runtime-info", cwd=repository, env=env).stdout)
    assert info["version"] == version and Path(info["executable"]).samefile(native), info
    version_output = run([native], "--version", cwd=repository, env=env).stdout
    assert version_output.strip() == f"projectatlas {version}".encode()
    assert run(projectatlas, "--version", cwd=repository, env=env).stdout == version_output

    source = "src/literal & symbol.rs"
    (repository / "src").mkdir()
    (repository / source).write_text("pub fn npm_release_probe() {}\n", encoding="utf-8")
    run(["git"], "init", "--quiet", cwd=repository, env=env)
    run(atlas, "--format", "json", "init", cwd=repository, env=env)
    aliases = [atlas] if os.name != "nt" else [atlas, [shims / "atlas.cmd"]]
    for path in (source, ""):
        args = ("--format", "json", "slice", path, "--start-line", "1", "--end-line", "1")
        expected = run([native], *args, cwd=repository, env=env, check=False)
        for alias in aliases:
            actual = run(alias, *args, cwd=repository, env=env, check=False)
            assert (actual.returncode, actual.stdout, actual.stderr) == (
                expected.returncode, expected.stdout, expected.stderr,
            ), (path, actual, expected)
    verify_mcp(projectatlas, repository, env, version, source)
    if os.name == "nt":
        native_command = [native]
        cmd_shim = [shims / "projectatlas.cmd"]
        verify_mcp(native_command, repository, env, version, source)
        verify_mcp(cmd_shim, repository, env, version, source)
        verify_windows_mcp_interrupts(native, projectatlas, cmd_shim, root, repository, env, version, source)

    verify_center(native, root, consumer, env)

    run(npm, "uninstall", "projectatlas", "--ignore-scripts", cwd=consumer, env=env)
    assert native.is_file() and not list(shims.glob("atlas*")), native
    run(npm, "install", tarball, "--ignore-scripts=false", "--no-fund", "--no-audit", cwd=consumer, env=env)
    assert run(atlas, "--version", cwd=repository, env=env).stdout == version_output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tarball", required=True, type=Path)
    parser.add_argument("--expected-sha256")
    parser.add_argument("--archive", required=True, type=Path)
    parser.add_argument("--version", required=True)
    parser.add_argument("--npm-cli", type=Path)
    args = parser.parse_args()
    if args.expected_sha256 is not None and executable_digest(args.tarball) != args.expected_sha256:
        parser.error("Staged npm tarball differs from the package job output")
    # Use a private profile path on a native volume. A checkout can be shared
    # and the system temp directory can use tmpfs, which the database rejects.
    fixture_parent = Path(os.environ["LOCALAPPDATA"]) if os.name == "nt" else Path.home()
    with tempfile.TemporaryDirectory(prefix="projectatlas-npm-", dir=fixture_parent) as temporary:
        verify_consumer(args.tarball.resolve(), args.archive.resolve(), args.version,
                        Path(temporary).resolve(), args.npm_cli.resolve() if args.npm_cli else None)
    print(f"Verified ProjectAtlas npm {args.version} on {os.name}")


if __name__ == "__main__":
    main()
