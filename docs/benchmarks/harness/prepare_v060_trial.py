"""Private cold/warm proof using the existing source-state and process readers."""

from __future__ import annotations

import json
import math
import os
import re
import sys
import time
from pathlib import Path
from typing import Any

from bounded_agent_capture import run_bounded_task

SETUP_OUTPUT_LIMIT = 256 * 1024
DIGEST_COMMAND = Path(__file__).with_name("fixture_digest.py").resolve()
SOURCE_WARMUP = "import sys; from pathlib import Path; print(len(Path(sys.argv[1]).read_bytes()))"


def warm_source_path(fixture: Path, relative_file: str) -> Path:
    path = Path(relative_file)
    if path.is_absolute() or ".." in path.parts:
        raise ValueError("warm-up requires a path in the pinned source fixture")
    resolved = (fixture / path).resolve(strict=True)
    if not resolved.is_relative_to(fixture) or not resolved.is_file():
        raise ValueError("warm-up selected source outside the fixture")
    return resolved



def atlas_initialization_verified(stdout: bytes, root: Path) -> bool:
    database = root / ".projectatlas" / "projectatlas.db"
    if not database.is_file() or database.resolve() != database:
        return False
    try:
        result = json.loads(stdout)
        db = result["db"]
        scan = result["scan"]
        files = scan["report"]["overview"]["files"]
        return (
            result["ok"] is True and result["root"] == str(root)
            and db["path"] == str(database) and db["status"] == "created"
            and scan["status"] == "verified" and scan["requested"] is True
            and scan["force_rescan"] is False and type(files) is int and files >= 1
        )
    except (ValueError, KeyError, TypeError, RecursionError):
        return False


def prepare_trial(
    fixture: Path,
    *, arm: str,
    condition: str,
    source_anchor: str,
    expected_source_digest: str,
    runtime: Path | None,
    runtime_version: str | None,
    timeout_seconds: float,
    environment: dict[str, str],
) -> dict[str, Any]:
    """Use one fresh root and a shared setup deadline; emit no source or process output."""
    if arm not in {"atlas", "plain"} or condition not in {"cold", "warm"}:
        raise ValueError("unknown trial arm or condition")
    if not math.isfinite(timeout_seconds) or timeout_seconds <= 0:
        raise ValueError("setup deadline must be positive and finite")
    if not re.fullmatch(r"[0-9a-f]{64}", expected_source_digest):
        raise ValueError("invalid locked fixture digest")
    deadline = time.monotonic() + timeout_seconds
    fixture = fixture.resolve(strict=True)
    if os.path.lexists(fixture / ".projectatlas"):
        raise ValueError("trial fixture already has Atlas state")
    anchor = warm_source_path(fixture, source_anchor)
    index_steps = []
    if arm == "atlas":
        if runtime is None or not runtime.is_absolute() or not runtime_version:
            raise ValueError("Atlas setup requires the locked runtime and version")
        prefix = [str(runtime), "--require-version", runtime_version]
        index_steps.append(("atlas_init", [*prefix, "--format", "json", "init"]))
        if condition == "warm":
            index_steps.append(("atlas_warmup", [*prefix, "overview"]))
    elif runtime is not None or runtime_version is not None:
        raise ValueError("the plain arm may not receive an Atlas executable")

    digest_command = [sys.executable, str(DIGEST_COMMAND), str(fixture)]
    phases = [("verify_source_before", digest_command)]
    if condition == "warm":
        phases.append(("source_warmup", [sys.executable, "-c", SOURCE_WARMUP, str(anchor)]))
    phases.extend(index_steps)
    phases.append(("verify_source_after", digest_command))
    observed = {"verify_source_before": None, "verify_source_after": None}
    measured = []
    outcome = "ready"
    env = {**environment, "PROJECTATLAS_NO_TELEMETRY": "1"}
    for phase, command in phases:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            outcome = "setup_deadline"
            break
        result = run_bounded_task(command, cwd=fixture, env=env, timeout_seconds=remaining,
                                  output_limit_bytes=SETUP_OUTPUT_LIMIT)
        state = result["outcome"]
        if state == "completed" and phase in observed:
            digest = result["stdout"].strip()
            if not re.fullmatch(rb"[0-9a-f]{64}", digest):
                state = "invalid_source_digest"
            else:
                observed[phase] = digest.decode("ascii")
                if observed[phase] != expected_source_digest:
                    state = "fixture_mismatch" if phase == "verify_source_before" else "source_changed"
        if state == "completed" and phase == "source_warmup":
            expected = str(anchor.stat().st_size).encode() + b"\n"
            if result["stdout"] != expected:
                state = "source_warmup_mismatch"
        if state == "completed" and phase == "atlas_init":
            if not atlas_initialization_verified(result["stdout"], fixture):
                state = "unverified_atlas_publication"
        measured.append({"phase": phase, "state": state, "wall_seconds": result["wall_seconds"],
                         "stdout_bytes": result["stdout_bytes"], "stderr_bytes": result["stderr_bytes"]})
        if state != "completed":
            outcome = state
            break
        if time.monotonic() >= deadline:
            outcome = "setup_deadline"
            break
    if arm == "plain" and os.path.lexists(fixture / ".projectatlas"):
        outcome = "unexpected_atlas_state"
    return {"state": outcome, "source_before": observed["verify_source_before"],
            "source_after": observed["verify_source_after"], "phases": measured}
