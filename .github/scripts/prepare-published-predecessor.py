#!/usr/bin/env python3
"""Bind installed upgrade tests to a pinned published runtime and plugin."""

import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import zipfile


PUBLISHED_INPUTS = {
    "v0.4.5": ("72b424b7bb79b0d413dfb8c1bdd8eae9dc4e196b", "PROJECTATLAS_PREDECESSOR"),
    "v0.5.1": ("92d18070c2f1fbb00b590ae9e84be953d4d495bb", "PROJECTATLAS_CURRENT_STABLE"),
}


# Independently verified native release archives and their executable members.
V051_NATIVE_DIGESTS = {
    "aarch64-apple-darwin": (
        "3a828774efdb77554ff260b8446ffff88c79385ba8c0f7b3fff16d3aeb912860",
        "ccaeea430b275d4772d3a667a18e2f1e9e42a67a4acf3b38dfd12e5e5fe85860",
    ),
    "x86_64-apple-darwin": (
        "a1d62c0a7d76a12362bbbe8c153659528552eedbf20e0a22a4db6d0be860af72",
        "1a5a6a9827e169bfdadb1391f44cc234e7749b65a43260b3fb0ff76891a60def",
    ),
    "x86_64-pc-windows-msvc": (
        "81bd6c4cdccc31373ac52758d8aad61d8e96dfa210cb1d37ef3ab341e7174522",
        "036f6a285502b3cda6be5edd7f25129062e837943d8d4915c81b038e7fd16bb7",
    ),
    "x86_64-unknown-linux-gnu": (
        "dd1d502dff0bbe0f0cb22e5f1fdbc6884e5e133b463f189d0b0f52e6980d3c99",
        "b9975ef187de4e1473ad36bc82810f2989a47e55ee1eed593d37da21e1a4e607",
    ),
}


def file_sha256(path):
    """Hash complete files with bounded reads on the native Python 3.9 hosts."""
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--suffix", required=True, choices=(
        "x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu",
        "x86_64-apple-darwin", "aarch64-apple-darwin",
    ))
    parser.add_argument("--destination", required=True, type=Path)
    parser.add_argument("--tag", choices=PUBLISHED_INPUTS, default="v0.4.5")
    args = parser.parse_args()
    expected_commit, prefix = PUBLISHED_INPUTS[args.tag]
    expected_archive, expected_executable = (
        V051_NATIVE_DIGESTS[args.suffix] if args.tag == "v0.5.1" else (None, None)
    )
    root = args.destination.resolve()
    root.mkdir(parents=True, exist_ok=False)
    windows = args.suffix == "x86_64-pc-windows-msvc"
    asset = f"projectatlas-{args.tag}-{args.suffix}.{'zip' if windows else 'tar.gz'}"
    subprocess.run([
        "gh", "release", "download", args.tag, "--repo", "styler-ai/ProjectAtlas",
        "--pattern", asset, "--pattern", "SHA256SUMS", "--dir", str(root),
    ], check=True, timeout=180)
    archive = root / asset
    digest = file_sha256(archive)
    checksums = root / "SHA256SUMS"
    if checksums.read_text(encoding="utf-8").splitlines().count(f"{digest}  {asset}") != 1:
        raise ValueError("Published predecessor archive does not match SHA256SUMS")
    if expected_archive is not None and digest != expected_archive:
        raise ValueError("Published predecessor archive does not match the pinned digest")
    executable = root / ("projectatlas.exe" if windows else "projectatlas")
    if windows:
        with zipfile.ZipFile(archive) as package, executable.open("xb") as output:
            with package.open("projectatlas.exe") as source:
                shutil.copyfileobj(source, output)
    else:
        with tarfile.open(archive) as package, executable.open("xb") as output:
            member = package.getmember("projectatlas/projectatlas")
            if not member.isfile():
                raise ValueError("Published predecessor executable is not a regular file")
            with package.extractfile(member) as source:
                shutil.copyfileobj(source, output)
        executable.chmod(0o755)
    executable_digest = file_sha256(executable)
    if expected_executable is not None and executable_digest != expected_executable:
        raise ValueError("Published predecessor executable does not match the pinned digest")
    if expected_executable is not None:
        (root / "executable.sha256").write_text(f"{expected_executable}\n", encoding="ascii")
    repository = root / "plugin.git"
    subprocess.run(["git", "init", "--bare", str(repository)], check=True, timeout=30)
    git = ["git", "--git-dir", str(repository)]
    subprocess.run([*git, "fetch", "--depth=1", "https://github.com/styler-ai/ProjectAtlas",
                    f"refs/tags/{args.tag}"], check=True, timeout=180)
    commit = subprocess.check_output([*git, "rev-parse", "FETCH_HEAD^{commit}"], text=True).strip()
    if commit != expected_commit:
        raise ValueError("Published predecessor plugin tag changed")
    source_archive = root / "plugin-source.zip"
    subprocess.run([*git, "archive", "--format=zip", f"--output={source_archive}",
                    commit, "plugins/projectatlas"], check=True, timeout=30)
    source_root = root / "source"
    with zipfile.ZipFile(source_archive) as package:
        package.extractall(source_root)
    bindings = {
        f"{prefix}_EXECUTABLE": executable,
        f"{prefix}_EXECUTABLE_SHA256": executable_digest,
        f"{prefix}_SOURCE": source_root,
        f"{prefix}_ARCHIVE": archive,
        f"{prefix}_CHECKSUMS": checksums,
    }
    with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8") as environment:
        for name, path in bindings.items():
            environment.write(f"{name}={path}\n")


if __name__ == "__main__":
    main()
