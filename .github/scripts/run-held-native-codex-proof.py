#!/usr/bin/env python3
"""Verify one held native package with its exact predecessor contract runner."""

from __future__ import annotations

import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import zipfile


def digest(path: Path) -> str:
    hasher = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            hasher.update(chunk)
    return hasher.hexdigest()


def manifest(path: Path) -> dict[str, str]:
    result: dict[str, str] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        match = re.fullmatch(r"([0-9a-f]{64})  (.+)", line)
        if not match or match[2] in result:
            raise ValueError(f"Invalid digest manifest: {path.name}")
        result[match[2]] = match[1]
    return result


def marketplace_environment(workspace: Path, runner_temp: Path) -> dict[str, str]:
    """Present exact release refs to Codex without publishing the held candidate."""
    predecessor_git = runner_temp / "projectatlas-published-predecessor" / "plugin.git"
    predecessor = subprocess.check_output(
        ["git", "--git-dir", predecessor_git, "rev-parse", "FETCH_HEAD^{commit}"],
        text=True, timeout=30,
    ).strip()
    candidate = os.environ["HELD_REVISION"]
    mirror = runner_temp / "projectatlas-proof-marketplace.git"
    subprocess.run(
        ["git", "init", "--quiet", "--bare", "--initial-branch=main", mirror],
        cwd=workspace, check=True, timeout=30,
    )
    subprocess.run(
        ["git", "--git-dir", mirror, "fetch", "--quiet", "--no-tags",
         "--no-recurse-submodules", str(workspace), f"{predecessor}:refs/tags/v0.4.5",
         f"{candidate}:refs/tags/v0.6.0-rc1", f"{candidate}:refs/heads/main"],
        cwd=workspace, check=True, timeout=120,
    )
    return {
        "GIT_CONFIG_COUNT": "1",
        "GIT_CONFIG_KEY_0": f"url.{mirror.as_uri()}.insteadOf",
        "GIT_CONFIG_VALUE_0": "https://github.com/styler-ai/ProjectAtlas.git",
        "GIT_ALLOW_PROTOCOL": "file",
    }


def main() -> None:
    workspace = Path(os.environ["GITHUB_WORKSPACE"]).resolve()
    runner_temp = Path(os.environ["RUNNER_TEMP"]).resolve()
    target = os.environ["PROOF_TARGET"]
    windows = os.name == "nt"
    extension = "zip" if windows else "tar.gz"
    member = "projectatlas.exe" if windows else "projectatlas/projectatlas"
    name = f"projectatlas-v0.6.0-rc1-{target}.{extension}"
    archive = workspace / "release-assets" / name
    contract = workspace / "contract-artifacts"
    expected = manifest(contract / f"{name}.sha256")
    if digest(archive) != expected[name]:
        raise ValueError(f"Held {target} archive digest mismatch")
    runtime = runner_temp / Path(member).name
    with runtime.open("xb") as destination:
        if windows:
            with zipfile.ZipFile(archive) as source, source.open(member) as stream:
                shutil.copyfileobj(stream, destination)
        else:
            with tarfile.open(archive, "r:gz") as source:
                record = source.getmember(member)
                if not record.isfile():
                    raise ValueError(f"Held {target} executable is not a regular file")
                stream = source.extractfile(record)
                if stream is None:
                    raise ValueError(f"Held {target} executable could not be opened")
                with stream:
                    shutil.copyfileobj(stream, destination)
    if digest(runtime) != expected[member]:
        raise ValueError(f"Held {target} executable digest mismatch")
    executable = contract / "bin" / ("e2e_delivery.exe" if windows else "e2e_delivery")
    if not windows:
        runtime.chmod(0o755)
        executable.chmod(0o755)

    tool_env = {
        **os.environ,
        **marketplace_environment(workspace, runner_temp),
        "PROJECTATLAS_MCP_CONTRACT_EXECUTABLE": str(runtime),
        "PROJECTATLAS_MCP_CONTRACT_PLUGIN_ROOT": str(workspace / "plugins" / "projectatlas"),
    }
    test = "packaged_cli_upgrades_published_predecessor_without_losing_state"
    inventory = subprocess.run(
        [executable, "--list"], cwd=workspace, env=tool_env,
        check=True, capture_output=True, text=True, timeout=30,
    )
    if inventory.stdout.splitlines().count(f"{test}: test") != 1:
        raise ValueError(f"Held {target} contract inventory did not contain exactly one {test}")
    print(f"Held {target} verified runtime {expected[member]}", flush=True)
    subprocess.run(
        [executable, test, "--exact", "--include-ignored", "--nocapture"],
        cwd=workspace, env=tool_env, check=True, timeout=600,
    )


if __name__ == "__main__":
    main()
