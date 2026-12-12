import hashlib
import json
from pathlib import Path
import tempfile
import unittest

from blind_trial_grading import grade_journal, prepare_review
from paired_report import create_report, schedule
from v060_schedule_run import run_schedule
from v060_trial_lock import FILE_ROLES, SKILL_ROLE, encode_lock


class ScheduleRun(unittest.TestCase):
    def setUp(self):
        self.storage = tempfile.TemporaryDirectory()
        self.addCleanup(self.storage.cleanup)
        self.root = Path(self.storage.name)
        self.inputs = {role: self.root / role for role in (*FILE_ROLES, SKILL_ROLE)}
        for role in FILE_ROLES:
            self.inputs[role].write_text(f'synthetic {role}')
        self.inputs[SKILL_ROLE].mkdir()
        (self.inputs[SKILL_ROLE] / 'SKILL.md').touch()
        pairs = json.loads(Path(__file__).with_name("v060-trial-schedule.json").read_bytes())['pairs']
        self.host = {'source_commit': 'c' * 40, 'model': 'gpt-6.2-sol', 'effort': 'medium'}
        self.lock = encode_lock(pairs, self.inputs, **self.host)
        self.digest = hashlib.sha256(self.lock).hexdigest()
        self.trials = schedule(pairs)
        self.cases = {trial[0]: trial[2] for trial in self.trials}

    def run_with(self, driver):
        return run_schedule(self.root, self.lock, self.digest, self.inputs, driver, **self.host)

    def read_journal(self, root):
        return [json.loads(line) for line in (root / 'journal.jsonl').read_text().splitlines()]

    def test_complete_ordered_schedule_retains_every_outcome_and_keeps_answers_private(self):
        executed = []
        conditions = {'completed': {1, 2, 6}, 'timed_out': {3, 5}, 'invalid_setup': {4}}

        def driver(case, condition, arm, root):
            ordinal = len(executed) + 1
            executed.append((case, condition, arm))
            state = next((name for name, members in conditions.items() if ordinal in members), 'failed_exit')
            observation = {'state': state, 'wall_seconds': 0.1,
                           'source_integrity': 'source_changed' if ordinal == 3 else 'unchanged'}
            return observation, 'Private answer.' if state == 'completed' else None

        root = self.run_with(driver)
        self.assertEqual(executed, [tuple(row[2:]) for row in self.trials])
        diary = self.read_journal(root)
        self.assertEqual(len(diary), 72)
        observation = json.loads((root / 'attempt-03' / 'observation.json').read_text())
        self.assertEqual(observation['source_integrity'], 'source_changed')
        self.assertFalse((root / 'attempt-03' / 'answer.json').exists())
        raw_answers = {self.trials[index - 1][0]: json.loads((root / f'attempt-{index:02}' / 'answer.json').read_text())
                       for index in conditions['completed']}
        self.assertNotIn('Private answer', (root / 'journal.jsonl').read_text())
        secret = b's' * 32
        queue = prepare_review(diary, self.cases, raw_answers, secret=secret, lock=self.digest)
        grades = [{'review': item['review'], 'answer_sha256': item['answer_sha256'],
                   'verdicts': ['pass'] * (4 if item['case'] == 'cobol-migration' else 3)} for item in queue]
        scored = grade_journal(diary, self.cases, raw_answers, grades, secret=secret, lock=self.digest)
        result = create_report(self.lock, scored, self.digest, execution_closed=True)
        self.assertNotIn(b'Private answer', result)
        totals = json.loads(result)['trial_state_counts']
        self.assertEqual(totals, {'completed': 3, 'timed_out': 2, 'invalid_setup': 1, 'failed_exit': 30})

    def test_partial_run_retains_start_and_cannot_reexecute_same_claim(self):
        def aborted(*_):
            raise RuntimeError('deterministic operator interruption')

        with self.assertRaisesRegex(RuntimeError, 'operator interruption'):
            self.run_with(aborted)
        root = self.root / self.digest
        diary = self.read_journal(root)
        self.assertEqual(len(diary), 1)
        report = json.loads(create_report(self.lock, diary, self.digest, execution_closed=True))
        self.assertEqual(report['trial_state_counts'], {'interrupted': 1, 'not_started': 35})
        with self.assertRaises(FileExistsError):
            self.run_with(aborted)

    def test_drift_between_attempts_stops_before_launching_the_next(self):
        calls = []

        def mutate(*_):
            calls.append(True)
            self.inputs['tool_catalog'].write_text('changed')
            return {'state': 'failed_exit', 'wall_seconds': 0.1}, None

        with self.assertRaisesRegex(ValueError, 'input bytes changed'):
            self.run_with(mutate)
        root = self.root / self.digest
        self.assertEqual(len(calls), 1)
        self.assertEqual([row['kind'] for row in self.read_journal(root)], ['start', 'terminal'])

    def test_malformed_wall_time_cannot_enter_the_journal(self):
        for index, value in enumerate((None, -1.0, 'private path', float('nan'), True)):
            def invalid(*_):
                return {'state': 'completed', 'wall_seconds': value}, 'Private answer.'

            parent = self.root / f'wall-time-{index}'
            parent.mkdir()
            with self.assertRaisesRegex(ValueError, 'finite nonnegative observation'):
                run_schedule(parent, self.lock, self.digest, self.inputs, invalid, **self.host)
            root = parent / self.digest
            self.assertEqual([row['kind'] for row in self.read_journal(root)], ['start'])
            self.assertNotIn('private path', (root / 'journal.jsonl').read_text())
            self.assertFalse(tuple(root.glob('*/answer.json')))

    def test_large_observation_cannot_enter_review_as_completed(self):
        def excessive(*_):
            return {'state': 'completed', 'wall_seconds': 0.1, 'unexpected_payload': 'x' * 33000}, 'Private answer.'

        root = self.run_with(excessive)
        diary = self.read_journal(root)
        self.assertTrue(all(x['state'] == 'audit_failure' for x in diary if x['kind'] == 'terminal'))
        self.assertFalse(tuple(root.glob('*/answer.json')))
        self.assertTrue(all(f.stat().st_size < 200 for f in root.glob('*/observation.json')))


if __name__ == '__main__':
    unittest.main()
