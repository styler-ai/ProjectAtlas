import hashlib
import json
import unittest
from pathlib import PurePosixPath

from file_work_review import summarize_file_work


def stream(*items):
    rows = [
        {"type": "item.completed", "item": {"type": "command_execution", "id": item,
                                                "exit_code": 0, "aggregated_output": "private bytes"}}
        for item in items
    ]
    rows.append({"type": "turn.completed", "usage": {"input_tokens": 9, "output_tokens": 2}})
    return "\n".join(json.dumps(row) for row in rows).encode()


def review(item, paths=(), unknown=False):
    return {"item": item, "verified_files": list(paths), "unknown_file_scope": unknown}


def summarize(payload, rows, digest=None, state="completed", stderr_length=0):
    observation = {"state": state, "output_size": {"stdout": len(payload), "stderr": stderr_length},
                   "private_trace_sha256": {"stdout": digest or hashlib.sha256(payload).hexdigest()}}
    return summarize_file_work(payload, observation, rows, allowed_atlas_tools=frozenset(),
                               relevant_paths=frozenset({"src/expected.rs"}))


class FileWorkReview(unittest.TestCase):
    def test_scoped_visits_count_while_opaque_actions_remain_visible(self):
        metrics = summarize(stream("a", "b", "c"), [
            review("a", ["src/expected.rs", "src/unrelated.rs"]),
            review("b", ["src/unrelated.rs"], unknown=True),
            review("c", unknown=True),
        ])
        self.assertEqual(metrics, {"tool_actions_reviewed": 3, "tool_actions_with_unknown_file_scope": 2,
                                   "file_visits_classified": 3, "wrong_file_visits_classified": 2})

    def test_complete_zero_is_distinguishable_from_opaque_zero(self):
        measured = summarize(stream(), [])
        unknown = summarize(stream("a"), [review("a", unknown=True)])
        self.assertEqual(measured["tool_actions_with_unknown_file_scope"], 0)
        self.assertEqual(unknown["tool_actions_with_unknown_file_scope"], 1)

    def test_changed_trace_or_incomplete_review_are_refused(self):
        payload = stream("a", "b")
        with self.assertRaisesRegex(ValueError, "private receipt"):
            summarize(payload, [], digest="0" * 64)
        with self.assertRaisesRegex(ValueError, "omitted"):
            summarize(payload, [review("a")])
        for rows in ([review("a"), review("a")], [review("a"), review("external")]):
            with self.assertRaisesRegex(ValueError, "exactly once"):
                summarize(payload, rows)

    def test_valid_jsonl_prefix_from_a_capped_attempt_cannot_be_reviewed(self):
        with self.assertRaisesRegex(ValueError, "completed uncapped capture"):
            summarize(stream("a"), [review("a")], state="output_limit")
        with self.assertRaisesRegex(ValueError, "private receipt"):
            summarize(stream("a"), [review("a")], stderr_length=2 * 1024**2)

    def test_deduplicates_by_requiring_canonical_paths(self):
        absolute = PurePosixPath("/", "fixture", "file").as_posix()
        for path in ("./foo", absolute, "src/../other", "src//other", "src\\other", ""):
            with self.subTest(path=path), self.assertRaisesRegex(ValueError, "repository-relative"):
                summarize(stream("a"), [review("a", [path])])
        with self.assertRaisesRegex(ValueError, "counted once"):
            summarize(stream("a"), [review("a", ["src/file", "src/file"])])


if __name__ == "__main__":
    unittest.main()
