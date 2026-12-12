import hashlib
import json
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
from unittest.mock import patch

from paired_report import CASES
import v060_runner
from v060_trial_command import READ_ONLY_ATLAS_TOOLS
from v060_trial_lock import FILE_ROLES, SKILL_ROLE, encode_lock


class BoundRunnerTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.files = self.root / 'runner'
        self.files.mkdir()
        for name in v060_runner.RUNNER_FILES:
            shutil.copyfile(v060_runner.BUILD_ROOT / name, self.files / name)
        patcher = patch.object(v060_runner, 'BUILD_ROOT', self.files)
        patcher.start()
        self.addCleanup(patcher.stop)
        self.roles = {role: self.root / role for role in FILE_ROLES | {SKILL_ROLE}}
        for role in FILE_ROLES:
            self.roles[role].write_bytes(b'synthetic bound file\n')
        self.roles['rg'] = self.root / 'rg'
        self.roles['python'] = Path(sys.executable)
        self.write('measurement_environment', v060_runner.measurement_environment())
        self.roles['atlas_skill'].mkdir()
        (self.roles['atlas_skill'] / 'SKILL.md').write_text('Synthetic skill input\n')
        self.model = 'gpt-6.2-sol'
        self.effort = 'medium'
        self.head = 'e' * 40
        self.write('launch_profile', {'source_commit': self.head, 'model': self.model, 'effort': self.effort,
                                      'atlas_version': '0.6.0-rc1', 'setup_timeout_seconds': 5,
                                      'task_timeout_seconds': 8})
        self.write('runner_manifest', {'schema_version': 1, 'files': {
            name: hashlib.sha256((self.files / name).read_bytes()).hexdigest()
            for name in v060_runner.RUNNER_FILES
        }})
        self.write('source_cases', {name: {'warmup_anchor': 'input.txt'} for name in CASES})
        self.write('prompts', {'common': 'Same source', 'cases': dict.fromkeys(CASES, 'Cite input.txt'),
                               'audit': 'Provide a final answer', 'marker': 'SYNTHETIC_ANSWER'})
        self.write('tool_catalog', {'atlas_tools': sorted(READ_ONLY_ATLAS_TOOLS), 'plain_atlas_tools': []})
        self.pairs = json.loads((Path(__file__).parent / 'v060-trial-schedule.json').read_text())['pairs']
        self.seal()

    def write(self, role, value):
        self.roles[role].write_text(json.dumps(value, sort_keys=True))

    def seal(self):
        self.lock = encode_lock(self.pairs, self.roles, source_commit=self.head, model=self.model, effort=self.effort)
        self.digest = hashlib.sha256(self.lock).hexdigest()

    def bind(self):
        return v060_runner.bind_inputs(self.lock, self.digest, self.roles, self.root)

    def test_exact_locks_supply_the_attempt_arguments(self):
        head, bound = self.bind()
        self.assertEqual(head, self.head)
        self.assertEqual((bound.host.codex, bound.host.model, bound.host.effort),
                         (self.roles['codex'], self.model, self.effort))
        self.assertEqual((bound.atlas.binary, bound.atlas.version, bound.atlas.skill_root),
                         (self.roles['atlas_runtime'], '0.6.0-rc1', self.roles['atlas_skill']))
        self.assertEqual(set(bound.atlas.tools), READ_ONLY_ATLAS_TOOLS)
        self.assertEqual(bound.common_prompt, 'Same source')
        self.assertEqual(bound.prompts['ruby-load-path'], 'Cite input.txt')

    def test_runner_drift_refuses_even_while_the_locked_manifest_is_unchanged(self):
        module = self.files / 'v060_trial_command.py'
        module.write_bytes(module.read_bytes() + b'\n# drift\n')
        with self.assertRaisesRegex(ValueError, 'runner code differs'):
            self.bind()

    def test_a_complete_but_reordered_lock_cannot_change_the_reviewed_schedule(self):
        self.pairs.reverse()
        self.seal()
        with self.assertRaisesRegex(ValueError, "preregistered order"):
            self.bind()

    def test_prompt_drift_and_invalid_resealed_tool_policy_refuse(self):
        self.roles['prompts'].write_bytes(b'changed\n')
        with self.assertRaisesRegex(ValueError, 'input bytes changed'):
            self.bind()
        self.write('prompts', {'common': 'Same source', 'cases': dict.fromkeys(CASES, 'Cite input.txt'),
                               'audit': 'Provide a final answer', 'marker': 'SYNTHETIC_ANSWER'})
        self.write('tool_catalog', {'atlas_tools': ['atlas_memory_update'], 'plain_atlas_tools': []})
        self.seal()
        with self.assertRaisesRegex(ValueError, 'tool inventories differ'):
            self.bind()

    def test_python_and_psutil_drift_cannot_pass_even_after_resealing(self):
        other_python = self.root / 'other-python'
        other_python.write_bytes(b'other interpreter')
        self.roles['python'] = other_python
        self.seal()
        with self.assertRaisesRegex(ValueError, 'Python interpreter differs'):
            self.bind()
        self.roles['python'] = Path(sys.executable)
        changed = v060_runner.measurement_environment()
        extension = changed['loaded_native_extensions'][0]
        changed['psutil_files'][extension] = 'f' * 64
        self.write('measurement_environment', changed)
        self.seal()
        with self.assertRaisesRegex(ValueError, 'psutil measurement environment differs'):
            self.bind()

    def test_check_runs_neither_real_case_nor_schedule(self):
        lock = self.root / 'lock.json'
        local_paths = self.root / 'paths.json'
        lock.write_bytes(self.lock)
        local_paths.write_text(json.dumps({role: str(path) for role, path in self.roles.items()}))
        argv = ['v060_runner.py', '--lock', str(lock), '--sha256', self.digest, '--paths', str(local_paths),
                '--cache', str(self.root), '--output-parent', str(self.root), '--check']
        with patch.object(sys, 'argv', argv), patch('v060_runner.execute_case') as execute, patch('v060_runner.run_schedule') as schedule:
            v060_runner.main()
        execute.assert_not_called()
        schedule.assert_not_called()
        self.assertFalse((self.root / self.digest).exists())


if __name__ == '__main__':
    unittest.main()
