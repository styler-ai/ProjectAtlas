from dataclasses import replace
import hashlib
import json
from pathlib import Path
import os
import sys
import tempfile
import unittest

from fixture_digest import fixture_digest
from test_evaluate_trial import encode, events, LOCATOR, MARKER
from v060_trial_attempt import TrialInput, run_trial_attempt
from v060_trial_command import AtlasTreatment


class TrialAttempt(unittest.TestCase):
    def setUp(self):
        self.storage = tempfile.TemporaryDirectory()
        self.addCleanup(self.storage.cleanup)
        self.root = Path(self.storage.name)
        self.fixture = self.root / 'fixture'
        self.fixture.mkdir()
        (self.fixture / 'probe.rs').write_text('fn witness() {}\n')
        self.digest = fixture_digest(self.fixture)
        self.trial = TrialInput('plain', 'cold', 'probe.rs', self.digest, 5, 5, MARKER)

    def run_child(self, statement, *args, trial=None, treatment=None, trace_directory=None):
        return run_trial_attempt(self.fixture, trial or self.trial, [sys.executable, '-c', statement, *args],
                                 treatment=treatment, environment=os.environ.copy(),
                                 trace_directory=trace_directory)

    def test_completed_attempt_keeps_raw_answer_out_of_observation(self):
        observation, answer = self.run_child('import sys; sys.stdout.write(sys.argv[1])', encode(events(False)))
        self.assertEqual(observation['state'], 'completed')
        self.assertEqual(observation['source_integrity'], 'unchanged')
        self.assertEqual(observation['trace']['tools']['shell']['succeeded'], 1)
        self.assertEqual(answer, LOCATOR)
        encoded = json.dumps(observation)
        for private in (LOCATOR, MARKER, 'synthetic sample', str(self.root)):
            self.assertNotIn(private, encoded)

    def test_private_trace_is_sealed_for_later_adjudication(self):
        evidence = self.root / "receipt"
        evidence.mkdir(mode=0o700)
        payload = encode(events(False))
        observation, answer = self.run_child(
            "import sys; sys.stdout.write(sys.argv[1]); sys.stderr.write('private diagnostic')",
            payload, trace_directory=evidence,
        )
        self.assertEqual((observation["state"], answer), ("completed", LOCATOR))
        for name, file, expected in (("stdout", "stdout.jsonl", payload),
                                     ("stderr", "stderr.txt", "private diagnostic")):
            path = evidence / file
            self.assertEqual(path.read_bytes(), expected.encode())
            self.assertEqual(path.stat().st_mode & 0o777, 0o600)
            self.assertEqual(observation["private_trace_sha256"][name], hashlib.sha256(expected.encode()).hexdigest())
        self.assertNotIn("private diagnostic", json.dumps(observation))
        with self.assertRaisesRegex(ValueError, "fresh private directory"):
            self.run_child("raise AssertionError()", trace_directory=evidence)

    def test_wide_access_and_source_overlap_are_refused_before_launch(self):
        readable = self.root / "readable"
        readable.mkdir(mode=0o755)
        inside_source = self.fixture / "evidence"
        inside_source.mkdir(mode=0o700)
        redirected = self.root / "link"
        redirected.symlink_to(inside_source)
        for evidence in (readable, inside_source, redirected):
            with self.subTest(evidence=evidence), self.assertRaisesRegex(ValueError, "fresh private directory"):
                self.run_child("raise AssertionError()", trace_directory=evidence)

    def test_private_trace_retains_overflow_without_grading_its_prefix(self):
        evidence = self.root / "receipt"
        evidence.mkdir(mode=0o700)
        observation, answer = self.run_child(
            "import sys; sys.stdout.write('x' * (3 * 1024**2))", trace_directory=evidence,
        )
        self.assertEqual((observation["state"], answer), ("output_limit", None))
        self.assertEqual((evidence / "stdout.jsonl").stat().st_size + (evidence / "stderr.txt").stat().st_size,
                         2 * 1024**2)

    def test_setup_digest_mismatch_prevents_child_launch(self):
        used = self.root / 'child-launched'
        observation, answer = self.run_child('import sys; from pathlib import Path; Path(sys.argv[1]).touch()',
                                             str(used), trial=replace(self.trial, source_sha256='0' * 64))
        self.assertEqual(observation['state'], 'invalid_setup')
        self.assertEqual(observation['setup']['state'], 'fixture_mismatch')
        self.assertIsNone(answer)
        self.assertFalse(used.exists())

    def test_timeout_keeps_separate_source_integrity_failure(self):
        observation, answer = self.run_child(
            "from pathlib import Path; import time; Path('probe.rs').write_text('changed'); time.sleep(2)",
            trial=replace(self.trial, task_timeout_seconds=0.3))
        self.assertEqual(observation['state'], 'timed_out')
        self.assertEqual(observation['source_integrity'], 'source_changed')
        self.assertIsNone(answer)

    def test_oversized_answer_keeps_failure_out_of_review(self):
        rows = events(False)
        text = rows[1]['item']['text']
        rows[1]['item']['text'] = text.replace(LOCATOR, 'word ' * 181)
        observation, answer = self.run_child('import sys; sys.stdout.write(sys.argv[1])', encode(rows))
        self.assertEqual(observation['state'], 'audit_failure')
        self.assertIsNone(answer)

    def test_malformed_unicode_is_retained_as_audit_failure(self):
        rows = events(False)
        rows[1]['item']['text'] = rows[1]['item']['text'].replace(LOCATOR, '\ud800')
        observation, answer = self.run_child('import sys; sys.stdout.write(sys.argv[1])', encode(rows))
        self.assertEqual(observation['state'], 'audit_failure')
        self.assertIsNone(answer)

    def test_stale_fixture_and_missing_child_are_retained_as_setup_failures(self):
        observation, answer = run_trial_attempt(self.fixture, self.trial, [str(self.root / 'missing')],
                                                 treatment=None, environment=os.environ.copy())
        self.assertEqual(observation['state'], 'invalid_setup')
        self.assertEqual(observation['launch_error_type'], 'FileNotFoundError')
        self.assertIsNone(answer)
        (self.fixture / '.projectatlas').mkdir()
        observation, answer = self.run_child('raise AssertionError("must not run")')
        self.assertEqual(observation['state'], 'invalid_setup')
        self.assertEqual(observation['setup']['state'], 'setup_rejected')
        self.assertNotIn(str(self.root), json.dumps(observation))
        self.assertIsNone(answer)

    def test_treatment_links_installed_setup_and_admitted_mcp_observation(self):
        runtime = self.root / 'fixture-runtime'
        runtime.write_text(f'''#!{sys.executable}
import json
from pathlib import Path
import sys
assert sys.argv[1:] == ["--require-version", "0.6.0-rc1", "--format", "json", "init"]
root = Path.cwd()
db = root / ".projectatlas" / "projectatlas.db"
db.parent.mkdir()
db.touch()
print(json.dumps({{"ok": True, "root": str(root), "db": {{"path": str(db), "status": "created"}},
                  "scan": {{"status": "verified", "requested": True, "force_rescan": False,
                            "report": {{"overview": {{"files": 1}}}}}}}}))
''')
        runtime.chmod(0o700)
        treatment = AtlasTreatment(runtime, '0.6.0-rc1', self.root, ('atlas_search',))
        observation, answer = self.run_child('import sys; sys.stdout.write(sys.argv[1])', encode(events(True)),
                                             trial=replace(self.trial, arm='atlas'), treatment=treatment)
        self.assertEqual(observation['state'], 'completed')
        self.assertEqual(observation['source_integrity'], 'unchanged')
        self.assertEqual(observation['trace']['tools']['mcp']['succeeded'], 1)
        self.assertEqual(answer, LOCATOR)


if __name__ == '__main__':
    unittest.main()
