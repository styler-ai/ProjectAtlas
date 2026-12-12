"""Prepare private, independent source snapshots for the scheduled comparison."""

from __future__ import annotations

from collections.abc import Mapping
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
from typing import Any, BinaryIO

from fixture_digest import fixture_digest

LEGACY_CASES = {"cobol-migration": "cobol", "ruby-load-path": "ruby"}
MAX_ARCHIVE_BYTES = 512 * 1024**2
MAX_LEGACY_BYTES = 16 * 1024**2
CHUNK_BYTES = 64 * 1024
MATERIALIZATION_RECEIPT = b"source fixture ready\n"


def copy_bounded(source: BinaryIO, destination: BinaryIO, allowance: int) -> int:
    while chunk := source.read(min(CHUNK_BYTES, allowance + 1)):
        if len(chunk) > allowance:
            raise ValueError("source materialization exceeded its byte bound")
        destination.write(chunk)
        allowance -= len(chunk)
    return allowance


def write_bounded_archive(command: list[str], archive: BinaryIO) -> None:
    with subprocess.Popen(command, stdout=subprocess.PIPE) as process:
        try:
            if process.stdout is None:
                raise RuntimeError("could not establish bounded archive stream")
            copy_bounded(process.stdout, archive, MAX_ARCHIVE_BYTES)
            if process.wait(timeout=5):
                raise subprocess.CalledProcessError(process.returncode, command)
        except BaseException:
            if process.poll() is None:
                process.kill()
            raise


def copy_legacy_snapshot(source: Path, destination: Path) -> None:
    remaining = MAX_LEGACY_BYTES

    def copy_file(source_file: str, dest_file: str) -> str:
        nonlocal remaining
        with open(source_file, "rb") as reader, open(dest_file, "xb") as writer:
            remaining = copy_bounded(reader, writer, remaining)
        shutil.copystat(source_file, dest_file)
        return dest_file

    shutil.copytree(source, destination, dirs_exist_ok=True, symlinks=True, copy_function=copy_file)


def archive_vscode(cache: Path, destination: Path, case: Mapping[str, Any]) -> None:
    revision = case["revision"]
    tree = case["git_tree"]
    if not all(re.fullmatch(r"[0-9a-f]{40}", value) for value in (revision, tree)):
        raise ValueError("a pinned Git commit and tree are required")
    expected_paths = case["tracked_path_count"]
    if type(expected_paths) is not int or not 1 <= expected_paths <= 25_000:
        raise ValueError("the source snapshot is outside the preregistered file bound")
    repository = cache / "corpora" / f"vscode-{revision}.git"
    command = ["git", f"--git-dir={repository}"]
    actual_tree = subprocess.check_output([*command, "rev-parse", f"{revision}^{{tree}}"],
                                         text=True, timeout=15).strip()
    if actual_tree != tree:
        raise ValueError("VS Code source tree changed after preregistration")
    with tempfile.TemporaryFile(dir=destination.parent) as archive:
        write_bounded_archive([*command, "archive", "--format=tar", revision], archive)
        archive.seek(0)
        with tarfile.open(fileobj=archive, mode="r:") as bundle:
            extracted_paths = 0
            for entry in bundle:
                if not entry.isdir():
                    extracted_paths += 1
                    if extracted_paths > expected_paths:
                        raise ValueError("source archive exceeded the preregistered file count")
                bundle.extract(entry, path=destination, filter="data")
            if extracted_paths != expected_paths:
                raise ValueError("source archive omitted preregistered files")


def materialize_case(name: str, cache: Path, attempt_root: Path, case: Mapping[str, Any]) -> Path:
    """Use a fresh destination and verify exact source, never copying tool state or Git history."""
    cache = cache.resolve(strict=True)
    attempt_root = attempt_root.resolve(strict=True)
    if attempt_root.is_relative_to(cache) or cache.is_relative_to(attempt_root):
        raise ValueError("the trial and source cache must be separate roots")
    if not re.fullmatch(r"[0-9a-f]{64}", case["fixture_sha256"]):
        raise ValueError("a locked source digest is required")
    destination = attempt_root / "fixture"
    destination.mkdir(mode=0o700)
    if name in LEGACY_CASES:
        source = cache / "legacy" / LEGACY_CASES[name]
        if any(os.path.lexists(source / entry) for entry in (".git", ".projectatlas")):
            raise ValueError("source cache contains forbidden ambient state")
        copy_legacy_snapshot(source, destination)
    elif name == "huge-vscode":
        archive_vscode(cache, destination, case)
    else:
        raise ValueError("unknown preregistered source fixture")
    if any(os.path.lexists(destination / entry) for entry in (".git", ".projectatlas")):
        raise ValueError("prepared source contains forbidden ambient state")
    if fixture_digest(destination) != case["fixture_sha256"]:
        raise ValueError("prepared source bytes differ from the preregistered digest")
    return destination


if __name__ == "__main__":
    try:
        materialize_case(sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3]), json.loads(sys.argv[4]))
    except (OSError, ValueError, subprocess.SubprocessError, tarfile.TarError) as error:
        sys.exit(type(error).__name__)
    sys.stdout.buffer.write(MATERIALIZATION_RECEIPT)
