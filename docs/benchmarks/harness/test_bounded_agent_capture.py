"""Deterministic process controls. No model or benchmark case is invoked."""

import json
import os
from pathlib import Path
import sys
import tempfile
import time
from unittest.mock import patch

import psutil

from bounded_agent_capture import run_bounded_task

LIMIT = 2 * 1024**2


def run(root, program, seconds=4):
    return run_bounded_task(
        [sys.executable, "-c", program], cwd=root, env=os.environ.copy(),
        timeout_seconds=seconds, output_limit_bytes=LIMIT,
    )


def stopped(path):
    pid = int(path.read_text())
    deadline = time.monotonic() + 2
    while time.monotonic() < deadline:
        try:
            child = psutil.Process(pid)
            if not child.is_running() or child.status() == psutil.STATUS_ZOMBIE:
                return True
        except psutil.NoSuchProcess:
            return True
        time.sleep(0.01)
    return False


with tempfile.TemporaryDirectory(prefix="490-bounded-sampler-cases-") as directory:
    root = Path(directory)
    exact = run(root, 'import sys; sys.stdout.buffer.write(b"a"*1048576); sys.stderr.buffer.write(b"b"*1048576)')
    assert exact["outcome"] == "completed" and exact["returncode"] == 0
    assert exact["stdout"] == b"a"*(LIMIT//2) and exact["stderr"] == b"b"*(LIMIT//2)
    assert exact["process_metrics_status"] in {"sampled", "access_denied"}

    overflow = run(root, 'import sys; sys.stderr.buffer.write(b"a"*2097153)')
    assert overflow["outcome"] == "output_limit" and overflow["stderr_bytes"] == LIMIT

    detached_pipes = """
import subprocess,sys,time
from pathlib import Path
child = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(12)'],
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
Path('silent.pid').write_text(str(child.pid))
print('parent exits', flush=True)
"""
    silent = run(root, detached_pipes)
    assert silent["outcome"] == "completed" and silent["stdout"] == b"parent exits\n"
    assert stopped(root / "silent.pid")

    held_pipes = """
import subprocess,sys
from pathlib import Path
child = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(12)'])
Path('pipe.pid').write_text(str(child.pid))
"""
    held = run(root, held_pipes, seconds=1)
    assert held["outcome"] == "timed_out" and stopped(root / "pipe.pid")

    assert held["process_metrics_status"] in {"sampled", "access_denied"}
    if held["process_metrics_status"] == "access_denied":
        assert held["process_metrics"] is None

    from bounded_agent_capture import ProcessTreeSampler

    original_stop = ProcessTreeSampler.stop

    def inaccessible_sample(sampler):
        try:
            original_stop(sampler)
        except RuntimeError as error:
            if not isinstance(error.__cause__, psutil.AccessDenied):
                raise
        try:
            raise psutil.AccessDenied()
        except psutil.AccessDenied as error:
            raise RuntimeError("process sampler failed") from error

    with patch("bounded_agent_capture.ProcessTreeSampler.stop", inaccessible_sample):
        denied = run(root, "import sys; sys.stdout.write('retained')")
    assert denied["outcome"] == "completed" and denied["stdout"] == b"retained"
    assert denied["process_metrics_status"] == "access_denied" and denied["process_metrics"] is None

    with patch("bounded_agent_capture.ProcessTreeSampler._sample", lambda _self: None):
        missed = run(root, "import sys; sys.stdout.write('short-lived'); sys.exit(7)")
    assert missed["outcome"] == "failed_exit" and missed["returncode"] == 7
    assert missed["stdout"] == b"short-lived"
    assert missed["process_metrics_status"] == "no_observation" and missed["process_metrics"] is None

    closed = run(root, 'import os,time; os.close(1); os.close(2); time.sleep(12)', seconds=1)
    assert closed["outcome"] == "timed_out" and closed["returncode"] != 0
    assert closed["process_metrics_status"] == "sampled"
    assert closed["process_metrics"]["peak_rss_bytes"] > 0

    failed = run(root, 'import sys; print("ordinary failure", file=sys.stderr); sys.exit(7)')
    assert failed["outcome"] == "failed_exit" and failed["returncode"] == 7
    assert failed["stderr"] == b"ordinary failure\n"

print(json.dumps({
    "locked_psutil": psutil.__version__,
    "synthetic_cases": ["exact shared cap", "one byte overflow", "successful parent with silent descendant",
                        "timed out inherited pipe after parent exit", "timed out with pipes closed",
                        "ordinary unsuccessful exit", "unavailable native counters retain the output and verdict",
                        "sampling misses a short-lived root without losing its verdict"],
    "model_trials": 0,
    "historical_harness_changed": False,
}, indent=2))
