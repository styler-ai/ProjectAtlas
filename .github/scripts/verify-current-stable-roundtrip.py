#!/usr/bin/env python3
"""Run the shipped installers and preserve authored state across an RC transition."""

import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import sqlite3
import subprocess
import sys
import tempfile
from contextlib import closing


STABLE = "0.5.1"
CANDIDATE = "0.6.0-rc1"
NATIVE_SUFFIXES = {
    ("Darwin", "arm64"): "aarch64-apple-darwin",
    ("Darwin", "x86_64"): "x86_64-apple-darwin",
    ("Linux", "x86_64"): "x86_64-unknown-linux-gnu",
    ("Windows", "amd64"): "x86_64-pc-windows-msvc",
}
SOURCE = "src/lib.rs"
ORIGINAL_PURPOSE = "Return the marker from the published stable fixture."
CANDIDATE_PURPOSE = "Return the marker from the candidate fixture."
CANDIDATE_CONTEXT = "Keep the package transition marker in the selected checkout."


def digest(path):
    hasher = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            hasher.update(chunk)
    return hasher.hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def database_schema(path):
    with closing(sqlite3.connect(f"{path.as_uri()}?mode=ro", uri=True)) as connection:
        return connection.execute(
            "SELECT CAST(value AS INTEGER) FROM metadata WHERE key = 'schema_version'"
        ).fetchone()[0]


def verified_database_backup(source, destination):
    with closing(sqlite3.connect(f"{source.as_uri()}?mode=ro", uri=True)) as original:
        with closing(sqlite3.connect(destination)) as copy:
            original.backup(copy)
            require(copy.execute("PRAGMA quick_check").fetchall() == [("ok",)],
                    "Restored or backed-up database failed SQLite integrity validation")


def persistent_database_hashes(path):
    wal = path.with_name(path.name + "-wal")
    return {entry.name: digest(entry) for entry in (path, wal) if entry.exists()}


def fixture_search_path(windows):
    """Keep tools available without inheriting an Atlas installation from another smoke test."""
    entries = os.environ.get("PATH", os.defpath).split(os.pathsep)
    if windows:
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


