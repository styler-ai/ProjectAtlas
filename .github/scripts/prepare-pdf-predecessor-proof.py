#!/usr/bin/env python3
"""Bind the native predecessor proof to released and held ProjectAtlas bytes."""

import argparse
import hashlib
from importlib.machinery import SourceFileLoader
from io import BytesIO
import json
from pathlib import Path
import shutil
import subprocess
import tarfile
from types import ModuleType
import zipfile


PUBLISHED = ModuleType("published_predecessor")
SourceFileLoader(PUBLISHED.__name__, str(Path(__file__).with_name("prepare-published-predecessor.py"))).exec_module(PUBLISHED)
REPO = "styler-ai/ProjectAtlas"
BASELINE = 48907295461, "5fbf256b36df4092af79cb0167bf05aefb9dca5b", "fix/git-null-config-802"
PACKAGE_LABELS = {
    "x86_64-unknown-linux-gnu": "linux-x64", "x86_64-pc-windows-msvc": "windows-x64",
    "x86_64-apple-darwin": "macos-x64", "aarch64-apple-darwin": "macos-arm64",
}


def api(*args):
    return subprocess.check_output(["gh", "api", *args], timeout=120)


def metadata(path):
    return json.loads(api(f"repos/{REPO}/{path}"))


def artifact_member(run, head, artifacts, name, filename, ceiling):
    artifact = artifacts[name]
    assert artifact["expired"] is False and 0 < artifact["size_in_bytes"] < ceiling
    binding = artifact["workflow_run"]
    assert (binding["id"], binding["head_sha"]) == (run, head)
    raw = api(f"repos/{REPO}/actions/artifacts/{artifact['id']}/zip", "--allow-escape-sequences")
    assert len(raw) == artifact["size_in_bytes"]
    assert "sha256:" + hashlib.sha256(raw).hexdigest() == artifact["digest"]
    with zipfile.ZipFile(BytesIO(raw)) as zipped:
        assert zipped.namelist() == [filename]
        assert 0 < zipped.getinfo(filename).file_size < ceiling
        return zipped.read(filename), artifact["id"]


def held_inputs(run_id, head, branch, target, destination):
    run = metadata(f"actions/runs/{run_id}")
    assert (run["head_sha"], run["head_branch"], run["event"], run["path"]) == (
        head, branch, "workflow_dispatch", ".github/workflows/release.yml",
    )
    assert run["status"] != "completed" or run["conclusion"] == "success"
    job_page = metadata(f"actions/runs/{run_id}/attempts/{run['run_attempt']}/jobs?per_page=100")
    assert job_page["total_count"] == len(job_page["jobs"])
    job, = [job for job in job_page["jobs"] if job["name"] == f"package {PACKAGE_LABELS[target]}"]
    assert (job["head_sha"], job["run_id"], job["status"], job["conclusion"]) == (head, run_id, "completed", "success")
    publication = [job for job in job_page["jobs"] if job["name"] == "publish"]
    assert not publication or publication[0]["conclusion"] == "skipped"
    page = metadata(f"actions/runs/{run_id}/artifacts?per_page=100")
    indexed = {row["name"]: row for row in page["artifacts"]}
    assert len(indexed) == page["total_count"]
    windows = target.endswith("windows-msvc")
    filename = f"projectatlas-v0.5.1-{target}.{'zip' if windows else 'tar.gz'}"
    content, artifact = artifact_member(run_id, head, indexed, f"projectatlas-{target}", filename, 65_000_000)
    proof, proof_artifact = artifact_member(run_id, head, indexed, f"npm-asset-proof-{target}", f"{filename}.sha256", 10_000)
    archive_digest = hashlib.sha256(content).hexdigest()
    runtime_name = "projectatlas.exe" if windows else "projectatlas"
    package_member = runtime_name if windows else f"projectatlas/{runtime_name}"
    first, second = proof.decode("ascii").splitlines()
    assert first == f"{archive_digest}  {filename}"
    runtime_digest, member_path = second.split("  ", 1)
    assert member_path == package_member
    destination.mkdir()
    executable = destination / runtime_name
    with executable.open("xb") as output:
        if windows:
            with zipfile.ZipFile(BytesIO(content)) as package:
                assert package.namelist().count(package_member) == 1
                member = package.getinfo(package_member)
                assert not member.is_dir() and 0 < member.file_size < 200_000_000
                with package.open(member) as source:
                    shutil.copyfileobj(source, output)
        else:
            with tarfile.open(fileobj=BytesIO(content), mode="r:gz") as package:
                member, = [item for item in package.getmembers() if item.name == package_member]
                assert member.isfile() and 0 < member.size < 200_000_000
                with package.extractfile(member) as source:
                    shutil.copyfileobj(source, output)
    assert PUBLISHED.file_sha256(executable) == runtime_digest
    if not windows:
        executable.chmod(0o755)
    return {"executable": str(executable), "runtime_sha256": runtime_digest, "archive_sha256": archive_digest,
            "revision": head, "run": run_id, "job": job["id"], "artifact": artifact, "proof_artifact": proof_artifact}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=PACKAGE_LABELS, required=True)
    parser.add_argument("--candidate-run", type=int, required=True)
    parser.add_argument("--candidate-head", required=True)
    parser.add_argument("--published", type=Path, required=True)
    parser.add_argument("--destination", type=Path, required=True)
    args = parser.parse_args()
    root = args.destination.resolve()
    root.mkdir(exist_ok=False)
    archive_digest, runtime_digest = PUBLISHED.V051_NATIVE_DIGESTS[args.target]
    assert PUBLISHED.file_sha256(args.published) == runtime_digest
    data = {"target": args.target, "published": {
        "tag": "v0.5.1", "revision": PUBLISHED.PUBLISHED_INPUTS["v0.5.1"][0],
        "executable": str(args.published.resolve()), "archive_sha256": archive_digest, "runtime_sha256": runtime_digest,
    }}
    data["memory_capable"] = held_inputs(*BASELINE, args.target, root / "memory-capable")
    data["candidate"] = held_inputs(args.candidate_run, args.candidate_head, "fix/tagged-pdf-admission-796",
                                    args.target, root / "candidate")
    with (root / "inputs.json").open("x", encoding="utf-8", newline="\n") as out:
        json.dump(data, out, sort_keys=True, indent=2)
        out.write("\n")
    print("Verified the published executable and both held archives and executable members.")


if __name__ == "__main__":
    main()
