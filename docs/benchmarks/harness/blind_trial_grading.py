"""Private projection from completed trial answers to arm-blind grading inputs."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
import hashlib
import hmac
import re
from typing import Any

MAX_ANSWER_BYTES = 8192

DIMENSIONS = {"cobol-migration": 4, "ruby-load-path": 3, "huge-vscode": 3}
VERDICTS = frozenset({"pass", "wrong", "absent", "insufficient_evidence"})
NAVIGATION_TOOL_MENTION = re.compile(
    r"(?<!\w)(?:project[ _-]?atlas|atlas|ripgrep|rg|grep|mcp)(?:[_-][a-z0-9_-]+)?(?!\w)",
    re.IGNORECASE,
)


def review_id(secret: bytes, lock: str, trial: str) -> str:
    if len(secret) < 32 or not re.fullmatch(r"[0-9a-f]{64}", lock):
        raise ValueError("a locked schedule and private review key are required")
    return hmac.new(secret, (lock + "\0" + trial).encode("utf-8"), hashlib.sha256).hexdigest()


def answer_in_bounds(answer: str) -> bool:
    try:
        return 1 <= len(answer.split()) <= 180 and len(answer.encode("utf-8")) <= MAX_ANSWER_BYTES
    except UnicodeError:
        return False


def answer_for_review(answer: str) -> str:
    """Mask direct navigation-tool cues in either arm while preserving the original privately."""
    return NAVIGATION_TOOL_MENTION.sub("?", answer)


def prepare_review(
    diary: Sequence[dict[str, Any]],
    cases: Mapping[str, str],
    answers: Mapping[str, str],
    *, secret: bytes,
    lock: str,
) -> list[dict[str, str]]:
    if any(event.get("lock") != lock or "correct" in event for event in diary):
        raise ValueError("raw journal used another lock or carried a verdict before grading")
    completed = [event["trial"] for event in diary
                 if event.get("kind") == "terminal" and event.get("state") == "completed"]
    if (len(completed) != len(set(completed)) or set(completed) != answers.keys()
            or not answers.keys() <= cases.keys()):
        raise ValueError("reviews require exactly the preregistered completed trials")
    queue = []
    for trial, answer in answers.items():
        case = cases[trial]
        if case not in DIMENSIONS or not answer_in_bounds(answer):
            raise ValueError("answer lies outside the locked grading limits")
        projected = answer_for_review(answer)
        queue.append({"review": review_id(secret, lock, trial), "case": case, "answer": projected,
                      "answer_sha256": hashlib.sha256(projected.encode("utf-8")).hexdigest()})
    return sorted(queue, key=lambda row: row["review"])


def grade_journal(
    diary: Sequence[dict[str, Any]],
    cases: Mapping[str, str],
    answers: Mapping[str, str],
    grades: Sequence[dict[str, Any]],
    *, secret: bytes,
    lock: str,
) -> list[dict[str, Any]]:
    """Bind blinded verdicts after collection, leaving other terminal states unchanged."""
    queue = prepare_review(diary, cases, answers, secret=secret, lock=lock)
    expected_digests = {row["review"]: row["answer_sha256"] for row in queue}
    reviewed = {}
    for row in grades:
        if set(row) != {"review", "answer_sha256", "verdicts"} or type(row["review"]) is not str:
            raise ValueError("unexpected grading fields")
        if row["review"] in reviewed:
            raise ValueError("duplicate grading result")
        digest = expected_digests.get(row["review"])
        if digest is None or row["answer_sha256"] != digest:
            raise ValueError("grade does not match the reviewed answer bytes")
        reviewed[row["review"]] = row["verdicts"]
    consumed = set()
    scored = []
    for event in diary:
        if event.get("lock") != lock or "correct" in event:
            raise ValueError("raw journal used another lock or carried a verdict before grading")
        if event.get("kind") != "terminal" or event.get("state") != "completed":
            scored.append(dict(event))
            continue
        trial = event["trial"]
        identifier = review_id(secret, lock, trial)
        verdicts = reviewed.get(identifier)
        if (identifier in consumed or not isinstance(verdicts, list)
                or len(verdicts) != DIMENSIONS[cases[trial]]
                or any(not isinstance(value, str) or value not in VERDICTS for value in verdicts)):
            raise ValueError("missing, duplicate, or invalid blinded verdict")
        consumed.add(identifier)
        scored.append({**event, "correct": all(value == "pass" for value in verdicts)})
    if consumed != reviewed.keys():
        raise ValueError("grades contain an input that was not a completed trial")
    return scored
