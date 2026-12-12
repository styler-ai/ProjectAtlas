"""Private 0.6 benchmark preflight using the existing ownership and sampling APIs."""

from __future__ import annotations

import math
import os
import selectors
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

import psutil

from mcp_composition import spawn_owned_process, terminate_owned_process
from system_scale import ProcessTreeSampler


def capture_until_deadline(
    process: subprocess.Popen[bytes], limit: int, deadline: float
) -> tuple[str, bytes, bytes]:
    assert process.stdout is not None and process.stderr is not None
    stdout = bytearray()
    stderr = bytearray()
    remaining_bytes = limit
    with selectors.DefaultSelector() as selector:
        selector.register(process.stdout, selectors.EVENT_READ, stdout)
        selector.register(process.stderr, selectors.EVENT_READ, stderr)
        while selector.get_map():
            remaining_seconds = deadline - time.perf_counter()
            if remaining_seconds <= 0:
                return "timed_out", bytes(stdout), bytes(stderr)
            ready = selector.select(remaining_seconds)
            if time.perf_counter() >= deadline:
                return "timed_out", bytes(stdout), bytes(stderr)
            for key, _ in ready:
                chunk = os.read(key.fd, min(65_536, remaining_bytes + 1))
                if not chunk:
                    selector.unregister(key.fileobj)
                    continue
                count = min(remaining_bytes, len(chunk))
                key.data.extend(chunk[:count])
                remaining_bytes -= count
                if count < len(chunk):
                    return "output_limit", bytes(stdout), bytes(stderr)

    # Keep the child PID allocated until owned-group cleanup. Its descendants
    # can survive it even after both captured pipes reach EOF.
    while True:
        remaining_seconds = deadline - time.perf_counter()
        if remaining_seconds <= 0:
            return "timed_out", bytes(stdout), bytes(stderr)
        event = os.waitid(os.P_PID, process.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)
        if event is not None:
            outcome = "completed" if time.perf_counter() < deadline else "timed_out"
            return outcome, bytes(stdout), bytes(stderr)
        time.sleep(min(remaining_seconds, 0.005))


def run_bounded_task(
    arguments: list[str], *, cwd: Path, env: dict[str, str],
    timeout_seconds: float, output_limit_bytes: int,
) -> dict[str, Any]:
    """Capture a bounded Linux trial and reuse the published sampler's counters."""
    if sys.platform != "linux" or not hasattr(os, "WNOWAIT"):
        raise ValueError("the bounded benchmark preflight requires Linux waitid")
    if type(output_limit_bytes) is not int or output_limit_bytes < 1:
        raise ValueError("output limit must be a positive number of bytes")
    if not math.isfinite(timeout_seconds) or timeout_seconds <= 0:
        raise ValueError("timeout must be positive and finite")

    started = time.perf_counter()
    process, job = spawn_owned_process(
        arguments, cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE
    )
    sampler = None
    sampling = False
    metrics = None
    metrics_status = "unavailable"
    try:
        sampler = ProcessTreeSampler(process.pid, cwd, False)
        sampler.start()
        sampling = True
        outcome, stdout, stderr = capture_until_deadline(
            process, output_limit_bytes, started + timeout_seconds
        )
        task_wall = time.perf_counter() - started
    finally:
        try:
            if sampling and sampler is not None:
                try:
                    metrics = sampler.stop()
                    metrics_status = "sampled"
                except RuntimeError as error:
                    if isinstance(error.__cause__, psutil.AccessDenied):
                        metrics_status = "access_denied"
                    elif (
                        error.__cause__ is None
                        and str(error) == "process sampler never observed its root process"
                        and sampler.root_pid not in sampler.observed_pids
                    ):
                        metrics_status = "no_observation"
                    else:
                        raise
        finally:
            try:
                terminate_owned_process(process, job)
            finally:
                if process.stdout is not None:
                    process.stdout.close()
                if process.stderr is not None:
                    process.stderr.close()

    return {
        "outcome": "failed_exit" if outcome == "completed" and process.returncode else outcome,
        "returncode": process.returncode,
        "wall_seconds": task_wall,
        "terminal_cleanup_seconds": max(0.0, time.perf_counter() - started - task_wall),
        "output_limit_bytes": output_limit_bytes,
        "stdout_bytes": len(stdout),
        "stderr_bytes": len(stderr),
        "stdout": stdout,
        "stderr": stderr,
        "process_metrics": metrics,
        "process_metrics_status": metrics_status,
    }
