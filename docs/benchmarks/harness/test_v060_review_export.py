import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from blind_trial_grading import DIMENSIONS, prepare_review
from paired_report import MAX_REPORT_BYTES
from test_evaluate_trial import encode, events
from v060_review_export import export_observed, load_recorded_run
from v060_schedule_run import run_schedule
from v060_trial_lock import FILE_ROLES, encode_lock


class ReviewExport(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.paths = {}
        for role in FILE_ROLES:
            path = self.root / role
            path.write_text(f"synthetic content for {role}\n")
            self.paths[role] = path
        self.paths["rubric"].write_text(json.dumps({"cases": {
            case: {"findings": [{"evidence": [{"path": "witness.ts"}]}]} for case in DIMENSIONS
        }}))
        skill = self.root / "atlas-skill"
        skill.mkdir()
        (skill / "SKILL.md").write_text("mock skill\n")
        self.paths["atlas_skill"] = skill
        schedule = json.loads(Path(__file__).with_name("v060-trial-schedule.json").read_text())["pairs"]
        self.host = {"source_commit": "a" * 40, "model": "gpt-6.2-sol", "effort": "medium"}
        self.lock_bytes = encode_lock(schedule, self.paths, **self.host)
        self.lock = hashlib.sha256(self.lock_bytes).hexdigest()
        self.secret = b"private" + b"H" * 32

    def run_with(self, function):
        return run_schedule(self.root, self.lock_bytes, self.lock, self.paths, function, **self.host)

    def dense_attempt(self, _case, _condition, arm, _root):
        channel = "mcp" if arm == "atlas" else "shell"
        duration = 0.123456789 if arm == "atlas" else 0.987654321
        counts = {"initiated": 3, "succeeded": 2, "failed": 1,
                  "observed_output_records": 3, "observed_output_bytes": 506839}
        counters = {field: 107822 for field in ("input_tokens", "output_tokens", "cached_input_tokens",
                                               "cache_write_input_tokens", "reasoning_output_tokens")}
        observation = {"state": "completed", "wall_seconds": duration, "attempt_text": "do not publish",
                       "source_integrity": "unchanged", "materialization_seconds": 1.234567890,
                       "end_to_end_seconds": 12.345678901 + duration,
                       "setup": {"phases": [{"wall_seconds": 2.826325}]},
                       "trace": {"scope": "complete captured tool lifecycles",
                                 "tools": {"mcp": {}, "shell": {}, channel: counts}, "provider_usage": counters},
                       "output_size": {"stderr": 0}}
        directory = _root / "private-trace"
        directory.mkdir()
        terminal = events(arm == "atlas")
        items = [dict(terminal[0], item=dict(terminal[0]["item"], id=str(i))) for i in range(3)]
        payload = encode(items + terminal[1:]).encode()
        (directory / "stdout.jsonl").write_bytes(payload)
        observation["output_size"]["stdout"] = len(payload)
        observation["private_trace_sha256"] = {"stdout": hashlib.sha256(payload).hexdigest()}
        answer = "Private bounded answer."
        if arm == "atlas":
            answer += " ProjectAtlas found a source path."
        return observation, answer

    def grades(self, record):
        queue = prepare_review(record.journal, record.cases, record.answers, secret=self.secret, lock=record.lock)
        return [{"review": item["review"], "answer_sha256": item["answer_sha256"],
                 "verdicts": ["pass"] * DIMENSIONS[item["case"]]} for item in queue]

    def reviews(self, record):
        for ordinal, trial in enumerate(record.answers, 1):
            attempt = record.root / f"attempt-{ordinal:02}"
            review = {"lock": record.lock, "trial": trial,
                      "stdout_sha256": record.observations[trial]["private_trace_sha256"]["stdout"],
                      "actions": [{"item": str(i), "verified_files": ["witness.ts", "irrelevant.ts"],
                                   "unknown_file_scope": False} for i in range(3)]}
            (attempt / "file-review.json").write_text(json.dumps(review))

    def test_review_is_bound_to_attempt_trace_and_locked_rubric(self):
        root = self.run_with(self.dense_attempt)
        record = load_recorded_run(root, self.lock, execution_closed=True)
        grades = self.grades(record)
        def export():
            return export_observed(record, grades, review_key=self.secret, rubric=self.paths["rubric"])
        with self.assertRaises(FileNotFoundError):
            export()
        self.reviews(record)
        attempt = root / "attempt-01"
        review = attempt / "file-review.json"
        original = review.read_bytes()
        review.write_bytes((root / "attempt-02" / review.name).read_bytes())
        with self.assertRaisesRegex(ValueError, "different attempt"):
            export()
        review.write_bytes(original)
        trace = attempt / "private-trace" / "stdout.jsonl"
        trace.write_bytes(trace.read_bytes() + b" ")
        with self.assertRaisesRegex(ValueError, "different attempt"):
            export()
        self.paths["rubric"].write_text("{}")
        with self.assertRaisesRegex(ValueError, "terminal receipt"):
            export()

    def test_full_dense_result_is_bounded_and_contains_only_public_measurements(self):
        root = self.run_with(self.dense_attempt)
        record = load_recorded_run(root, self.lock, execution_closed=True)
        grades = self.grades(record)
        self.reviews(record)
        result = export_observed(record, grades, review_key=self.secret, rubric=self.paths["rubric"])
        self.assertNotIn(b"irrelevant.ts", result)
        self.assertNotIn("file_work", next(iter(record.observations.values())))
        self.assertLessEqual(len(result), MAX_REPORT_BYTES)
        public = json.loads(result)
        self.assertEqual(public["trial_state_counts"], {"completed": 36})
        self.assertEqual(public["review_projection"], {
            "completed_answers": 36,
            "answers_with_masked_tool_mentions": {"atlas": 18, "plain": 0},
        })
        self.assertEqual(public["observed"]["completed_pair_verdict_counts"]["both_correct"], 18)
        deltas = public["observed_measurements"]["plain_minus_atlas"]
        self.assertEqual(deltas["wrong_file_visits_classified"]["count"], 18)
        self.assertEqual(deltas["tool_output_bytes"]["values"], [0] * 18)
        for hidden in [str(root), "Private bounded answer", "do not publish", *(g["review"] for g in grades)]:
            self.assertNotIn(hidden.encode(), result)

    def test_changed_observation_or_answer_cannot_be_substituted(self):
        root = self.run_with(self.dense_attempt)
        attempt = root / "attempt-01"
        observation = attempt / "observation.json"
        before = observation.read_bytes()
        observation.write_bytes(before.replace(b"do not publish", b"public ledger!"))
        with self.assertRaisesRegex(ValueError, "terminal receipt"):
            load_recorded_run(root, self.lock, execution_closed=True)
        observation.write_bytes(before)
        (attempt / "answer.json").write_text('"Changed bounded answer."\n')
        with self.assertRaisesRegex(ValueError, "terminal receipt"):
            load_recorded_run(root, self.lock, execution_closed=True)

    def test_a_receipt_from_another_attempt_cannot_be_swapped(self):
        root = self.run_with(lambda *_: ({"state": "timed_out", "wall_seconds": 0.1}, None))
        receipt = root / "attempt-01" / "receipt.json"
        receipt.write_bytes((root / "attempt-02" / "receipt.json").read_bytes())
        with self.assertRaisesRegex(ValueError, "different attempt"):
            load_recorded_run(root, self.lock, execution_closed=True)

    def test_live_and_interrupted_execution_have_distinct_status(self):
        def stop(*args):
            (args[3] / "answer.json").write_text('"uncommitted draft"\n')
            raise RuntimeError("observed failure before terminal publication")

        with self.assertRaises(RuntimeError):
            self.run_with(stop)
        root = self.root / self.lock
        live = load_recorded_run(root, self.lock, execution_closed=False)
        with self.assertRaisesRegex(ValueError, "verified end"):
            export_observed(live, [], review_key=self.secret)
        stopped = load_recorded_run(root, self.lock, execution_closed=True)
        result = export_observed(stopped, [], review_key=self.secret)
        self.assertEqual(json.loads(result)["trial_state_counts"], {"interrupted": 1, "not_started": 35})
        self.assertNotIn(b"uncommitted draft", result)

    def test_failure_after_run_initialization_keeps_all_trials_as_never_started(self):
        with patch("v060_schedule_run.append_checkpoint", side_effect=RuntimeError("before first observed start")):
            with self.assertRaises(RuntimeError):
                self.run_with(self.dense_attempt)
        record = load_recorded_run(self.root / self.lock, self.lock, execution_closed=True)
        result = export_observed(record, [], review_key=self.secret)
        self.assertEqual(json.loads(result)["trial_state_counts"], {"not_started": 36})


if __name__ == "__main__":
    unittest.main()
