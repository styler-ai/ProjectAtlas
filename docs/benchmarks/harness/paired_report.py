"""Private 0.6 journal and observed paired-time report preflight."""

from __future__ import annotations

import hashlib
import json
import math
import re
import statistics
from collections import Counter
from itertools import product
from typing import Any

ARMS = ("atlas", "plain")
CONDITIONS = ("cold", "warm")
CASES = ("cobol-migration", "ruby-load-path", "huge-vscode")
REPEATS = (1, 2, 3)
COMPLETION_STATES = frozenset({
    "completed", "invalid_setup", "failed_exit", "timed_out", "output_limit",
    "isolation_failure", "audit_failure",
})
MAX_REPORT_BYTES = 128 * 1024


def schedule(rows: list[dict[str, Any]]) -> list[tuple[str, str, str, str, str]]:
    expected = set(product(REPEATS, CASES, CONDITIONS))
    seen = set()
    trials = []
    for row in rows:
        key = (row["repeat"], row["case"], row["condition"])
        order = tuple(row["armOrder"])
        if type(key[0]) is not int or key not in expected or key in seen or sorted(order) != list(ARMS):
            raise ValueError("unregistered or duplicate pair or invalid arm order")
        seen.add(key)
        name = f"{key[0]}/{key[1]}/{key[2]}"
        trials.extend((f"{name}/{arm}", name, key[1], key[2], arm) for arm in order)
    if seen != expected:
        raise ValueError("incomplete preregistered case and condition schedule")
    return trials


def public_terminal(event: dict[str, Any]) -> dict[str, Any]:
    state = event["state"]
    correct = event.get("correct")
    elapsed = event.get("wall_seconds")
    if set(event) - {"kind", "lock", "trial", "state", "correct", "wall_seconds"}:
        raise ValueError("unknown terminal summary fields")
    if state not in COMPLETION_STATES:
        raise ValueError("unknown trial outcome")
    if elapsed is not None and (
        type(elapsed) not in (int, float) or not math.isfinite(elapsed) or elapsed < 0
    ):
        raise ValueError("wall seconds must be a finite nonnegative number")
    if state == "completed":
        if type(correct) is not bool or elapsed is None:
            raise ValueError("completed trial needs a boolean verdict and wall-time observation")
    elif correct is not None:
        raise ValueError("an invalid or incomplete trial cannot carry an answer verdict")
    return {"state": state, "correct": correct, "wall_seconds": elapsed}


def replay(
    trials: list[tuple[str, str, str, str, str]], events: list[dict[str, Any]], lock: str,
    *, execution_closed: bool,
) -> tuple[dict[str, dict[str, Any]], bool]:
    if not re.fullmatch(r"[a-f0-9]{64}", lock):
        raise ValueError("invalid preregistration digest")
    outcomes = {}
    next_trial = 0
    active = None
    stopped = False
    for event in events:
        if stopped or event.get("lock") != lock:
            raise ValueError("journal advanced after stop or used a different lock")
        kind = event.get("kind")
        if kind == "start" and set(event) == {"kind", "lock", "trial"}:
            if active is not None or next_trial >= len(trials) or trials[next_trial][0] != event["trial"]:
                raise ValueError("unexpected, duplicate or out-of-order trial start")
            active = event["trial"]
        elif kind == "terminal" and active is not None and event.get("trial") == active:
            outcomes[active] = public_terminal(event)
            next_trial += 1
            active = None
        elif kind == "stop" and set(event) == {"kind", "lock"}:
            if not execution_closed:
                raise ValueError("the stop checkpoint requires observed process termination")
            stopped = True
        else:
            raise ValueError("invalid journal transition or event")
    if active is not None:
        closed = execution_closed or stopped
        outcomes[active] = {
            "state": "interrupted" if closed else "in_progress", "correct": None, "wall_seconds": None
        }
    for trial, *_ in trials:
        outcomes.setdefault(trial, {"state": "not_started", "correct": None, "wall_seconds": None})
    return outcomes, stopped


def distribution(values: list[float]) -> dict[str, Any]:
    return {
        "count": len(values),
        "values": values,
        "median": statistics.median(values) if values else None,
        "maximum": max(values) if values else None,
    }


def summarize(pairs: list[dict[str, Any]]) -> dict[str, Any]:
    outcome_counts = dict.fromkeys(("both_correct", "atlas_only", "plain_only", "neither_correct"), 0)
    by_verdict = {(True, True): "both_correct", (True, False): "atlas_only",
                  (False, True): "plain_only", (False, False): "neither_correct"}
    completed_pairs = 0
    incomplete = {"one_completed": 0, "neither_completed": 0}
    deltas = []
    relative = []
    for pair in pairs:
        atlas, plain = (pair["outcomes"][arm] for arm in ARMS)
        atlas_completed = atlas["state"] == "completed"
        plain_completed = plain["state"] == "completed"
        if not (atlas_completed and plain_completed):
            incomplete["one_completed" if atlas_completed or plain_completed else "neither_completed"] += 1
            continue
        completed_pairs += 1
        verdict = by_verdict[(atlas["correct"], plain["correct"])]
        outcome_counts[verdict] += 1
        if verdict == "both_correct":
            plain_seconds = plain["wall_seconds"]
            delta = plain_seconds - atlas["wall_seconds"]
            deltas.append(round(delta, 6))
            if plain_seconds > 0:
                relative.append(round(delta / plain_seconds, 6))
    return {
        "scheduled_pairs": len(pairs),
        "both_completed": completed_pairs,
        "non_verdict_pair_counts": incomplete,
        "completed_pair_verdict_counts": outcome_counts,
        "both_correct_plain_minus_atlas_seconds": distribution(deltas),
        "both_correct_relative_plain_minus_atlas": distribution(relative),
    }


def create_report(
    locked_schedule: bytes, journal: list[dict[str, Any]], lock: str, *, execution_closed: bool
) -> bytes:
    if hashlib.sha256(locked_schedule).hexdigest() != lock:
        raise ValueError("schedule bytes changed after the lock was established")
    if type(execution_closed) is not bool:
        raise ValueError("execution state must be observed explicitly")
    rows = json.loads(locked_schedule)["pairs"]
    trials = schedule(rows)
    outcomes, stopped = replay(trials, journal, lock, execution_closed=execution_closed)
    pairs = {}
    for trial, pair, case, condition, arm in trials:
        item = pairs.setdefault(pair, {"id": pair, "case": case, "condition": condition, "outcomes": {}})
        item["outcomes"][arm] = outcomes[trial]
    all_pairs = list(pairs.values())
    report = {
        "lock": lock, "execution_closed": execution_closed or stopped, "scheduled_trials": len(trials),
        "trial_state_counts": dict(sorted(Counter(row["state"] for row in outcomes.values()).items())),
        "observed": summarize(all_pairs),
        "by_case_and_condition": [
            {"case": case, "condition": condition, **summarize([
                pair for pair in all_pairs if (pair["case"], pair["condition"]) == (case, condition)
            ])} for case, condition in product(CASES, CONDITIONS)
        ],
        "pairs": all_pairs,
    }
    encoded = (json.dumps(report, sort_keys=True, indent=2, allow_nan=False) + "\n").encode()
    if len(encoded) > MAX_REPORT_BYTES:
        raise ValueError("observed report exceeds the frozen publication bound")
    return encoded
