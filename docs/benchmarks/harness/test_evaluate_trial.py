import hashlib
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

from bounded_agent_capture import run_bounded_task
from evaluate_trial import evaluate_trial
from paired_report import create_report, schedule

MARKER = "<<<TEST-AUDIT>>>"
LOCATOR = "fixture.rs:4"
TOOLS = frozenset({"atlas_search"})


def events(use_mcp, *, valid_audit=True, terminal=True, tool="atlas_search"):
    visits = {"folders": [], "files": [], "relations": []}
    audit = {"productive": visits, "wrong": visits, "backtracks": 0, "broad_reads": 0, "full_reads": 0}
    message = LOCATOR + ("\n" + MARKER + "\n" + json.dumps(audit) if valid_audit else "")
    if use_mcp:
        tool_call = {"type": "mcp_tool_call", "id": "1", "server": "projectatlas", "tool": tool,
                     "status": "completed", "result": {"content": [{"type": "text", "text": "synthetic sample"}]}}
    else:
        tool_call = {"type": "command_execution", "id": "1", "status": "completed", "exit_code": 0,
                     "aggregated_output": "synthetic sample"}
    return [
        {"type": "item.completed" if terminal else "item.started", "item": tool_call},
        {"type": "item.completed", "item": {"type": "agent_message", "id": "2", "text": message}},
        {"type": "turn.completed", "usage": {"input_tokens": 9, "output_tokens": 2}},
    ]


def encode(rows):
    return "\n".join(json.dumps(row) for row in rows) + "\n"


class Contract(unittest.TestCase):
    def run_capture(self, payload, output_limit=2 * 1024**2):
        with tempfile.TemporaryDirectory() as work:
            return run_bounded_task(
                [sys.executable, "-c", "import sys; sys.stdout.write(sys.argv[1])", payload],
                cwd=Path(work), env=os.environ.copy(), timeout_seconds=5, output_limit_bytes=output_limit,
            )

    def dry_terminal(self, rows, arm="plain", *, source_unchanged=True, output_limit=2 * 1024**2):
        capture = self.run_capture(encode(rows), output_limit)
        state, metrics, answer = evaluate_trial(
            capture, arm=arm, allowed_atlas_tools=TOOLS if arm == "atlas" else frozenset(),
            source_unchanged=source_unchanged, audit_marker=MARKER,
        )
        return state, metrics, answer, capture["wall_seconds"]

    def test_completed_pair_commits_observed_time_and_keeps_raw_material_private(self):
        preregistration = Path(__file__).with_name("v060-trial-schedule.json").read_bytes()
        lock = hashlib.sha256(preregistration).hexdigest()
        trials = schedule(json.loads(preregistration)["pairs"])
        journal = []
        for trial, _, _, _, arm in trials[:2]:
            state, metrics, answer, wall = self.dry_terminal(events(arm == "atlas"), arm)
            self.assertEqual(state, "completed")
            self.assertEqual(answer, LOCATOR)
            self.assertEqual(metrics["provider_usage"]["input_tokens"], 9)
            self.assertEqual(metrics["tools"]["mcp" if arm == "atlas" else "shell"]["succeeded"], 1)
            journal.append({"kind": "start", "lock": lock, "trial": trial})
            journal.append({"kind": "terminal", "lock": lock, "trial": trial,
                            "state": state, "wall_seconds": wall, "correct": answer == LOCATOR})
        report_bytes = create_report(preregistration, journal, lock, execution_closed=True)
        report = json.loads(report_bytes)
        self.assertEqual(report["trial_state_counts"], {"completed": 2, "not_started": 34})
        self.assertEqual(report["observed"]["completed_pair_verdict_counts"]["both_correct"], 1)
        self.assertEqual(report["observed"]["both_correct_plain_minus_atlas_seconds"]["count"], 1)
        for payload in (LOCATOR, MARKER, "synthetic sample"):
            self.assertNotIn(payload.encode(), report_bytes)

    def test_output_overflow_does_not_grade_a_successful_prefix(self):
        state, metrics, answer, _ = self.dry_terminal(events(False), output_limit=160)
        self.assertEqual((state, metrics, answer), ("output_limit", None, None))

    def test_unadmitted_tool_in_either_arm_blocks_grading(self):
        self.assertEqual(self.dry_terminal(events(True))[0], "isolation_failure")
        self.assertEqual(self.dry_terminal(events(True, tool="outside"), "atlas")[0], "isolation_failure")

    def test_treatment_non_use_preserves_the_answer_and_observed_zero(self):
        state, metrics, answer, _ = self.dry_terminal(events(False), "atlas")
        self.assertEqual((state, answer), ("completed", LOCATOR))
        self.assertEqual(metrics["tools"]["mcp"], {})
        self.assertEqual(metrics["tools"]["shell"]["succeeded"], 1)

    def test_treatment_failed_admitted_call_preserves_a_fallback_answer(self):
        rows = events(True)
        rows[0]["item"]["result"]["isError"] = True
        fallback = events(False)[0]
        fallback["item"]["id"] = "fallback"
        rows.insert(1, fallback)
        state, metrics, answer, _ = self.dry_terminal(rows, "atlas")
        self.assertEqual((state, answer), ("completed", LOCATOR))
        self.assertEqual(metrics["tools"]["mcp"]["failed"], 1)
        self.assertEqual(metrics["tools"]["shell"]["succeeded"], 1)

    def test_missing_audit_or_incomplete_tool_lifecycle_blocks_grading(self):
        self.assertEqual(self.dry_terminal(events(False, valid_audit=False))[0], "audit_failure")
        self.assertEqual(self.dry_terminal(events(False, terminal=False))[0], "audit_failure")

    def test_source_change_never_admits_answer(self):
        self.assertEqual(self.dry_terminal(events(False), source_unchanged=False)[0], "isolation_failure")

    def test_optional_provider_usage_is_preserved_as_unavailable(self):
        rows = events(False)
        del rows[-1]["usage"]
        state, metrics, answer, _ = self.dry_terminal(rows)
        self.assertEqual((state, answer), ("completed", LOCATOR))
        self.assertIsNone(metrics["provider_usage"])
        self.assertEqual(metrics["trace_issues"], {"provider_usage_unavailable": 1})


if __name__ == "__main__":
    unittest.main()
