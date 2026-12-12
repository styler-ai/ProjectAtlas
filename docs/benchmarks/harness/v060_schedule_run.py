"""Private journal driver for one preregistered execution."""

from __future__ import annotations

from collections.abc import Callable, Mapping
import hashlib
import json
import math
import os
from pathlib import Path
from typing import Any

from agent_navigation import append_checkpoint
from blind_trial_grading import answer_in_bounds
from paired_report import COMPLETION_STATES
from v060_trial_lock import validate_lock

MAX_OBSERVATION_BYTES = 32 * 1024
Attempt = Callable[[str, str, str, Path], tuple[dict[str, Any], str | None]]


def sync_directory(path: Path) -> None:
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def write_private_bytes(path: Path, payload: bytes) -> None:
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, "wb") as stream:
        stream.write(payload)
        stream.flush()
        os.fsync(stream.fileno())


def write_private_json(path: Path, value: Any) -> str:
    payload = json.dumps(value, sort_keys=True, allow_nan=False).encode("utf-8") + b"\n"
    write_private_bytes(path, payload)
    return hashlib.sha256(payload).hexdigest()


def run_schedule(
    parent: Path,
    lock_bytes: bytes,
    lock_digest: str,
    inputs: Mapping[str, Path],
    execute_attempt: Attempt,
    *,
    source_commit: str,
    model: str,
    effort: str,
) -> Path:
    """Record each start and terminal observation in order, without retrying a claim."""
    trials = validate_lock(lock_bytes, lock_digest, inputs, source_commit=source_commit,
                           model=model, effort=effort)
    root = parent.resolve(strict=True) / lock_digest
    root.mkdir(mode=0o700)
    write_private_bytes(root / "preregistration.json", lock_bytes)
    journal = root / "journal.jsonl"
    write_private_bytes(journal, b"")
    sync_directory(root)
    sync_directory(root.parent)
    for ordinal, (trial, _, case, condition, arm) in enumerate(trials, 1):
        validate_lock(lock_bytes, lock_digest, inputs, source_commit=source_commit,
                      model=model, effort=effort)
        attempt_root = root / f"attempt-{ordinal:02}"
        attempt_root.mkdir(mode=0o700)
        append_checkpoint({"kind": "start", "lock": lock_digest, "trial": trial}, journal)
        sync_directory(root)
        observation, answer = execute_attempt(case, condition, arm, attempt_root)
        state = observation["state"]
        if state not in COMPLETION_STATES or (answer is not None) != (state == "completed"):
            raise ValueError("attempt returned an invalid answer or outcome contract")
        if answer is not None and not answer_in_bounds(answer):
            raise ValueError("attempt returned an answer outside the lock")
        elapsed = observation.get("wall_seconds")
        if elapsed is None and state == "completed" or elapsed is not None and (
            type(elapsed) not in (int, float) or not math.isfinite(elapsed) or elapsed < 0
        ):
            raise ValueError("attempt wall time must be a finite nonnegative observation")
        encoded = json.dumps(observation, sort_keys=True, allow_nan=False).encode("utf-8")
        if len(encoded) > MAX_OBSERVATION_BYTES:
            if state == "completed":
                state, answer = "audit_failure", None
            integrity = observation.get("source_integrity")
            observation = {"state": state, "wall_seconds": elapsed, "observation_status": "limit_exceeded"}
            if integrity in ("unchanged", "unavailable", "source_changed", "unexpected_atlas_state"):
                observation["source_integrity"] = integrity
        observation_sha = write_private_json(attempt_root / "observation.json", observation)
        answer_sha = None if answer is None else write_private_json(attempt_root / "answer.json", answer)
        write_private_json(attempt_root / "receipt.json", {"lock": lock_digest, "trial": trial,
                           "observation_sha256": observation_sha, "answer_sha256": answer_sha})
        sync_directory(attempt_root)
        append_checkpoint({"kind": "terminal", "lock": lock_digest, "trial": trial,
                           "state": state, "wall_seconds": elapsed}, journal)
    return root
