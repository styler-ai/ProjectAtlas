"""One private run using the validated setup, capture, and audit components."""

from __future__ import annotations

from dataclasses import dataclass
import hashlib
import os
import stat
import sys
from pathlib import Path
from typing import Any

from blind_trial_grading import answer_in_bounds
from bounded_agent_capture import run_bounded_task
from evaluate_trial import evaluate_trial
from prepare_v060_trial import DIGEST_COMMAND, prepare_trial
from trace_accounting import CAPTURE_LIMIT
from v060_schedule_run import sync_directory, write_private_bytes
from v060_trial_command import AtlasTreatment


@dataclass(frozen=True)
class TrialInput:
    """The locked per-attempt source identity and phase rules."""

    arm: str
    condition: str
    source_anchor: str
    source_sha256: str
    setup_timeout_seconds: float
    task_timeout_seconds: float
    audit_marker: str


def run_trial_attempt(
    fixture: Path,
    trial: TrialInput,
    command: list[str],
    *, treatment: AtlasTreatment | None,
    environment: dict[str, str],
    trace_directory: Path | None = None,
    source_verification_timeout_seconds: float | None = None,
) -> tuple[dict[str, Any], str | None]:
    """Keep capture bytes and answer material outside the terminal summary."""
    if trial.arm not in {"atlas", "plain"} or (treatment is not None) != (trial.arm == "atlas"):
        raise ValueError("command treatment must match the preregistered arm")
    if trace_directory is not None:
        info = trace_directory.lstat()
        fixture_root = fixture.resolve(strict=True)
        owned_root = trace_directory.resolve(strict=True)
        if (not stat.S_ISDIR(info.st_mode) or info.st_uid != os.getuid() or info.st_mode & 0o077
                or owned_root.is_relative_to(fixture_root) or fixture_root.is_relative_to(owned_root)
                or any(owned_root.iterdir())):
            raise ValueError("capture requires a fresh private directory separate from the source")
        trace_directory = owned_root
    try:
        setup = prepare_trial(
            fixture, arm=trial.arm, condition=trial.condition,
            source_anchor=trial.source_anchor, expected_source_digest=trial.source_sha256,
            runtime=None if treatment is None else treatment.binary,
            runtime_version=None if treatment is None else treatment.version,
            timeout_seconds=trial.setup_timeout_seconds, environment=environment,
        )
    except (OSError, ValueError) as error:
        return {"state": "invalid_setup", "wall_seconds": None,
                "setup": {"state": "setup_rejected", "error_type": type(error).__name__}}, None
    observation: dict[str, Any] = {"setup": setup, "wall_seconds": None}
    if setup["state"] != "ready":
        observation["state"] = "invalid_setup"
        return observation, None

    fixture = fixture.resolve(strict=True)
    env = {**environment, "PROJECTATLAS_NO_TELEMETRY": "1"}
    try:
        capture = run_bounded_task(command, cwd=fixture, env=env, timeout_seconds=trial.task_timeout_seconds,
                                   output_limit_bytes=CAPTURE_LIMIT)
    except OSError as error:
        observation.update({"state": "invalid_setup", "launch_error_type": type(error).__name__})
        return observation, None
    if trace_directory is not None:
        stdout, stderr = capture["stdout"], capture["stderr"]
        if len(stdout) + len(stderr) > CAPTURE_LIMIT:
            raise ValueError("captured output exceeded the frozen evidence bound")
        write_private_bytes(trace_directory / "stdout.jsonl", stdout)
        write_private_bytes(trace_directory / "stderr.txt", stderr)
        sync_directory(trace_directory)
        observation["private_trace_sha256"] = {
            "stdout": hashlib.sha256(stdout).hexdigest(), "stderr": hashlib.sha256(stderr).hexdigest(),
        }
    verification_timeout = trial.setup_timeout_seconds if source_verification_timeout_seconds is None else (
        source_verification_timeout_seconds
    )
    try:
        verify = run_bounded_task([sys.executable, str(DIGEST_COMMAND), str(fixture)], cwd=fixture, env=env,
                                  timeout_seconds=verification_timeout, output_limit_bytes=1024)
    except OSError:
        verify = {"outcome": "unavailable", "wall_seconds": None}
    if verify["outcome"] != "completed":
        integrity = "unavailable"
    elif verify["stdout"].strip() != trial.source_sha256.encode("ascii"):
        integrity = "source_changed"
    elif trial.arm == "plain" and os.path.lexists(fixture / ".projectatlas"):
        integrity = "unexpected_atlas_state"
    else:
        integrity = "unchanged"

    state, trace, answer = evaluate_trial(
        capture, arm=trial.arm,
        allowed_atlas_tools=frozenset() if treatment is None else frozenset(treatment.tools),
        source_unchanged=integrity == "unchanged", audit_marker=trial.audit_marker,
    )
    if answer is not None and not answer_in_bounds(answer):
        state, answer = "audit_failure", None
    observation.update({
        "state": state, "wall_seconds": capture["wall_seconds"],
        "terminal_cleanup_seconds": capture["terminal_cleanup_seconds"],
        "output_size": {part: capture[f"{part}_bytes"] for part in ("stdout", "stderr")},
        "source_integrity": integrity, "source_verification_seconds": verify["wall_seconds"],
        "trace": trace, "process_metrics": capture["process_metrics"],
        "process_metrics_status": capture["process_metrics_status"],
    })
    return observation, answer
