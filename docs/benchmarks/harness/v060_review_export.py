"""Read private terminal receipts and produce bounded observed benchmark evidence."""

from __future__ import annotations

from collections import Counter
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import stat
from typing import Any

from blind_trial_grading import MAX_ANSWER_BYTES, answer_for_review, answer_in_bounds, grade_journal
from file_work_review import summarize_file_work
from trace_accounting import CAPTURE_LIMIT
from v060_trial_command import READ_ONLY_ATLAS_TOOLS
from paired_observed_metrics import augment_observed_report
from paired_report import ARMS, create_report, replay, schedule
from v060_schedule_run import MAX_OBSERVATION_BYTES
from v060_trial_lock import MAX_LOCK_BYTES

MAX_JOURNAL_BYTES = 24 * 1024
MAX_RECEIPT_BYTES = 1024


@dataclass(frozen=True)
class RecordedRun:
    lock: str
    schedule_bytes: bytes
    journal: list[dict[str, Any]]
    cases: dict[str, str]
    answers: dict[str, str]
    observations: dict[str, Mapping[str, Any]]
    execution_closed: bool
    root: Path


def read_bounded_file(path: Path, byte_limit: int) -> bytes:
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as stream:
        if not stat.S_ISREG(os.fstat(stream.fileno()).st_mode):
            raise ValueError("a private evidence file must be a regular file")
        data = stream.read(byte_limit + 1)
    if len(data) > byte_limit:
        raise ValueError("a private evidence file exceeded its bound")
    return data


def unpack_sealed(path: Path, byte_limit: int, expected_sha: str | None) -> Any:
    data = read_bounded_file(path, byte_limit)
    if hashlib.sha256(data).hexdigest() != expected_sha:
        raise ValueError("private payload does not match the terminal receipt")
    return json.loads(data)


def load_recorded_run(root: Path, lock: str, *, execution_closed: bool) -> RecordedRun:
    if type(execution_closed) is not bool:
        raise ValueError("execution state must be observed explicitly")
    root = root.resolve(strict=True)
    schedule_bytes = read_bounded_file(root / "preregistration.json", MAX_LOCK_BYTES)
    if hashlib.sha256(schedule_bytes).hexdigest() != lock:
        raise ValueError("preregistration changed after the schedule was locked")
    trials = schedule(json.loads(schedule_bytes)["pairs"])
    journal = [json.loads(line) for line in read_bounded_file(root / "journal.jsonl", MAX_JOURNAL_BYTES).splitlines()]
    if any(not isinstance(row, dict) or "correct" in row for row in journal):
        raise ValueError("invalid or prejudged journal record")
    # The replay verifier requires a verdict for complete rows. Use a placeholder only to check event order.
    validation = [{**row, "correct": False} if row.get("kind") == "terminal"
                  and row.get("state") == "completed" else row for row in journal]
    replay(trials, validation, lock, execution_closed=execution_closed)
    ordinals = {row[0]: ordinal for ordinal, row in enumerate(trials, 1)}
    observations: dict[str, Mapping[str, Any]] = {}
    answers = {}
    for event in journal:
        if event["kind"] != "terminal":
            continue
        trial = event["trial"]
        attempt = root / f"attempt-{ordinals[trial]:02}"
        if not stat.S_ISDIR(attempt.lstat().st_mode):
            raise ValueError("private attempt directory has an invalid type")
        receipt = json.loads(read_bounded_file(attempt / "receipt.json", MAX_RECEIPT_BYTES))
        if (set(receipt) != {"lock", "trial", "observation_sha256", "answer_sha256"}
                or (receipt["lock"], receipt["trial"]) != (lock, trial)):
            raise ValueError("terminal receipt belongs to a different attempt")
        observed = unpack_sealed(attempt / "observation.json", MAX_OBSERVATION_BYTES + 1,
                                 receipt["observation_sha256"])
        if (not isinstance(observed, dict) or observed.get("state") != event["state"]
                or observed.get("wall_seconds") != event.get("wall_seconds")):
            raise ValueError("terminal receipt does not agree with the journaled outcome")
        if "file_work" in observed:
            raise ValueError("file-work verdicts cannot be supplied by the runner")
        observations[trial] = observed
        if event["state"] == "completed":
            answer = unpack_sealed(attempt / "answer.json", 6 * MAX_ANSWER_BYTES + 3, receipt["answer_sha256"])
            if not isinstance(answer, str) or not answer_in_bounds(answer):
                raise ValueError("sealed answer lies outside the grading bounds")
            answers[trial] = answer
        elif receipt["answer_sha256"] is not None or os.path.lexists(attempt / "answer.json"):
            raise ValueError("a noncompleted attempt carries an answer")
    return RecordedRun(lock, schedule_bytes, journal, {row[0]: row[2] for row in trials}, answers,
                       observations, execution_closed, root)


def reviewed_observations(run: RecordedRun, rubric: Path | None) -> dict[str, Mapping[str, Any]]:
    """Bind post-run file classifications to sealed traces and the preregistered case witnesses."""
    observations = dict(run.observations)
    if not run.answers:
        return observations
    if rubric is None:
        raise ValueError("completed attempts require the locked grading rubric")
    lock = json.loads(run.schedule_bytes)
    criteria = unpack_sealed(rubric, MAX_LOCK_BYTES, lock["inputs"]["rubric"]["sha256"])
    for ordinal, (trial, _, case, _, arm) in enumerate(schedule(lock["pairs"]), 1):
        if trial not in run.answers:
            continue
        attempt = run.root / f"attempt-{ordinal:02}"
        directory = attempt / "private-trace"
        if not all(stat.S_ISDIR(path.lstat().st_mode) for path in (attempt, directory)):
            raise ValueError("invalid private trace directory")
        observed = run.observations[trial]
        stdout = read_bounded_file(directory / "stdout.jsonl", CAPTURE_LIMIT)
        review = json.loads(read_bounded_file(attempt / "file-review.json", CAPTURE_LIMIT))
        if (not isinstance(review, dict) or set(review) != {"lock", "trial", "stdout_sha256", "actions"}
                or (review["lock"], review["trial"]) != (run.lock, trial)
                or review["stdout_sha256"] != hashlib.sha256(stdout).hexdigest()
                or not isinstance(review["actions"], list)):
            raise ValueError("file-work review belongs to a different attempt or trace")
        witnesses = frozenset(span["path"] for finding in criteria["cases"][case]["findings"]
                              for span in finding["evidence"])
        metrics = summarize_file_work(
            stdout, observed, review["actions"], relevant_paths=witnesses,
            allowed_atlas_tools=READ_ONLY_ATLAS_TOOLS if arm == "atlas" else frozenset(),
        )
        observations[trial] = {**observed, "file_work": metrics}
    return observations


def export_observed(run: RecordedRun, grades: Sequence[dict[str, Any]], *, review_key: bytes,
                    rubric: Path | None = None) -> bytes:
    if not run.execution_closed:
        raise ValueError("public export requires verified end of execution")
    scored = grade_journal(run.journal, run.cases, run.answers, grades, secret=review_key, lock=run.lock)
    report = json.loads(create_report(run.schedule_bytes, scored, run.lock, execution_closed=True))
    masked_by_arm = Counter(trial.rsplit("/", 1)[1] for trial, answer in run.answers.items()
                            if answer_for_review(answer) != answer)
    report["review_projection"] = {
        "completed_answers": len(run.answers),
        "answers_with_masked_tool_mentions": {arm: masked_by_arm[arm] for arm in ARMS},
    }
    return augment_observed_report(json.dumps(report).encode("utf-8"), reviewed_observations(run, rubric))
