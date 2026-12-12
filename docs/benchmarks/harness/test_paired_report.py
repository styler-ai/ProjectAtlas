from pathlib import Path
import hashlib
import json

from paired_report import create_report, schedule

root = Path(__file__).parent
proposed = (root / "v060-trial-schedule.json").read_bytes()
rows = json.loads(proposed)["pairs"]
lock = hashlib.sha256(proposed).hexdigest()
trials = schedule(rows)
assert len(trials) == 36 and len({trial[1] for trial in trials}) == 18

# Outcomes in launch order. Cover positive and negative differences, an
# unavailable relative denominator, wrong answers, invalid setup and timeout.
by_pair = [
    dict(atlas=("completed", True, 1.0), plain=("completed", True, 2.0)),
    dict(atlas=("completed", True, 4.0), plain=("completed", True, 1.0)),
    dict(atlas=("completed", False, 2.4), plain=("completed", True, 4.0)),
    dict(atlas=("completed", True, 3.0), plain=("invalid_setup", None, None)),
    dict(atlas=("timed_out", None, 4.0), plain=("output_limit", None, 2.0)),
    dict(atlas=("completed", True, 2.0), plain=("completed", True, 0.0)),
    dict(atlas=("completed", False, 2.0), plain=("completed", False, 1.0)),
]
events = []
for number, (trial, *_, arm) in enumerate(trials[:len(by_pair)*2]):
    state, correct, wall_seconds = by_pair[number//2][arm]
    events.extend([
        {"kind": "start", "lock": lock, "trial": trial},
        {"kind": "terminal", "lock": lock, "trial": trial, "state": state,
         "correct": correct, "wall_seconds": wall_seconds},
    ])
active = {"kind": "start", "lock": lock, "trial": trials[len(events)//2][0]}
live = json.loads(create_report(proposed, [*events, active], lock, execution_closed=False))
closed = json.loads(create_report(proposed, [*events, active], lock, execution_closed=True))
assert live["trial_state_counts"]["in_progress"] == 1
assert closed["trial_state_counts"]["interrupted"] == 1
assert closed["trial_state_counts"]["not_started"] == 21
assert closed["observed"]["completed_pair_verdict_counts"] == {
    "both_correct": 3, "atlas_only": 0, "plain_only": 1, "neither_correct": 1,
}
assert closed["observed"]["non_verdict_pair_counts"] == {"one_completed": 1, "neither_completed": 12}
assert closed["observed"]["both_completed"] == 5
assert closed["observed"]["scheduled_pairs"] == 18
invalid_plain = closed["pairs"][3]["outcomes"]
assert invalid_plain["atlas"]["correct"] is True and invalid_plain["plain"]["state"] == "invalid_setup"
assert live["observed"] == closed["observed"]
assert closed["observed"]["both_correct_plain_minus_atlas_seconds"] == {
    "count": 3, "values": [1.0, -3.0, -2.0], "median": -2.0, "maximum": 1.0,
}
assert closed["observed"]["both_correct_relative_plain_minus_atlas"] == {
    "count": 2, "values": [0.5, -3.0], "median": -1.25, "maximum": 0.5,
}
assert len(closed["by_case_and_condition"]) == 6
assert all(group["scheduled_pairs"] == 3 for group in closed["by_case_and_condition"])
stopped = json.loads(create_report(proposed, [*events, active, {"kind": "stop", "lock": lock}],
                                   lock, execution_closed=True))
assert stopped["execution_closed"] and stopped["trial_state_counts"]["interrupted"] == 1

invalid_events = [
    [events[1]],
    [events[0], events[0]],
    [events[0], {**events[1], "wall_seconds": float("nan")}],
    [events[0], {**events[1], "raw_stdout": "/private/model/output"}],
    [events[0], {**events[1], "lock": "0"*64}],
    [events[0], {**events[1], "state": "audit_failure", "correct": True}],
    [events[0], {**events[1], "trial": trials[1][0]}],
    [events[2]],
    [{"kind": "stop", "lock": lock}, events[0]],
]
for invalid in invalid_events:
    try:
        create_report(proposed, invalid, lock, execution_closed=True)
    except ValueError:
        pass
    else:
        raise AssertionError(invalid)
try:
    schedule([rows[0], *rows])
except ValueError:
    pass
else:
    raise AssertionError("duplicate pair admitted")
try:
    create_report(proposed, [*events, active, {"kind": "stop", "lock": lock}], lock, execution_closed=False)
except ValueError:
    pass
else:
    raise AssertionError("stop accepted before authoritative termination")

for changed_payload, invalid_closure in ((proposed + b" ", True), (proposed, "false")):
    try:
        create_report(changed_payload, events, lock, execution_closed=invalid_closure)
    except ValueError:
        pass
    else:
        raise AssertionError("unverified schedule bytes or execution state admitted")

(root / "synthetic-paired-report.json").write_bytes(
    create_report(proposed, [*events, active], lock, execution_closed=True)
)
print(json.dumps({
    "model_trials": 0, "scheduled_trials": len(trials), "rejected_journals": len(invalid_events),
    "live_and_interrupted_distinguished": True, "changed_lock_bytes_rejected": True, "outcome_counts": closed["observed"]["completed_pair_verdict_counts"],
    "non_verdict_pair_counts": closed["observed"]["non_verdict_pair_counts"],
    "scope": "synthetic outcomes for preregistration design",
}, indent=2))
