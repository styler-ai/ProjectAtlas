import hashlib
import json
from pathlib import Path
import unittest

from blind_trial_grading import grade_journal, prepare_review, review_id
from paired_report import create_report, schedule


class BlindGrading(unittest.TestCase):
    def setUp(self):
        self.schedule = Path(__file__).with_name("v060-trial-schedule.json").read_bytes()
        self.lock = hashlib.sha256(self.schedule).hexdigest()
        self.secret = b'a' * 32
        self.trials = schedule(json.loads(self.schedule)['pairs'])
        self.cases = {trial: case for trial, _, case, _, _ in self.trials}
        self.a, self.b, self.invalid = [row[0] for row in self.trials[:3]]
        self.diary = []
        for trial, state in ((self.a, 'completed'), (self.b, 'completed'), (self.invalid, 'timed_out')):
            self.diary.append({'kind': 'start', 'lock': self.lock, 'trial': trial})
            self.diary.append({'kind': 'terminal', 'lock': self.lock, 'trial': trial,
                               'state': state, 'wall_seconds': 1.0})
        self.answers = {self.a: 'First private answer.', self.b: 'Second private answer.'}

    def grades(self):
        return [{'review': review_id(self.secret, self.lock, trial),
                 'answer_sha256': hashlib.sha256(self.answers[trial].encode()).hexdigest(),
                 'verdicts': verdicts} for trial, verdicts in (
                     (self.a, ['pass'] * 4), (self.b, ['pass', 'wrong', 'pass', 'pass']))]

    def test_blind_worklist_and_public_projection_preserve_all_runs(self):
        queue = prepare_review(self.diary, self.cases, self.answers, secret=self.secret, lock=self.lock)
        self.assertEqual(len(queue), 2)
        self.assertTrue(all(set(row) == {'review', 'case', 'answer', 'answer_sha256'} for row in queue))
        queue_bytes = json.dumps(queue).encode()
        for trial in (self.a, self.b, self.invalid):
            self.assertNotIn(trial.encode(), queue_bytes)
        self.assertNotIn(self.lock.encode(), queue_bytes)
        scored = grade_journal(self.diary, self.cases, self.answers, self.grades(), secret=self.secret, lock=self.lock)
        report_bytes = create_report(self.schedule, scored, self.lock, execution_closed=True)
        report = json.loads(report_bytes)
        self.assertEqual(report['trial_state_counts'], {'completed': 2, 'not_started': 33, 'timed_out': 1})
        self.assertEqual(sum(report['observed']['completed_pair_verdict_counts'].values()), 1)
        self.assertNotIn(b'private answer', report_bytes)
        self.assertNotIn(queue[0]['review'].encode(), report_bytes)

    def test_missing_extra_duplicate_and_wrong_case_arity_are_refused(self):
        valid = self.grades()
        invalid = {'review': review_id(self.secret, self.lock, self.invalid), 'answer_sha256': 'a' * 64, 'verdicts': ['pass'] * 4}
        malformed = [{**valid[0], 'verdicts': ['pass'] * 3}, valid[1]]
        for grades in (valid[:1], [*valid, invalid], [*valid, valid[0]], malformed):
            with self.assertRaises(ValueError):
                grade_journal(self.diary, self.cases, self.answers, grades, secret=self.secret, lock=self.lock)

    def test_grade_requires_exact_reviewed_answer_bytes(self):
        valid = self.grades()
        for submitted in ({}, {**self.answers, self.a: 'Altered answer.'}):
            with self.assertRaises(ValueError):
                grade_journal(self.diary, self.cases, submitted, valid, secret=self.secret, lock=self.lock)

    def test_arm_cues_are_masked_and_grades_bind_the_projected_answer(self):
        atlas = "ProjectAtlas atlas_search and MCP found DEPTPAY at src/DEPTPAY.cbl:28."
        plain = "ripgrep and rg found DEPTPAY at src/DEPTPAY.cbl:28."
        answers = {self.a: atlas, self.b: plain}
        queue = prepare_review(self.diary, self.cases, answers, secret=self.secret, lock=self.lock)
        expected = {
            review_id(self.secret, self.lock, self.a): "? ? and ? found DEPTPAY at src/DEPTPAY.cbl:28.",
            review_id(self.secret, self.lock, self.b): "? and ? found DEPTPAY at src/DEPTPAY.cbl:28.",
        }
        self.assertEqual({row["review"]: row["answer"] for row in queue}, expected)
        self.assertEqual(answers, {self.a: atlas, self.b: plain})
        grades = [{"review": row["review"], "answer_sha256": row["answer_sha256"],
                   "verdicts": ["pass"] * 4} for row in queue]
        self.assertEqual(sum(event.get("correct", False) for event in grade_journal(
            self.diary, self.cases, answers, grades, secret=self.secret, lock=self.lock,
        )), 2)
        id_atlas = review_id(self.secret, self.lock, self.a)
        for grade in grades:
            if grade["review"] == id_atlas:
                grade["answer_sha256"] = hashlib.sha256(atlas.encode()).hexdigest()
        with self.assertRaisesRegex(ValueError, "reviewed answer bytes"):
            grade_journal(self.diary, self.cases, answers, grades, secret=self.secret, lock=self.lock)

    def test_timed_out_trial_answer_never_enters_review_worklist(self):
        answers = {**self.answers, self.invalid: 'Private timeout trace.'}
        with self.assertRaisesRegex(ValueError, 'completed trials'):
            prepare_review(self.diary, self.cases, answers, secret=self.secret, lock=self.lock)

    def test_unlocked_or_prejudged_observations_are_refused(self):
        self.assertNotEqual(review_id(self.secret, self.lock, self.a),
                            review_id(self.secret, 'b' * 64, self.a))
        self.diary[1]['correct'] = True
        with self.assertRaisesRegex(ValueError, 'before grading'):
            grade_journal(self.diary, self.cases, self.answers, self.grades(), secret=self.secret, lock=self.lock)
        del self.diary[1]['correct']
        with self.assertRaisesRegex(ValueError, 'grading limits'):
            prepare_review(self.diary[:-4], self.cases, {self.a: 'word ' * 181}, secret=self.secret, lock=self.lock)


if __name__ == '__main__':
    unittest.main()
