#!/usr/bin/env python3
"""Verify the tested npm package and guard its registry publication."""

import argparse
import base64
import hashlib
import json
import os
import re
import tarfile
import time
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import Request, urlopen

from release_version import parse_release_version


PACKAGE = "projectatlas"
REGISTRY = "https://registry.npmjs.org"
REPOSITORY = "git+https://github.com/styler-ai/ProjectAtlas.git"
PROVENANCE = "https://slsa.dev/provenance/v1"
PUBLISH = "https://github.com/npm/attestation/tree/main/specs/publish/v0.1"
MAX_METADATA_BYTES = 100_000
TARGETS = {
    "x86_64-unknown-linux-gnu": "tar.gz",
    "x86_64-pc-windows-msvc": "zip",
    "x86_64-apple-darwin": "tar.gz",
    "aarch64-apple-darwin": "tar.gz",
}


def json_member(archive, name):
    member = archive.getmember(f"package/{name}")
    if not member.isfile() or not 0 < member.size <= MAX_METADATA_BYTES:
        raise ValueError(f"Invalid staged npm member: {name}")
    with archive.extractfile(member) as stream:
        return json.load(stream)


def read_staged_package(tarball, version, revision):
    """Read the exact npm tarball's integrity and four validated native inputs."""
    if not re.fullmatch(r"[a-f0-9]{40}", revision):
        raise ValueError("Invalid expected npm source revision")
    with tarball.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha512").digest()
        stream.seek(0)
        with tarfile.open(fileobj=stream, mode="r:gz") as archive:
            config = json_member(archive, "package.json")
            native = json_member(archive, "native-assets.json")
    if (config["name"], config["version"], config["repository"]["url"]) != (
        PACKAGE, version.package_version, REPOSITORY,
    ) or config.get("private", False) is not False:
        raise ValueError("Staged npm package identity differs")
    if (native["version"], native["sourceRevision"]) != (version.package_version, revision):
        raise ValueError("Staged native manifest revision or version differs")
    assets = native["assets"]
    if assets.keys() != TARGETS.keys():
        raise ValueError("Staged package does not cover the expected native platforms")
    expected_archives = {}
    for target, extension in TARGETS.items():
        expected = assets[target]
        sha = expected["archiveSha256"]
        size = expected["archiveBytes"]
        if not re.fullmatch(r"[a-f0-9]{64}", sha) or type(size) is not int or size < 1:
            raise ValueError(f"Invalid staged archive proof for {target}")
        expected_archives[f"{PACKAGE}-{version.tag}-{target}.{extension}"] = (sha, size)
    return digest, expected_archives


def verify_hosted_assets(release, version, expected_archives):
    if (release["tag_name"], release["draft"], release["prerelease"]) != (version.tag, False, True):
        raise ValueError("GitHub prerelease identity differs from the npm candidate")
    hosted = {item["name"]: item for item in release["assets"]}
    if len(hosted) != len(release["assets"]):
        raise ValueError("GitHub release has duplicate asset names")
    for name, (sha, size) in expected_archives.items():
        archive = hosted[name]
        if (archive["digest"], archive["size"], archive["state"]) != (
            f"sha256:{sha}", size, "uploaded",
        ):
            raise ValueError(f"GitHub archive differs from the staged npm package: {name}")


def verify_prepared_assets(directory, expected_archives):
    checksums = {}
    for line in (directory / "SHA256SUMS").read_text(encoding="utf-8").splitlines():
        digest, name = line.split("  ", 1)
        if name in checksums:
            raise ValueError("Prepared release SHA256SUMS includes a duplicate archive")
        checksums[name] = digest
    for name, (sha, size) in expected_archives.items():
        archive = directory / name
        with archive.open("rb") as stream:
            actual_sha = hashlib.file_digest(stream, "sha256").hexdigest()
        if (checksums.get(name), actual_sha, archive.stat().st_size) != (sha, sha, size):
            raise ValueError(f"Prepared GitHub archive differs from the tested npm package: {name}")


def registry_json(path):
    request = Request(f"{REGISTRY}/{path}", headers={"Accept": "application/json", "Cache-Control": "no-cache"})
    try:
        with urlopen(request, timeout=20) as response:
            data = response.read(MAX_METADATA_BYTES + 1)
            if response.geturl() != request.full_url or len(data) > MAX_METADATA_BYTES:
                raise ValueError("Unexpected npm registry response")
            return json.loads(data)
    except HTTPError as error:
        if error.code == 404:
            return None
        raise


def verify_registry_identity(version, integrity, entry):
    dist = entry["dist"]
    if (entry["name"], entry["version"], dist["integrity"], dist["tarball"]) != (
        PACKAGE, version.package_version, integrity,
        f"{REGISTRY}/{PACKAGE}/-/{PACKAGE}-{version.package_version}.tgz",
    ):
        raise ValueError("Existing npm package version differs from the tested tarball")


