#!/usr/bin/env python3
"""Prepare independently verified upstream legacy-language fixtures."""

import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
from urllib.parse import quote
from urllib.request import urlopen


ROOT = Path(__file__).resolve().parents[2]
MANIFEST = ROOT / "fixtures/languages/v060-pinned-navigation.json"
MAX_FIXTURE_BYTES = 128 * 1024
MAX_UPSTREAM_SLICE_SOURCE_BYTES = 1024 * 1024


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def relative_path(value):
    path = PurePosixPath(value)
    require(
        bool(path.parts) and not path.is_absolute()
        and all(part not in (".", "..") and ":" not in part and "\\" not in part for part in path.parts),
        f"Invalid fixture path {value!r}",
    )
    return Path(*path.parts)


def load_source(project, source, source_dir):
    name = source["path"]
    path = relative_path(name)
    size = source["bytes"]
    limit = MAX_UPSTREAM_SLICE_SOURCE_BYTES if "selected_bytes" in source else MAX_FIXTURE_BYTES
    require(0 < size <= limit, f"Fixture out of size bounds: {name}")
    if source_dir is not None:
        with (source_dir / project["name"] / path).open("rb") as stream:
            data = stream.read(size + 1)
    else:
        url = f'https://raw.githubusercontent.com/{project["repository"]}/{project["revision"]}/{quote(name)}'
        with urlopen(url, timeout=30) as stream:
            data = stream.read(size + 1)
    require(
        len(data) == size and hashlib.sha256(data).hexdigest() == source["sha256"],
        f"Pinned bytes do not match for {project['repository']}/{name}",
    )
    blob = hashlib.sha1(f"blob {size}\0".encode() + data, usedforsecurity=False).hexdigest()
    require(blob == source["git_blob"], f"Git blob does not match for {name}")
    return data


def prepare_project(root, project, source_dir):
    for license_source in project["licenses"]:
        load_source(project, license_source, source_dir)
    for source in project["sources"]:
        data = load_source(project, source, source_dir)
        if "selected_bytes" in source:
            start, end = source["selected_bytes"]
            require(
                0 <= start < end <= len(data) and end - start <= MAX_FIXTURE_BYTES,
                "Source fixture range is out of bounds",
            )
            data = data[start:end]
            require(
                hashlib.sha256(data).hexdigest() == source["fixture_sha256"],
                "Selected source bytes do not match the fixture digest",
            )
        path = root / relative_path(source.get("fixture_path", source["path"]))
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("xb") as stream:
            stream.write(data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--destination", required=True, type=Path)
    parser.add_argument("--source-dir", type=Path, help="Read local copies instead of downloading.")
    args = parser.parse_args()
    manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
    require(manifest["schema_version"] == 1, "Unknown pinned navigation schema")
    projects = manifest["projects"]
    require(
        sorted(project["name"] for project in projects) == [
            "abap", "abap-path", "abap-recursion", "cobol", "cobol-recursion", "fortran",
            "fortran-recursion", "fortran-unused", "ruby", "ruby-nested-usage",
            "ruby-recursion", "ruby-unused", "sql", "sqlite-path", "sqlite-recursion",
        ],
        "Expected the required pinned navigation, trace, cycle, and dead-code witnesses",
    )
    args.destination.mkdir()
    for project in projects:
        require(re.fullmatch(r"[a-zA-Z0-9._-]+/[a-zA-Z0-9._-]+", project["repository"]), "Invalid repository")
        require(re.fullmatch(r"[a-f0-9]{40}", project["revision"]), "Fixture revision is not a full Git object")
        root = args.destination / project["name"]
        root.mkdir()
        prepare_project(root, project, args.source_dir)
        print(f"{project['name']}: pinned source and license digests verified", flush=True)


if __name__ == "__main__":
    main()
