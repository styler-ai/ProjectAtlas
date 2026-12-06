"""Exercise the staged npm package against the official archive on this native host."""

import argparse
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
import ctypes, sys, time
api = ctypes.WinDLL('kernel32', use_last_error=True)
api.FreeConsole()
if not api.AttachConsole(int(sys.argv[1])):
    raise ctypes.WinError(ctypes.get_last_error())
if not api.SetConsoleCtrlHandler(None, True) or not api.GenerateConsoleCtrlEvent(0, 0):
    raise ctypes.WinError(ctypes.get_last_error())
time.sleep(0.25)
"""
    run([sys.executable], "-c", source, pid, cwd=cwd, env=env)


def verify_mcp(command, cwd, env, version, source, interrupt=False):
    with subprocess.Popen(
        command_line(command, ["mcp"]),
        cwd=cwd,
        env=env,
        text=True,
        encoding="utf-8",
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        creationflags=subprocess.CREATE_NEW_CONSOLE if interrupt else 0,
    ) as process:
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
                interrupt_console(process.pid, cwd, env)
                return process.wait(timeout=10)
            process.stdin.close()
            assert process.wait(timeout=10) == 0, process.stderr.read()
            return 0
        finally:
            if not process.stdin.closed:
                process.stdin.close()
            if process.poll() is None:
                process.kill()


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
    provided = {**env, "PROJECTATLAS_NPM_ARCHIVE": str(archive)}
    materialized = run(npm, "explore", "projectatlas", "--", "npm", "run", "materialize", cwd=consumer, env=provided)
    native = Path(materialized.stdout.decode("utf-8").strip().splitlines()[-1])
    assert native.is_file() and native.is_relative_to(root), materialized.stdout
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
        native_status = verify_mcp(native_command, repository, env, version, source, interrupt=True)
        for launcher in (projectatlas, cmd_shim):
            shim_status = verify_mcp(launcher, repository, env, version, source, interrupt=True)
            assert shim_status == native_status, (launcher, shim_status, native_status)

    run(npm, "uninstall", "projectatlas", "--ignore-scripts", cwd=consumer, env=env)
    assert native.is_file() and not list(shims.glob("atlas*")), native
    run(npm, "install", tarball, "--ignore-scripts=false", "--no-fund", "--no-audit", cwd=consumer, env=env)
    assert run(atlas, "--version", cwd=repository, env=env).stdout == version_output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tarball", required=True, type=Path)
    parser.add_argument("--archive", required=True, type=Path)
    parser.add_argument("--version", required=True)
    parser.add_argument("--npm-cli", type=Path)
    args = parser.parse_args()
    # Keep the proof on the checkout's filesystem. A system temp directory can
    # be tmpfs, which the native database intentionally refuses.
    with tempfile.TemporaryDirectory(prefix="projectatlas-npm-", dir=Path.cwd()) as temporary:
        verify_consumer(args.tarball.resolve(), args.archive.resolve(), args.version,
                        Path(temporary).resolve(), args.npm_cli.resolve() if args.npm_cli else None)
    print(f"Verified ProjectAtlas npm {args.version} on {os.name}")


if __name__ == "__main__":
    main()
