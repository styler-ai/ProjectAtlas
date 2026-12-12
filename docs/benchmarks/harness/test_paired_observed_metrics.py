import hashlib
import json
from pathlib import Path
import unittest

from paired_observed_metrics import augment_observed_report
from paired_report import create_report, schedule


class ObservedMeasures(unittest.TestCase):
    def setUp(self):
        schedule_bytes = Path(__file__).with_name("v060-trial-schedule.json").read_bytes()
        lock = hashlib.sha256(schedule_bytes).hexdigest()
        ordered = schedule(json.loads(schedule_bytes)['pairs'])
        self.observed = {}
        diary = []
        for ordinal, (trial, _, _, _, arm) in enumerate(ordered[:6], 1):
            state = 'timed_out' if ordinal == 6 else 'completed'
            wall = 2 if arm == 'plain' else 1
            diary.append({'kind': 'start', 'lock': lock, 'trial': trial})
            diary.append({'kind': 'terminal', 'lock': lock, 'trial': trial, 'state': state,
                          'correct': ordinal != 4 if state == 'completed' else None, 'wall_seconds': wall})
            self.observed[trial] = {'state': state, 'wall_seconds': wall, 'source_integrity': 'source_changed' if ordinal == 6 else 'unchanged',
                                    'unexpected': 'confidential raw trace', 'setup': {'phases': [{'wall_seconds': 0.2}]}}
            if state == 'completed':
                self.observed[trial].update({'materialization_seconds': 0.1, 'end_to_end_seconds': wall + 0.4})
                cat = 'shell' if arm == 'plain' else 'mcp'
                count = 20 if arm == 'plain' else 35
                usage = {'input_tokens': 100 if arm == 'plain' else 110, 'output_tokens': 2}
                if arm == 'atlas':
                    usage['cached_input_tokens'] = 1
                self.observed[trial]['trace'] = {'scope': 'complete captured tool lifecycles',
                    'tools': {'shell': {}, 'mcp': {}, cat: {'initiated': 1, 'observed_output_records': 1,
                                                          'observed_output_bytes': count}}, 'provider_usage': usage}
        self.report = create_report(schedule_bytes, diary, lock, execution_closed=True)

    def test_paired_metrics_keep_denominators_and_negative_values_without_raw_content(self):
        encoded = augment_observed_report(self.report, self.observed)
        report = json.loads(encoded)
        measures = report['observed_measurements']
        self.assertEqual(measures['both_correct_pairs'], 1)
        comparisons = measures['plain_minus_atlas']
        self.assertEqual(comparisons['tool_output_bytes']['values'], [-15])
        self.assertEqual(comparisons['input_tokens']['values'], [-10])
        self.assertEqual(comparisons['cached_input_tokens']['count'], 0)
        self.assertEqual(comparisons['end_to_end_seconds']['values'], [1])
        self.assertEqual(comparisons['materialization_seconds']['values'], [0])
        self.assertEqual(report['trial_state_counts'], {'completed': 5, 'not_started': 30, 'timed_out': 1})
        timed = next(v for pair in report['pairs'] for v in pair['outcomes'].values() if v['state'] == 'timed_out')
        self.assertEqual(timed['measurements']['source_integrity'], 'source_changed')
        self.assertNotIn(b'confidential raw trace', encoded)

    def test_atlas_non_use_remains_a_measured_zero_in_a_complete_pair(self):
        atlas = next(row for key, row in self.observed.items() if key.endswith('/atlas') and row['trace'])
        atlas['trace']['tools']['shell'] = atlas['trace']['tools']['mcp']
        atlas['trace']['tools']['mcp'] = {}
        report = json.loads(augment_observed_report(self.report, self.observed))
        result = report['observed_measurements']['plain_minus_atlas']
        self.assertEqual(result['mcp_calls_observed']['values'], [0])
        self.assertEqual(result['shell_calls_observed']['values'], [0])

    def test_partial_file_scope_retains_lower_bound_and_excludes_pair_delta(self):
        first = list(self.observed.values())[:2]
        for row in first:
            row['file_work'] = {'tool_actions_reviewed': 1, 'tool_actions_with_unknown_file_scope': 0,
                                'file_visits_classified': 1, 'wrong_file_visits_classified': 1}
        enc = augment_observed_report(self.report, self.observed)
        result = json.loads(enc)['observed_measurements']['plain_minus_atlas']['wrong_file_visits_classified']
        self.assertEqual(result['values'], [0])
        first[0]['file_work']['tool_actions_with_unknown_file_scope'] = 1
        report = json.loads(augment_observed_report(self.report, self.observed))
        result = report['observed_measurements']['plain_minus_atlas']['wrong_file_visits_classified']
        self.assertEqual(result['count'], 0)
        self.assertEqual(report['pairs'][0]['outcomes']['plain']['measurements']['wrong_file_visits_classified'], 1)
        first[0]['file_work']['tool_actions_reviewed'] = 2
        with self.assertRaisesRegex(ValueError, 'coverage conflicts'):
            augment_observed_report(self.report, self.observed)

    def test_incomplete_capture_remains_unavailable_for_output_size(self):
        atlas = next(row for key, row in self.observed.items() if key.endswith('/atlas') and row['trace'])
        atlas['trace']['tools']['mcp']['without_output_observation'] = 1
        report = json.loads(augment_observed_report(self.report, self.observed))
        result = report['observed_measurements']['plain_minus_atlas']['tool_output_bytes']
        self.assertEqual(result['count'], 0)
        self.assertIsNone(result['median'])

    def test_changed_terminal_outcomes_or_extra_attempt_are_rejected(self):
        with self.assertRaisesRegex(ValueError, 'unscheduled'):
            augment_observed_report(self.report, {**self.observed, 'foreign': {}})
        next(iter(self.observed.values()))['wall_seconds'] = 9
        with self.assertRaisesRegex(ValueError, 'journaled outcome'):
            augment_observed_report(self.report, self.observed)


if __name__ == '__main__':
    unittest.main()
