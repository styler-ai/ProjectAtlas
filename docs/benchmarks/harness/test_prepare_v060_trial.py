import json
import os
import sys
import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path

from fixture_digest import fixture_digest
from prepare_v060_trial import prepare_trial

PINNED_RUNTIME_VERSION = '0.6.0-rc1'


class PrepareTrial(unittest.TestCase):
    def setUp(self):
        self.storage = tempfile.TemporaryDirectory()
        self.addCleanup(self.storage.cleanup)
        self.root = Path(self.storage.name)
        self.runtime = self.root / 'fake-runtime'
        self.runtime.write_text(f'''#!{sys.executable}
import json, os, sys
from pathlib import Path
assert sys.argv[1:3] == ["--require-version", "0.6.0-rc1"]
assert os.environ["PROJECTATLAS_NO_TELEMETRY"] == "1"
state = Path(".projectatlas")
if sys.argv[3:] == ["--format", "json", "init"]:
    state.mkdir()
    if not os.getenv("PA_TEST_NO_PUBLICATION"):
        (state / "projectatlas.db").write_bytes(b"synthetic database locator")
elif sys.argv[3:] == ["overview"]:
    assert state.is_dir()
else:
    sys.exit(9)
if os.getenv("PA_TEST_MUTATE"):
    Path("probe.rs").write_text("altered source")
if os.getenv("PA_TEST_STALL"):
    import time
    time.sleep(2)
if sys.argv[-1] == "init":
    root = Path.cwd()
    print(json.dumps({{
        "ok": True,
        "root": str(root if not os.getenv("PA_TEST_WRONG_ROOT") else root.parent),
        "db": {{"path": str(root / state / "projectatlas.db"), "status": "created"}},
        "scan": {{"status": "verified", "requested": True, "force_rescan": False,
                  "report": {{"overview": {{"files": 1}}}}}},
    }}))
else:
    print("private control fixture payload")
''')
        self.runtime.chmod(0o700)

    def fixture(self, label):
        path = self.root / label
        path.mkdir()
        (path / 'probe.rs').write_text('pub fn benchmark_fixture() {}\n')
        return path

    def invoke(self, path, arm, condition, **kwargs):
        return prepare_trial(path, arm=arm, condition=condition,
                             source_anchor=kwargs.get('source_anchor', 'probe.rs'),
                             expected_source_digest=kwargs.get('expected_digest') or fixture_digest(path),
                             runtime=self.runtime if arm == 'atlas' else None,
                             runtime_version=PINNED_RUNTIME_VERSION if arm == 'atlas' else None,
                             timeout_seconds=kwargs.get('timeout_seconds', 5),
                             environment={**os.environ, **kwargs.get('env', {})})

    def test_normal_arms_keep_the_same_source_and_account_for_warmup(self):
        observed = {}
        for arm, condition, expected in (
            ('plain', 'cold', []), ('atlas', 'cold', ['atlas_init']),
            ('plain', 'warm', ['source_warmup']),
            ('atlas', 'warm', ['source_warmup', 'atlas_init', 'atlas_warmup']),
        ):
            result = self.invoke(self.fixture(f'{arm}-{condition}'), arm, condition)
            self.assertEqual(result['state'], 'ready')
            self.assertEqual([r['phase'] for r in result['phases']], ['verify_source_before', *expected, 'verify_source_after'])
            self.assertEqual(result['source_before'], result['source_after'])
            self.assertNotIn('private control fixture payload', json.dumps(result))
            self.assertNotIn(str(self.root), json.dumps(result))
            observed[arm, condition] = result['source_before']
        self.assertEqual(len(set(observed.values())), 1)

    def test_stale_database_or_external_warmup_is_refused(self):
        fixture = self.fixture('stale')
        (fixture / '.projectatlas').mkdir()
        with self.assertRaisesRegex(ValueError, 'already has Atlas state'):
            self.invoke(fixture, 'atlas', 'cold')
        new = self.fixture('outside')
        (new / 'alias.rs').symlink_to(fixture / 'probe.rs')
        with self.assertRaisesRegex(ValueError, 'outside the fixture'):
            self.invoke(new, 'plain', 'warm', source_anchor='alias.rs', expected_digest='0' * 64)

    def test_setup_timeout_and_source_change_are_retained(self):
        timed = self.invoke(self.fixture('stall'), 'atlas', 'warm', timeout_seconds=0.4,
                            env={'PA_TEST_STALL': '1'})
        self.assertEqual(timed['state'], 'timed_out')
        self.assertEqual([r['phase'] for r in timed['phases']], ['verify_source_before', 'source_warmup', 'atlas_init'])
        changed = self.invoke(self.fixture('change'), 'atlas', 'cold', env={'PA_TEST_MUTATE': '1'})
        self.assertEqual(changed['state'], 'source_changed')
        self.assertNotEqual(changed['source_before'], changed['source_after'])


    def test_locked_source_mismatch_fails_before_initialization(self):
        actual = self.fixture('mismatch')
        expected = fixture_digest(actual)
        (actual / 'probe.rs').write_text('pub fn benchmark_fixture() { }')
        result = self.invoke(actual, 'atlas', 'cold', expected_digest=expected)
        self.assertEqual(result['state'], 'fixture_mismatch')
        self.assertEqual([r['phase'] for r in result['phases']], ['verify_source_before'])
        self.assertFalse((actual / '.projectatlas').exists())

    def test_source_scan_cannot_outlive_the_shared_setup_deadline(self):
        script = self.root / 'slow-digest.py'
        script.write_text('import time; time.sleep(2)')
        with patch('prepare_v060_trial.DIGEST_COMMAND', script):
            result = self.invoke(self.fixture('slow-first'), 'plain', 'cold', timeout_seconds=0.3)
        self.assertEqual(result['state'], 'timed_out')
        self.assertEqual([r['phase'] for r in result['phases']], ['verify_source_before'])
        fixture = self.fixture('slow-last')
        expected = fixture_digest(fixture)
        script.write_text(f"""import time
from pathlib import Path
if Path('.projectatlas').exists():
    time.sleep(2)
print('{expected}')
""")
        with patch('prepare_v060_trial.DIGEST_COMMAND', script):
            result = self.invoke(fixture, 'atlas', 'cold', timeout_seconds=0.6)
        self.assertEqual(result['state'], 'timed_out')
        self.assertEqual([r['phase'] for r in result['phases']], ['verify_source_before', 'atlas_init', 'verify_source_after'])

    def test_exit_zero_cannot_stand_in_for_database_publication(self):
        result = self.invoke(self.fixture('published'), 'atlas', 'cold', env={'PA_TEST_NO_PUBLICATION': '1'})
        self.assertEqual(result['state'], 'unverified_atlas_publication')
        self.assertEqual([r['phase'] for r in result['phases']], ['verify_source_before', 'atlas_init'])

    def test_root_mismatched_runtime_readback_prevents_readiness(self):
        result = self.invoke(self.fixture('wrong-root'), 'atlas', 'cold', env={'PA_TEST_WRONG_ROOT': '1'})
        self.assertEqual(result['state'], 'unverified_atlas_publication')
        self.assertEqual([r['phase'] for r in result['phases']], ['verify_source_before', 'atlas_init'])


if __name__ == '__main__':
    unittest.main()
