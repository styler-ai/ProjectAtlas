"""Bind the paired schedule to the exact selected benchmark inputs."""

from __future__ import annotations

from collections.abc import Mapping
import hashlib
import json
import os
from pathlib import Path
import re
from typing import Any

from fixture_digest import fixture_digest
from paired_report import schedule

FILE_ROLES = frozenset({
    "codex", "rg", "atlas_runtime", "prompts", "rubric", "source_cases",
    "runner_manifest", "tool_catalog", "launch_profile", "python", "measurement_environment",
})
SKILL_ROLE = "atlas_skill"
MAX_LOCK_BYTES = 128 * 1024


def expected_inputs(paths: Mapping[str, Path]) -> dict[str, Any]:
    if set(paths) != FILE_ROLES | {SKILL_ROLE}:
        raise ValueError("benchmark input roles must match the preregistered inventory")
    identities = {}
    for role, requested in paths.items():
        path = requested.resolve(strict=True)
        if role == SKILL_ROLE:
            if any(os.path.lexists(path / entry) for entry in (".git", ".projectatlas")):
                raise ValueError("skill contains state outside the packaged input inventory")
            if not (path / "SKILL.md").is_file():
                raise ValueError("the selected Atlas skill is missing")
            identities[role] = {"kind": "directory", "sha256": fixture_digest(path)}
        else:
            if not path.is_file():
                raise ValueError(f"benchmark input {role} is not a regular file")
            with path.open("rb") as stream:
                digest = hashlib.file_digest(stream, "sha256").hexdigest()
            identities[role] = {"kind": "file", "sha256": digest, "bytes": path.stat().st_size}
    return identities


def encode_lock(
    pairs: list[dict[str, Any]], paths: Mapping[str, Path], *, source_commit: str, model: str, effort: str
) -> bytes:
    if (not re.fullmatch(r"[0-9a-f]{40}", source_commit)
            or not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9._:-]*", model)
            or not re.fullmatch(r"[a-zA-Z0-9_-]+", effort)):
        raise ValueError("exact source, model and effort are required")
    if any(set(row) != {"repeat", "case", "condition", "armOrder"} for row in pairs):
        raise ValueError("pairs may only carry the locked scheduling fields")
    schedule(pairs)
    payload = {"schema_version": 1, "pairs": pairs, "source_commit": source_commit,
               "model": model, "effort": effort, "inputs": expected_inputs(paths)}
    encoded = (json.dumps(payload, sort_keys=True, indent=2, allow_nan=False) + "\n").encode("utf-8")
    if len(encoded) > MAX_LOCK_BYTES:
        raise ValueError("benchmark lock exceeded its declared size")
    return encoded


def validate_lock(
    encoded: bytes,
    lock_digest: str,
    paths: Mapping[str, Path],
    *, source_commit: str,
    model: str,
    effort: str,
) -> list[tuple[str, str, str, str, str]]:
    if not 0 < len(encoded) <= MAX_LOCK_BYTES or hashlib.sha256(encoded).hexdigest() != lock_digest:
        raise ValueError("benchmark lock bytes differ from the accepted digest")
    lock = json.loads(encoded)
    if lock["schema_version"] != 1 or (lock["source_commit"], lock["model"], lock["effort"]) != (
        source_commit, model, effort
    ):
        raise ValueError("source, model or effort differ from the locked identities")
    if expected_inputs(paths) != lock["inputs"]:
        raise ValueError("benchmark input bytes changed after preregistration")
    return schedule(lock["pairs"])
