from pathlib import Path
import tempfile
import tomllib
import unittest

from v060_trial_command import AtlasTreatment, BenchmarkHost, build_trial_command


class CommandProof(unittest.TestCase):
    def setUp(self):
        self.storage = tempfile.TemporaryDirectory()
        self.addCleanup(self.storage.cleanup)
        self.root = Path(self.storage.name)
        self.fixture = self.root / 'source'
        self.fixture.mkdir()
        host_tools = self.root / 'host'
        host_tools.mkdir()
        self.codex = host_tools / 'codex'
        self.search = host_tools / 'rg'
        self.runtime = self.root / 'runtime'
        for file in (self.codex, self.search, self.runtime):
            file.touch()
        self.skills = self.root / 'skill'
        self.skills.mkdir()
        (self.skills / 'SKILL.md').touch()
        self.host = BenchmarkHost(self.codex, 'gpt-6.2-sol', 'medium', self.search)
        self.treatment = AtlasTreatment(self.runtime, '0.6.0-rc1', self.skills, ('atlas_search',))

    def read_config(self, args):
        offsets = [i + 1 for i, value in enumerate(args) if value == '-c']
        return tomllib.loads('\n'.join(args[index] for index in offsets))

    def test_equal_source_tools_and_scope_plus_exact_treatment_surface(self):
        atlas = build_trial_command(self.host, self.fixture, 'Shared prompt.', arm='atlas', treatment=self.treatment)
        plain = build_trial_command(self.host, self.fixture, 'Shared prompt.', arm='plain', treatment=None)
        self.assertEqual(plain[-1], 'Shared prompt.')
        self.assertTrue(atlas[-1].startswith('Shared prompt.\n\n'))
        self.assertIn('SKILL.md', atlas[-1]); self.assertNotIn('--sandbox', atlas)
        common = self.read_config(plain); treatment = self.read_config(atlas)
        self.assertNotIn('mcp_servers', common)
        atlas_server = treatment.pop('mcp_servers')['projectatlas']
        self.assertEqual(atlas_server['enabled_tools'], ['atlas_search'])
        self.assertEqual(atlas_server['args'], ['--require-version', '0.6.0-rc1', 'mcp'])
        self.assertEqual(atlas_server['tools']['atlas_search'], {'approval_mode': 'approve'})
        treatment_files = treatment['permissions']['benchmark-source']['filesystem']
        self.assertEqual(treatment_files.pop(str(self.skills)), 'read')
        self.assertNotIn(str(self.runtime), treatment_files)
        self.assertEqual(treatment_files[str(self.fixture / '.projectatlas')], 'deny')
        self.assertEqual(common, treatment)
        self.assertFalse(common['permissions']['benchmark-source']['network']['enabled'])
        self.assertEqual(common['permissions']['benchmark-source']['filesystem'][':root'], 'deny')

    def test_wrong_arm_or_mutating_tool_is_rejected(self):
        with self.assertRaisesRegex(ValueError, 'only in the Atlas arm'):
            build_trial_command(self.host, self.fixture, 'Prompt.', arm='plain', treatment=self.treatment)
        for tools in [(), ('atlas_init',), ('atlas_search', 'atlas_search')]:
            with self.assertRaisesRegex(ValueError, 'unique read-only'):
                build_trial_command(self.host, self.fixture, 'Prompt.', arm='atlas',
                                    treatment=AtlasTreatment(self.runtime, '0.6.0-rc1', self.skills, tools))

    def test_tool_controls_keep_true_path_and_prompt_quoting(self):
        fixture = self.root / 'with space and "quotes"'
        fixture.mkdir()
        args = build_trial_command(self.host, fixture, 'Source $ prompt', arm='plain', treatment=None)
        self.assertEqual(args[args.index('--cd') + 1], str(fixture))
        self.assertEqual(args[-1], 'Source $ prompt')
        config = self.read_config(args)
        self.assertEqual(config['shell_environment_policy']['inherit'], 'none')
        self.assertEqual(config['web_search'], 'disabled')
        self.assertTrue(config['features']['skip_host_skill_discovery'])


if __name__ == '__main__':
    unittest.main()
