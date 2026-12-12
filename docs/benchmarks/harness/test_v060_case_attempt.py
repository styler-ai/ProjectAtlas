from dataclasses import replace
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

from blind_trial_grading import DIMENSIONS, prepare_review
from v060_review_export import export_observed, load_recorded_run
from fixture_digest import fixture_digest
from test_evaluate_trial import encode, events, LOCATOR, MARKER
from v060_case_attempt import PairedRunInputs, execute_case
from v060_runner import BUILD_ROOT, RUNNER_FILES, main as run_locked_benchmark, measurement_environment
from v060_trial_command import AtlasTreatment, BenchmarkHost, READ_ONLY_ATLAS_TOOLS
from v060_trial_lock import FILE_ROLES, encode_lock


class CaseAttempt(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        cache = self.root / "cache"
        source = cache / "legacy" / "cobol"
        source.mkdir(parents=True)
        (source / "witness.cbl").write_text("one source line\n")
        digest = fixture_digest(source)
        self.trace_marker = self.root / "child-launched"
        host = self.root / "fake-codex"
        host.write_text(f'''#!{sys.executable}
import os, sys
from pathlib import Path
args = sys.argv[1:]
assert args[:5] == ['exec', '--json', '--ephemeral', '--ignore-user-config', '--ignore-rules']
assert args[args.index('--cd') + 1] == str(Path.cwd())
assert args[-1].startswith('same source\\n\\nsame task\\n\\nsame audit')
Path(os.environ['PA_MARKER']).touch()
mcp = any(arg.startswith('mcp_servers.projectatlas.command=') for arg in args)
assert Path('.projectatlas').exists() == mcp
sys.stdout.write({encode(events(True))!r} if mcp else {encode(events(False))!r})
''')
        host.chmod(0o700)
        rg = self.root / "rg"
        rg.touch()
        skill = self.root / "skills"
        skill.mkdir()
        (skill / "SKILL.md").touch()
        runtime = self.root / "synthetic-runtime"
        runtime.write_text(f'''#!{sys.executable}
from pathlib import Path
import json, sys
root = Path.cwd()
if sys.argv[3:] == ["--format", "json", "init"]:
    db = root / ".projectatlas" / "projectatlas.db"
    db.parent.mkdir()
    db.touch()
    print(json.dumps({{"ok": True, "root": str(root), "db": {{"path": str(db), "status": "created"}},
                      "scan": {{"status": "verified", "requested": True, "force_rescan": False,
                                "report": {{"overview": {{"files": 1}}}}}}}}))
else:
    assert sys.argv[3:] == ["overview"]
    assert (root / ".projectatlas" / "projectatlas.db").is_file()
''')
        runtime.chmod(0o700)
        self.inputs = PairedRunInputs(
            cache, {"cobol-migration": {"warmup_anchor": "witness.cbl", "fixture_sha256": digest}},
            BenchmarkHost(host, "gpt-6.2-sol", "medium", rg),
            AtlasTreatment(runtime, "0.6.0-rc1", skill, ("atlas_search",)),
            "same source", {"cobol-migration": "same task"}, "same audit", MARKER, 5, 5,
            {**os.environ, "PA_MARKER": str(self.trace_marker)},
        )

    def test_both_arms_use_fresh_equivalent_sources_keep_evidence_and_discard_fixtures(self):
        for condition in ("warm", "cold"):
            for arm in ("atlas", "plain"):
                root = self.root / f"{condition}-{arm}"
                root.mkdir(mode=0o700)
                with self.subTest(condition=condition, arm=arm):
                    result, answer = execute_case("cobol-migration", condition, arm, root, self.inputs)
                    self.assertEqual((result['state'], answer), ('completed', LOCATOR))
                    self.assertEqual(result['source_integrity'], 'unchanged')
                    self.assertGreaterEqual(result['materialization_seconds'], 0)
                    self.assertGreater(result['end_to_end_seconds'],
                                       result['materialization_seconds'] + result['wall_seconds'])
                    phases = [item['phase'] for item in result['setup']['phases']]
                    self.assertEqual('atlas_init' in phases, arm == 'atlas')
                    self.assertEqual('source_warmup' in phases, condition == 'warm')
                    self.assertEqual('atlas_warmup' in phases, arm == 'atlas' and condition == 'warm')
                    self.assertEqual([path.name for path in root.iterdir()], ['private-trace'])
                    self.assertTrue((root / 'private-trace' / 'stdout.jsonl').is_file())
        self.assertTrue(self.trace_marker.is_file())

    def test_exact_locked_schedule_journals_all_36_real_fake_child_attempts(self):
        cache = self.inputs.cache
        case = self.inputs.cases["cobol-migration"]
        shutil.copytree(cache / "legacy" / "cobol", cache / "legacy" / "ruby")
        git_work = self.root / "archive-producer"
        shutil.copytree(cache / "legacy" / "cobol", git_work)
        git = ["git", "-C", str(git_work)]
        subprocess.run([*git, "init", "-q"], check=True)
        subprocess.run([*git, "add", "witness.cbl"], check=True)
        subprocess.run([*git, "-c", "user.name=Synthetic Benchmark", "-c", "user.email=synthetic@example.invalid",
                        "commit", "-qm", "Synthetic local fixture"], check=True)
        revision, tree = subprocess.check_output([*git, "rev-parse", "HEAD", "HEAD^{tree}"], text=True).splitlines()
        corpora = cache / "corpora"
        corpora.mkdir()
        subprocess.run(["git", "clone", "--quiet", "--bare", str(git_work), str(corpora / f"vscode-{revision}.git")],
                       check=True)
        cases = {"cobol-migration": case, "ruby-load-path": case,
                 "huge-vscode": {**case, "revision": revision, "git_tree": tree, "tracked_path_count": 1}}
        inputs = replace(self.inputs, cases=cases, prompts=dict.fromkeys(cases, "same task"))
        roles = {"codex": inputs.host.codex, "rg": inputs.host.search_tool,
                 "atlas_runtime": inputs.atlas.binary, "atlas_skill": inputs.atlas.skill_root,
                 "python": Path(sys.executable)}
        for name in FILE_ROLES - roles.keys():
            path = self.root / f"locked-{name}"
            path.write_text("synthetic lock input\n")
            roles[name] = path
        roles["rubric"].write_text(json.dumps({"cases": {
            name: {"findings": [{"evidence": [{"path": "witness.cbl"}]}]} for name in cases
        }}))
        roles["source_cases"].write_text(json.dumps(cases, sort_keys=True))
        roles["measurement_environment"].write_text(json.dumps(measurement_environment(), sort_keys=True))
        roles["prompts"].write_text(json.dumps({
            "common": inputs.common_prompt, "cases": inputs.prompts,
            "audit": inputs.audit_prompt, "marker": inputs.audit_marker,
        }))
        roles["launch_profile"].write_text(json.dumps({
            "source_commit": revision, "model": inputs.host.model, "effort": inputs.host.effort,
            "atlas_version": inputs.atlas.version, "setup_timeout_seconds": inputs.setup_timeout_seconds,
            "task_timeout_seconds": inputs.task_timeout_seconds,
        }))
        roles["tool_catalog"].write_text(json.dumps({
            "atlas_tools": sorted(READ_ONLY_ATLAS_TOOLS), "plain_atlas_tools": [],
        }))
        roles["runner_manifest"].write_text(json.dumps({"schema_version": 1, "files": {
            name: hashlib.sha256((BUILD_ROOT / name).read_bytes()).hexdigest()
            for name in sorted(RUNNER_FILES)
        }}))
        schedule = json.loads(Path(__file__).with_name("v060-trial-schedule.json").read_text())["pairs"]
        locked = encode_lock(schedule, roles, source_commit=revision, model=inputs.host.model, effort=inputs.host.effort)
        digest = hashlib.sha256(locked).hexdigest()
        lock_file = self.root / "preregistered.json"
        lock_file.write_bytes(locked)
        private_paths = self.root / "local-paths.json"
        private_paths.write_text(json.dumps({name: str(path) for name, path in roles.items()}))
        argv = ["v060_runner.py", "--lock", str(lock_file), "--sha256", digest,
                "--paths", str(private_paths), "--cache", str(cache), "--output-parent", str(self.root)]
        with patch.object(sys, "argv", argv), patch.dict(os.environ, {"PA_MARKER": str(self.trace_marker)}):
            run_locked_benchmark()
        run = self.root / digest
        rows = [json.loads(line) for line in (run / "journal.jsonl").read_text().splitlines()]
        self.assertEqual(len(rows), 72)
        self.assertEqual({row["trial"] for row in rows if row["kind"] == "start"},
                         {row["trial"] for row in rows if row.get("state") == "completed"})
        self.assertEqual(len(list(run.glob("attempt-*/private-trace/stdout.jsonl"))), 36)
        self.assertFalse(list(run.glob("attempt-*/source-*")))
        record = load_recorded_run(run, digest, execution_closed=True)
        key = b"synthetic-grading-secret" * 2
        queue = prepare_review(record.journal, record.cases, record.answers, secret=key, lock=digest)
        grades = [{"review": row["review"], "answer_sha256": row["answer_sha256"],
                   "verdicts": ["pass"] * DIMENSIONS[row["case"]]} for row in queue]
        for ordinal, trial in enumerate(record.answers, 1):
            attempt = run / f"attempt-{ordinal:02}"
            review = {"lock": digest, "trial": trial,
                      "stdout_sha256": record.observations[trial]["private_trace_sha256"]["stdout"],
                      "actions": [{"item": "1", "verified_files": ["witness.cbl"],
                                   "unknown_file_scope": ordinal == 1}]}
            (attempt / "file-review.json").write_text(json.dumps(review))
        report = json.loads(export_observed(record, grades, review_key=key, rubric=roles["rubric"]))
        visits = report["observed_measurements"]["plain_minus_atlas"]["wrong_file_visits_classified"]
        self.assertEqual(visits["values"], [0] * 17)

    def test_stalled_preparation_is_reaped_without_executing_a_task(self):
        root = self.root / "stalled"
        root.mkdir(mode=0o700)
        started = self.root / "materialization-started"
        script = self.root / "slow-materializer.py"
        script.write_text(f"from pathlib import Path\nimport time\nPath({str(started)!r}).touch()\ntime.sleep(30)\n")
        now = time.monotonic()
        with patch("v060_case_attempt.MATERIALIZATION_COMMAND", script):
            result, answer = execute_case("cobol-migration", "cold", "plain", root,
                                          replace(self.inputs, setup_timeout_seconds=0.5))
        self.assertLess(time.monotonic() - now, 3)
        self.assertTrue(started.exists())
        self.assertEqual((result['state'], answer), ('invalid_setup', None))
        self.assertEqual(result['setup']['capture_state'], 'timed_out')
        self.assertFalse(self.trace_marker.exists())
        self.assertFalse(list(root.glob("source-*")))

    def test_wrong_prepared_source_refuses_before_subprocess_launch(self):
        root = self.root / "main"
        root.mkdir(mode=0o700)
        case = {"warmup_anchor": "witness.cbl", "fixture_sha256": "0" * 64}
        result, answer = execute_case("cobol-migration", "cold", "plain", root,
                                      replace(self.inputs, cases={"cobol-migration": case}))
        self.assertEqual((result['state'], answer), ('invalid_setup', None))
        self.assertEqual(result['setup']['state'], 'materialization_rejected')
        self.assertFalse(self.trace_marker.exists())
        self.assertNotIn(str(self.root), json.dumps(result))


if __name__ == "__main__":
    unittest.main()