def publication_required(version, integrity, entry, dist_tags):
    """Admit a first publication or recognize an unchanged published version."""
    tags = {} if dist_tags is None else dist_tags
    active = tags.get("next")
    if tags.get("latest") == version.package_version:
        raise ValueError("npm latest already points at the release candidate")
    superseded = False
    if active is not None:
        previous = parse_release_version(active, source="workspace")
        previous_rank = previous.numbers + (previous.rc_number is None, previous.rc_number or 0)
        release_rank = version.numbers + (version.rc_number is None, version.rc_number or 0)
        superseded = previous_rank > release_rank
    if entry is None:
        if superseded or active == version.package_version:
            raise ValueError("Inconsistent or newer npm next dist-tag prevents publishing")
        return True

    verify_registry_identity(version, integrity, entry)
    if active != version.package_version and not superseded:
        raise ValueError("Existing npm version does not own the expected next tag")
    dist = entry["dist"]
    attestations = dist.get("attestations", {})
    if (attestations.get("url"), attestations.get("provenance", {}).get("predicateType")) != (
        f"{REGISTRY}/-/npm/v1/attestations/{PACKAGE}@{version.package_version}", PROVENANCE,
    ):
        raise ValueError("Existing npm version does not expose the expected provenance")
    return False


def verify_provenance(audit, version, revision, digest):
    """Bind npm's verified signature results to the tested bytes and workflow."""
    if audit["invalid"] or audit["missing"]:
        raise ValueError("npm reported missing or invalid signatures")
    rows = [row for row in audit["verified"] if (row["name"], row["version"], row["location"]) == (
        PACKAGE, version.package_version, f"node_modules/{PACKAGE}",
    )]
    if len(rows) != 1 or rows[0]["registry"].rstrip("/") != REGISTRY:
        raise ValueError("npm did not verify the exact direct package on the public registry")
    subject = {"name": f"pkg:npm/{PACKAGE}@{version.package_version}", "digest": {"sha512": digest.hex()}}
    predicates = {}
    for item in rows[0]["attestationBundles"]:
        predicate_type = item["predicateType"]
        if predicate_type not in {PROVENANCE, PUBLISH}:
            continue
        statement = json.loads(base64.b64decode(item["bundle"]["dsseEnvelope"]["payload"], validate=True))
        if predicate_type in predicates or (statement["predicateType"], statement["subject"]) != (
            predicate_type, [subject],
        ):
            raise ValueError("npm attestation does not bind the exact tested bytes")
        predicates[predicate_type] = statement["predicate"]
    if predicates.keys() != {PROVENANCE, PUBLISH}:
        raise ValueError("npm requires both publication and provenance attestations")
    published = predicates[PUBLISH]
    if (published["name"], published["version"], published["registry"].rstrip("/")) != (
        PACKAGE, version.package_version, REGISTRY,
    ):
        raise ValueError("Signed npm package identity differs")
    build = predicates[PROVENANCE]["buildDefinition"]
    workflow = build["externalParameters"]["workflow"]
    expected_repository = "https://github.com/styler-ai/ProjectAtlas"
    if (workflow["repository"].lower(), workflow["path"], workflow["ref"]) != (
        expected_repository.lower(), ".github/workflows/release.yml", "refs/heads/main",
    ):
        raise ValueError("Signed npm publication came from a different workflow")
    if not any(
        entry["uri"] == f'git+{workflow["repository"]}@{workflow["ref"]}'
        and entry.get("digest", {}).get("gitCommit") == revision
        for entry in build["resolvedDependencies"]
    ):
        raise ValueError("Signed npm publication identifies a different release revision")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--tarball", required=True, type=Path)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--release", type=Path)
    source.add_argument("--prepared-assets", type=Path)
    parser.add_argument("--verify-published", action="store_true")
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    version = parse_release_version(args.version, source="release")
    if not version.is_prerelease:
        parser.error("this workflow publishes npm release candidates")
    if args.prepared_assets and (args.verify_published or args.audit):
        parser.error("hosted readback requires the published release JSON")
    digest, archives = read_staged_package(args.tarball, version, args.revision)
    integrity = "sha512-" + base64.b64encode(digest).decode()
    endpoint = f"{PACKAGE}/{version.package_version}"
    if args.prepared_assets:
        verify_prepared_assets(args.prepared_assets, archives)
        entry = registry_json(endpoint)
        if entry is not None:
            verify_registry_identity(version, integrity, entry)
        return
    release = json.loads(args.release.read_text(encoding="utf-8"))
    verify_hosted_assets(release, version, archives)
    if args.audit:
        verify_provenance(json.loads(args.audit.read_text(encoding="utf-8")), version, args.revision, digest)
    for attempt in range(6 if args.verify_published else 1):
        entry = registry_json(endpoint)
        tags = registry_json(f"-/package/{PACKAGE}/dist-tags")
        if not args.verify_published or (entry is not None and tags is not None):
            try:
                needed = publication_required(version, integrity, entry, tags)
            except ValueError:
                if not args.verify_published or attempt == 5:
                    raise
                time.sleep(5)
                continue
            if not args.verify_published or not needed:
                print(f"Verified npm publication input for {PACKAGE}@{version.package_version}")
                if "GITHUB_OUTPUT" in os.environ and not args.verify_published:
                    with Path(os.environ["GITHUB_OUTPUT"]).open("a", encoding="utf-8") as output:
                        print(f"publish={'true' if needed else 'false'}", file=output)
                        print(f"bootstrap={'true' if tags is None else 'false'}", file=output)
                return
        if attempt < 5:
            time.sleep(5)
    raise ValueError("The published npm version is not visible on the registry")


if __name__ == "__main__":
    main()