def verify_roundtrip(workspace, inputs, root):
    windows = os.name == "nt"
    executable_name = "projectatlas.exe" if windows else "projectatlas"
    stable = inputs / "predecessor"
    stable_source = stable / "source"
    stable_runtime = stable / executable_name
    require(stable_runtime.resolve() == stable_runtime and stable_runtime.is_file(),
            "Prepared stable executable must be a regular workspace file")
    expected_stable = (stable / "executable.sha256").read_text(encoding="ascii").strip()
    require(digest(stable_runtime) == expected_stable,
            "Published stable runtime changed after archive verification")
    candidate_runtime = inputs / "candidate" / executable_name
    suffix = NATIVE_SUFFIXES.get((platform.system(), platform.machine().lower()))
    require(suffix is not None, "Native roundtrip target is unsupported")
    extension = "zip" if windows else "tar.gz"
    member = "projectatlas.exe" if windows else "projectatlas/projectatlas"
    manifest_path = workspace / "contract-artifacts" / f"projectatlas-v{CANDIDATE}-{suffix}.{extension}.sha256"
    for path in (candidate_runtime, manifest_path):
        require(path.resolve() == path and path.is_file(), "Verified candidate inputs must be regular workspace files")
    candidate_manifest = manifest_path.read_text(encoding="ascii").splitlines()
    require(candidate_manifest.count(f"{digest(candidate_runtime)}  {member}") == 1,
            "Staged candidate runtime does not match the verified package")
    home = root / "home"
    home.mkdir()
    project = root / "project"
    (project / "src").mkdir(parents=True)
    subprocess.run(["git", "init", "--quiet", str(project)], check=True, timeout=30)
    (project / ".gitignore").write_text(".projectatlas/\n", encoding="utf-8")
    (project / SOURCE).write_text("pub fn package_transition_marker() -> u32 { 42 }\n", encoding="utf-8")
    atlas_dir = project / ".projectatlas"
    database = atlas_dir / "projectatlas.db"
    env = dict(os.environ, HOME=str(home), CODEX_HOME=str(home / ".codex"),
               USERPROFILE=str(home), APPDATA=str(home / "roaming"), LOCALAPPDATA=str(home / "local"),
               XDG_CONFIG_HOME=str(home / ".config"), XDG_DATA_HOME=str(home / ".local"),
               XDG_CACHE_HOME=str(home / ".cache"), XDG_STATE_HOME=str(home / ".state"),
               PATH=fixture_search_path(windows),
               PROJECTATLAS_SKIP_USER_PATH_UPDATE="1", PROJECTATLAS_SKIP_CODEX_PLUGIN_UPDATE="1",
               PROJECTATLAS_SKIP_CODEX_MCP_REGISTRY_UPDATE="1", PROJECTATLAS_NO_TELEMETRY="1")

    def run(command, extra_env=None, check=True):
        return subprocess.run(command, cwd=project, env={**env, **(extra_env or {})},
                              capture_output=True, encoding="utf-8", timeout=180, check=check)

    def activate(source, original_runtime, version):
        destination = root / version
        destination.mkdir(exist_ok=True)
        executable = destination / executable_name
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
                and Path(args[args.index("--db") + 1]).resolve() == database.resolve(),
                "Generated Codex transport selected a different runtime or project")
        print(f"Verified installed {version} runtime SHA256 {digest(executable)}")
        return str(alias)

    def summary_request(alias, check=True):
        return run([alias, "--format", "json", "summary", SOURCE], check=check)

    def error_payload(result, kind):
        require(result.returncode != 0, f"Expected {kind} refusal")
        error = json.loads(result.stdout or result.stderr)
        error = error.get("error", error)
        require(error["kind"] == kind, f"Expected {kind}, got {error}")
        return error

    def purpose_and_identity(alias, purpose):
        summary = summary_request(alias, check=False)
        if summary.returncode:
            error = error_payload(summary, "refresh_required")
            command = error["next"]["command"]
            require(command in ("watch", "scan"), f"Unexpected refresh route: {command}")
            run([alias, "watch", "--once"] if command == "watch" else [alias, "scan"])
            summary = summary_request(alias)
        data = json.loads(summary.stdout)
        require(data["file_purpose"] == purpose and data["file_purpose_status"] == "approved",
                "Version transition lost authored purpose")
        relations = json.loads(run([alias, "--format", "json", "symbols", "relations", "--file", SOURCE]).stdout)
        return relations["symbol_relations"]["anchor"]["entity"]["key"]["project"]

    stable = activate(stable_source, stable_runtime, STABLE)
    run([stable, "init"])
    run([stable, "purpose", "set", SOURCE, ORIGINAL_PURPOSE])
    identity = purpose_and_identity(stable, ORIGINAL_PURPOSE)
    stable_schema = database_schema(database)
    stable_backup = root / "stable-backup.db"
    verified_database_backup(database, stable_backup)

    candidate = activate(workspace, candidate_runtime, CANDIDATE)
    before_migration = persistent_database_hashes(database)
    migration = error_payload(summary_request(candidate, check=False),
                              "schema_migration_required")["schema_migration_required"]
    candidate_schema = migration["supported_schema_version"]
    require(migration["found_schema_version"] == stable_schema < candidate_schema
            and migration["migration_steps_remaining"] > 0
            and migration["runtime_version"] == CANDIDATE
            and "projectatlas init" in migration["recovery"], "Unexpected schema migration handoff")
    require(persistent_database_hashes(database) == before_migration,
            "Migration read changed the stable database")
    run([candidate, "init"])
    require(database_schema(database) == candidate_schema, "Candidate init did not migrate the schema")
    require(purpose_and_identity(candidate, ORIGINAL_PURPOSE) == identity, "Upgrade changed project identity")
    run([candidate, "purpose", "set", SOURCE, CANDIDATE_PURPOSE])
    packet = root / "candidate-context.json"
    packet.write_text(json.dumps({
        "scope": "shared_context", "expected_revision": "0", "upsert": [{
            "key": "package-transition", "summary": CANDIDATE_CONTEXT, "review": "reviewed",
            "lifecycle": {"state": "current"}, "body": {"kind": "technical_context"},
        }],
    }), encoding="utf-8")
    run([candidate, "memory", "update", "--input", str(packet)])
    candidate_backup = root / "candidate-backup.db"
    verified_database_backup(database, candidate_backup)

    prior_runtime = root / STABLE / executable_name
    require(digest(prior_runtime) == expected_stable, "Installed stable runtime changed before rollback")
    before_refusal = persistent_database_hashes(database)
    mismatch = error_payload(summary_request(str(prior_runtime), check=False),
                             "schema_version_mismatch")["schema_version_mismatch"]
    require(mismatch["found_schema_version"] == candidate_schema
            and mismatch["supported_schema_version"] == stable_schema
            and mismatch["runtime_version"] == STABLE
            and "do not reset" in mismatch["recovery"], "Unexpected downgrade refusal")
    require(persistent_database_hashes(database) == before_refusal,
            "Incompatible stable read changed the candidate database")

    # All installer and CLI processes have exited before restoring either fixture backup.
    verified_database_backup(stable_backup, database)
    require(database_schema(database) == stable_schema, "Stable backup restored the wrong schema")
    stable = activate(stable_source, stable_runtime, STABLE)
    require(purpose_and_identity(stable, ORIGINAL_PURPOSE) == identity, "Rollback changed project identity")
    verified_database_backup(candidate_backup, database)
    require(database_schema(database) == candidate_schema, "Candidate backup restored the wrong schema")
    candidate = activate(workspace, candidate_runtime, CANDIDATE)
    require(purpose_and_identity(candidate, CANDIDATE_PURPOSE) == identity, "Recovery changed project identity")
    memory = json.loads(run([candidate, "--format", "json", "memory", "read"]).stdout)
    require(memory["project_instance"] == identity and memory["sequence"] == "1"
            and memory["returned"] == 1 and memory["outcome"]["facts"][0]["fact"]["summary"] == CANDIDATE_CONTEXT,
            "Candidate recovery lost authored Memory Atlas context")
    print(f"Verified schema {stable_schema} to {candidate_schema} migration, stable refusal, "
          "and compatible rollback and recovery with authored state.")


def main():
    require(len(sys.argv) == 1, "The roundtrip reads the prepared workspace inputs")
    workspace = Path(__file__).resolve().parents[2]
    inputs = workspace / ".tmp/projectatlas-current-stable"
    for path in (inputs, inputs / "candidate", inputs / "predecessor", inputs / "predecessor/source"):
        require(path.resolve() == path, "Prepared roundtrip inputs must stay in the workspace")
    with tempfile.TemporaryDirectory(prefix="projectatlas-stable-roundtrip-", dir=workspace) as scratch:
        verify_roundtrip(workspace, inputs, Path(scratch))


if __name__ == "__main__":
    main()
