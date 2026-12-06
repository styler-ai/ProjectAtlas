#!/usr/bin/env python3
"""Run the shipped installers and preserve authored state across an RC transition."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


STABLE = "0.5.1"
SOURCE = "src/lib.rs"
ORIGINAL_PURPOSE = "Return the marker from the published stable fixture."
CANDIDATE_PURPOSE = "Return the marker from the candidate fixture."


def digest(path):
    hasher = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            hasher.update(chunk)
    return hasher.hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def fixture_search_path():
    """Keep tools available without inheriting an Atlas installation from another smoke test."""
    entries = os.environ.get("PATH", os.defpath).split(os.pathsep)
    if os.name == "nt":
        atlas_names = ("atlas.exe", "atlas.cmd", "atlas.bat", "atlas.ps1", "atlas.com")
        kept = [
            entry for entry in entries
            if entry and not any((Path(entry.strip('"')) / name).is_file() for name in atlas_names)
        ]
    else:
        kept = [entry for entry in entries if entry and not shutil.which("atlas", path=entry)]
    return os.pathsep.join(kept)


def verify_forwarder_identity(runtime, alias, native, forwarded, version, windows):
    require(native["version"] == version, "Canonical runtime version mismatch")
    require(Path(native["executable"]).resolve() == runtime.resolve(),
            "Canonical runtime reports an unexpected executable")
    if windows:
        # Windows publishes a managed native copy. It reports its own launch path.
        require(digest(alias) == digest(runtime), "Windows forwarder bytes differ from the runtime")
        require(Path(forwarded["executable"]).resolve() == alias.resolve(),
                "Windows forwarder reports an unexpected launch path")
        forwarded = {**forwarded, "executable": native["executable"]}
    require(native == forwarded, "Forwarder runtime capabilities or identity differ")


def verify_roundtrip(candidate_source, candidate_runtime, candidate_version, root):
    windows = os.name == "nt"
    stable_runtime = Path(os.environ["PROJECTATLAS_CURRENT_STABLE_EXECUTABLE"]).resolve()
    stable_source = Path(os.environ["PROJECTATLAS_CURRENT_STABLE_SOURCE"]).resolve()
    require(digest(stable_runtime) == os.environ["PROJECTATLAS_CURRENT_STABLE_EXECUTABLE_SHA256"],
            "Published stable runtime changed after archive verification")
    home = root / "home"
    home.mkdir()
    project = root / "project"
    (project / "src").mkdir(parents=True)
    subprocess.run(["git", "init", "--quiet", str(project)], check=True, timeout=30)
    (project / ".gitignore").write_text(".projectatlas/\n", encoding="utf-8")
    (project / SOURCE).write_text("pub fn package_transition_marker() -> u32 { 42 }\n", encoding="utf-8")
    atlas_dir = project / ".projectatlas"
    env = dict(os.environ, HOME=str(home), CODEX_HOME=str(home / ".codex"),
               USERPROFILE=str(home), APPDATA=str(home / "roaming"), LOCALAPPDATA=str(home / "local"),
               XDG_CONFIG_HOME=str(home / ".config"), XDG_DATA_HOME=str(home / ".local"),
               XDG_CACHE_HOME=str(home / ".cache"), XDG_STATE_HOME=str(home / ".state"),
               PATH=fixture_search_path(),
               PROJECTATLAS_SKIP_USER_PATH_UPDATE="1", PROJECTATLAS_SKIP_CODEX_PLUGIN_UPDATE="1",
               PROJECTATLAS_SKIP_CODEX_MCP_REGISTRY_UPDATE="1", PROJECTATLAS_NO_TELEMETRY="1")

    def run(command, extra_env=None, check=True):
        return subprocess.run(command, cwd=project, env={**env, **(extra_env or {})},
                              capture_output=True, encoding="utf-8", timeout=180, check=check)

    def activate(source, original_runtime, version):
        destination = root / version
        destination.mkdir(exist_ok=True)
        executable = destination / original_runtime.name
        if not executable.exists():
            shutil.copy2(original_runtime, executable)
        require(digest(executable) == digest(original_runtime), "Installer runtime input changed")
        plugin = source / "plugins/projectatlas"
        manifest = json.loads((plugin / ".codex-plugin/plugin.json").read_text(encoding="utf-8"))
        require(manifest["version"] == version, "Plugin manifest and runtime version disagree")
        if windows:
            script = plugin / "scripts/install-runtime.ps1"
            command = ["pwsh", "-NoProfile", "-File", str(script), "-ProjectRoot", str(project),
                       "-ProjectAtlasVersion", f"v{version}", "-RuntimePath", str(executable)]
        else:
            script = plugin / "scripts/install-runtime.sh"
            command = ["bash", str(script), str(project)]
        installed = run(command, {"PROJECTATLAS_VERSION": f"v{version}",
                                  "PROJECTATLAS_RUNTIME_PATH": str(executable)}, check=False)
        require(installed.returncode == 0, f"Installer failed for {version}: {installed.stdout}{installed.stderr}")
        alias = destination / ("atlas.exe" if windows else "atlas")
        require(digest(executable) == digest(original_runtime), "Installed runtime bytes changed")
        identity_args = ["--require-version", version, "--format", "json", "runtime-info"]
        native = json.loads(run([str(executable), *identity_args]).stdout)
        forwarded = json.loads(run([str(alias), *identity_args]).stdout)
        verify_forwarder_identity(executable, alias, native, forwarded, version, windows)
        codex = json.loads((atlas_dir / "projectatlas.mcp.json").read_text(encoding="utf-8-sig"))
        server = codex["mcpServers"]["projectatlas"]
        args = server["args"]
        require(Path(server["command"]).resolve() == executable.resolve()
                and Path(server["cwd"]).resolve() == project.resolve()
                and args[:2] == ["--require-version", version] and args[-1] == "mcp"
                and Path(args[args.index("--db") + 1]).resolve() == (atlas_dir / "projectatlas.db").resolve(),
                "Generated Codex transport selected a different runtime or project")
        print(f"Verified installed {version} runtime SHA256 {digest(executable)}")
        return str(alias)

    def purpose_and_identity(alias, purpose):
        args = [alias, "--format", "json", "summary", SOURCE]
        summary = run(args, check=False)
        if summary.returncode:
            refusal = json.loads(summary.stdout or summary.stderr)
            error = refusal.get("error", refusal)
            require(error["kind"] == "refresh_required", f"Unexpected migration refusal: {error}")
            command = error["next"]["command"]
            require(command in ("watch", "scan"), f"Unexpected refresh route: {command}")
            run([alias, "watch", "--once"] if command == "watch" else [alias, "scan"])
            summary = run(args)
        data = json.loads(summary.stdout)
        require(data["file_purpose"] == purpose and data["file_purpose_status"] == "approved",
                "Version transition lost authored purpose")
        relations = json.loads(run([alias, "--format", "json", "symbols", "relations", "--file", SOURCE]).stdout)
        return relations["symbol_relations"]["anchor"]["entity"]["key"]["project"]

    stable = activate(stable_source, stable_runtime, STABLE)
    run([stable, "init"])
    run([stable, "purpose", "set", SOURCE, ORIGINAL_PURPOSE])
    identity = purpose_and_identity(stable, ORIGINAL_PURPOSE)
    candidate = activate(candidate_source, candidate_runtime, candidate_version)
    require(purpose_and_identity(candidate, ORIGINAL_PURPOSE) == identity, "Upgrade changed project identity")
    run([candidate, "purpose", "set", SOURCE, CANDIDATE_PURPOSE])
    stable = activate(stable_source, stable_runtime, STABLE)
    require(purpose_and_identity(stable, CANDIDATE_PURPOSE) == identity, "Rollback changed project identity")
    print("Upgrade and rollback preserved project identity and both authored changes.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--candidate-runtime", required=True, type=Path)
    parser.add_argument("--candidate-version", required=True)
    args = parser.parse_args()
    source = Path(__file__).resolve().parents[2]
    with tempfile.TemporaryDirectory(prefix="projectatlas-stable-roundtrip-", dir=source) as scratch:
        verify_roundtrip(source, args.candidate_runtime.resolve(), args.candidate_version.removeprefix("v"), Path(scratch))


if __name__ == "__main__":
    main()
