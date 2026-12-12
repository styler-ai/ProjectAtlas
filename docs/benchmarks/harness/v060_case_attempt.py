"""Join fixed source preparation to the normal bounded Codex attempt."""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass
import json
from pathlib import Path
import sys
import tempfile
import time
from typing import Any

from bounded_agent_capture import run_bounded_task
from materialize_v060_case import MATERIALIZATION_RECEIPT
from v060_trial_attempt import TrialInput, run_trial_attempt
from v060_trial_command import AtlasTreatment, BenchmarkHost, build_trial_command

MATERIALIZATION_COMMAND = Path(__file__).with_name("materialize_v060_case.py").resolve()


@dataclass(frozen=True)
class PairedRunInputs:
    """The selected inputs shared by all attempts in a preregistered schedule."""

    cache: Path
    cases: Mapping[str, Mapping[str, Any]]
    host: BenchmarkHost
    atlas: AtlasTreatment
    common_prompt: str
    prompts: Mapping[str, str]
    audit_prompt: str
    audit_marker: str
    setup_timeout_seconds: float
    task_timeout_seconds: float
    environment: Mapping[str, str]


def execute_case(
    case_name: str,
    condition: str,
    arm: str,
    attempt_root: Path,
    inputs: PairedRunInputs,
) -> tuple[dict[str, Any], str | None]:
    if condition not in {"cold", "warm"} or arm not in {"atlas", "plain"}:
        raise ValueError("a registered condition and tool arm are required")
    case = inputs.cases[case_name]
    treatment = inputs.atlas if arm == "atlas" else None
    prompt = "\n\n".join((inputs.common_prompt, inputs.prompts[case_name], inputs.audit_prompt))
    evidence = attempt_root / "private-trace"
    evidence.mkdir(mode=0o700)
    with tempfile.TemporaryDirectory(prefix="source-", dir=attempt_root) as temporary:
        started = time.monotonic()
        prepared = run_bounded_task(
            [sys.executable, str(MATERIALIZATION_COMMAND), case_name, str(inputs.cache),
             temporary, json.dumps(case, sort_keys=True)], cwd=Path(temporary), env=dict(inputs.environment),
            timeout_seconds=inputs.setup_timeout_seconds, output_limit_bytes=1024,
        )
        materialization_seconds = time.monotonic() - started
        remaining_setup = inputs.setup_timeout_seconds - materialization_seconds
        if (prepared["outcome"] != "completed" or prepared["stdout"] != MATERIALIZATION_RECEIPT
                or remaining_setup <= 0):
            return {"state": "invalid_setup", "wall_seconds": None,
                    "materialization_seconds": materialization_seconds,
                    "end_to_end_seconds": materialization_seconds,
                    "setup": {"state": "materialization_rejected", "capture_state": prepared["outcome"]}}, None
        fixture = Path(temporary) / "fixture"
        trial = TrialInput(arm, condition, case["warmup_anchor"], case["fixture_sha256"],
                           remaining_setup, inputs.task_timeout_seconds, inputs.audit_marker)
        command = build_trial_command(inputs.host, fixture, prompt, arm=arm, treatment=treatment)
        observation, answer = run_trial_attempt(fixture, trial, command, treatment=treatment,
                                                environment=dict(inputs.environment), trace_directory=evidence,
                                                source_verification_timeout_seconds=inputs.setup_timeout_seconds)
        return {**observation, "materialization_seconds": materialization_seconds,
                "end_to_end_seconds": time.monotonic() - started}, answer
