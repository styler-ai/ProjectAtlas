import hashlib
import json
from pathlib import Path
import tempfile
import unittest

from v060_trial_lock import encode_lock, FILE_ROLES, validate_lock, SKILL_ROLE


class TrialLock(unittest.TestCase):
    def setUp(self):
        self.storage = tempfile.TemporaryDirectory()
        self.addCleanup(self.storage.cleanup)
        self.root = Path(self.storage.name)
        self.paths = {role: self.root / role for role in (*FILE_ROLES, SKILL_ROLE)}
        for role in FILE_ROLES:
            self.paths[role].write_text(f'synthetic {role}')
        skill = self.paths[SKILL_ROLE]
        skill.mkdir()
        (skill / 'SKILL.md').write_text('Synthetic skill.')
        (skill / 'references').mkdir()
        (skill / 'references' / 'detail.md').write_text('One reference.')
        self.pairs = json.loads(Path(__file__).with_name("v060-trial-schedule.json").read_bytes())['pairs']
        self.identity = {'source_commit': 'a' * 40, 'model': 'gpt-6.2-sol', 'effort': 'medium'}
        self.lock = encode_lock(self.pairs, self.paths, **self.identity)
        self.digest = hashlib.sha256(self.lock).hexdigest()

    def test_exact_inputs_validate_without_local_paths_in_lock(self):
        self.assertNotIn(str(self.root).encode(), self.lock)
        self.assertEqual(len(validate_lock(self.lock, self.digest, self.paths, **self.identity)), 36)

    def test_schedule_and_model_drift_are_refused(self):
        with self.assertRaisesRegex(ValueError, 'lock bytes'):
            validate_lock(self.lock + b' ', self.digest, self.paths, **self.identity)
        identity = {**self.identity, 'effort': 'high'}
        with self.assertRaisesRegex(ValueError, 'model or effort'):
            validate_lock(self.lock, self.digest, self.paths, **identity)

    def test_same_size_artifact_and_nested_skill_changes_are_refused(self):
        for path in (self.paths['atlas_runtime'], self.paths[SKILL_ROLE] / 'references' / 'detail.md'):
            before = path.read_bytes()
            path.write_bytes(b'X' + before[1:])
            with self.assertRaisesRegex(ValueError, 'input bytes changed'):
                validate_lock(self.lock, self.digest, self.paths, **self.identity)
            path.write_bytes(before)

    def test_private_paths_and_hidden_skill_state_cannot_enter_the_lock(self):
        rows = [{**self.pairs[0], 'temporary_root': str(self.root)}, *self.pairs[1:]]
        with self.assertRaisesRegex(ValueError, 'locked scheduling fields'):
            encode_lock(rows, self.paths, **self.identity)
        (self.paths[SKILL_ROLE] / '.projectatlas').mkdir()
        with self.assertRaisesRegex(ValueError, 'outside the packaged input'):
            validate_lock(self.lock, self.digest, self.paths, **self.identity)

    def test_missing_or_unexpected_identity_roles_are_refused(self):
        without_catalog = {p: path for p, path in self.paths.items() if p != 'tool_catalog'}
        with self.assertRaisesRegex(ValueError, 'input roles'):
            validate_lock(self.lock, self.digest, without_catalog, **self.identity)


if __name__ == '__main__':
    unittest.main()
