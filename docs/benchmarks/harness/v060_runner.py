"""Run the approved v0.6 schedule directly from its preregistered inputs."""

from __future__ import annotations

import argparse
import hashlib
import importlib.machinery
import json
import math
import os
from pathlib import Path
import sys
from typing import Any

import psutil

from paired_report import CASES
from v060_case_attempt import PairedRunInputs, execute_case
from v060_schedule_run import run_schedule
from v060_trial_command import AtlasTreatment, BenchmarkHost, READ_ONLY_ATLAS_TOOLS
from v060_trial_lock import MAX_LOCK_BYTES, validate_lock

BUILD_ROOT = Path(__file__).resolve().parent
RUNNER_FILES = frozenset({
    'agent_navigation.py', 'blind_trial_grading.py', 'bounded_agent_capture.py',
    'evaluate_trial.py', 'file_work_review.py', 'fixture_digest.py', 'materialize_v060_case.py',
    'mcp_composition.py', 'paired_observed_metrics.py', 'paired_report.py', 'prepare_v060_trial.py',
    'system_scale.py', 'trace_accounting.py', 'v060_case_attempt.py', 'v060_review_export.py',
    'v060_runner.py', 'v060_schedule_run.py', 'v060_trial_attempt.py', 'v060_trial_command.py',
    'v060_trial_lock.py', 'v060-trial-schedule.json',
})


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def read_bounded(path: Path) -> bytes:
    with path.open('rb') as stream:
        raw = stream.read(MAX_LOCK_BYTES + 1)
    require(0 < len(raw) <= MAX_LOCK_BYTES, 'input exceeds the benchmark JSON boundary')
    return raw


def read_object(path: Path) -> dict[str, Any]:
    value = json.loads(read_bounded(path))
    require(type(value) is dict, 'expected a benchmark JSON object')
    return value


def require_runner_manifest(path: Path) -> None:
    expected = read_object(path)
    require(set(expected) == {'schema_version', 'files'} and expected['schema_version'] == 1,
            'unexpected runner manifest contract')
    require(type(expected['files']) is dict and set(expected['files']) == RUNNER_FILES,
            'the runner manifest must identify every executable harness module')
    for name in sorted(RUNNER_FILES):
        selected = BUILD_ROOT / name
        require(selected.is_file() and not selected.is_symlink(), 'a locked runner module is unavailable')
        with selected.open('rb') as stream:
            digest = hashlib.file_digest(stream, 'sha256').hexdigest()
        require(digest == expected['files'][name], 'working runner code differs from preregistration')


def measurement_environment() -> dict[str, Any]:
    root = Path(psutil.__file__).resolve(strict=True).parent
    suffixes = ('.py', *importlib.machinery.EXTENSION_SUFFIXES)
    files = {}
    for path in sorted(root.glob('*')):
        if not path.name.endswith(suffixes):
            continue
        require(path.is_file() and not path.is_symlink(), 'a psutil measurement module is unavailable')
        with path.open('rb') as stream:
            files[path.name] = hashlib.file_digest(stream, 'sha256').hexdigest()
    native = {Path(module.__file__).resolve(strict=True) for name, module in sys.modules.copy().items()
              if name.startswith('psutil._psutil_')}
    require(native and all(path.parent == root and path.name in files for path in native),
            'the measurement runtime is missing its expected psutil native extensions')
    return {'python_version': sys.version, 'python_cache_tag': sys.implementation.cache_tag,
            'psutil_version': psutil.__version__, 'psutil_files': files,
            'loaded_native_extensions': sorted(path.name for path in native)}


def require_measurement_environment(paths: dict[str, Path]) -> None:
    require(Path(sys.executable).resolve(strict=True) == paths['python'].resolve(strict=True),
            'active Python interpreter differs from preregistration')
    require(measurement_environment() == read_object(paths['measurement_environment']),
            'Python or psutil measurement environment differs from preregistration')


def bind_inputs(lock: bytes, digest: str, paths: dict[str, Path], cache: Path) -> tuple[str, PairedRunInputs]:
    profile = read_object(paths['launch_profile'])
    require(set(profile) == {'source_commit', 'model', 'effort', 'atlas_version',
                             'setup_timeout_seconds', 'task_timeout_seconds'}, 'unexpected launch profile fields')
    source_commit = profile['source_commit']
    validate_lock(lock, digest, paths, source_commit=source_commit,
                  model=profile['model'], effort=profile['effort'])
    require_runner_manifest(paths['runner_manifest'])
    require(json.loads(lock)["pairs"] == read_object(BUILD_ROOT / "v060-trial-schedule.json")["pairs"],
            "locked pairs differ from the preregistered order")
    require_measurement_environment(paths)
    profiles = (profile['setup_timeout_seconds'], profile['task_timeout_seconds'])
    require(all(type(value) in (int, float) and math.isfinite(value) and value > 0 for value in profiles),
            'launch deadlines must be finite and positive')
    cases = read_object(paths['source_cases'])
    prompt = read_object(paths['prompts'])
    require(set(cases) == set(CASES), 'unexpected locked case inventory')
    require(set(prompt) == {'common', 'cases', 'audit', 'marker'} and type(prompt['cases']) is dict
            and set(prompt['cases']) == set(CASES), 'unexpected locked prompt inventory')
    require(all(type(value) is str and value.strip() for value in
                (prompt['common'], prompt['audit'], prompt['marker'], *prompt['cases'].values())),
            'the locked prompts and audit marker must be present')
    tools = read_object(paths['tool_catalog'])
    require(set(tools) == {'atlas_tools', 'plain_atlas_tools'} and type(tools['atlas_tools']) is list
            and len(tools['atlas_tools']) == len(READ_ONLY_ATLAS_TOOLS)
            and set(tools['atlas_tools']) == READ_ONLY_ATLAS_TOOLS and tools['plain_atlas_tools'] == [],
            'the locked Atlas and plain tool inventories differ from the accepted comparison')
    host = BenchmarkHost(paths['codex'], profile['model'], profile['effort'], paths['rg'])
    treatment = AtlasTreatment(paths['atlas_runtime'], profile['atlas_version'], paths['atlas_skill'],
                               tuple(tools['atlas_tools']))
    return source_commit, PairedRunInputs(
        cache.resolve(strict=True), cases, host, treatment, prompt['common'], prompt['cases'],
        prompt['audit'], prompt['marker'], *profiles, dict(os.environ),
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--lock', type=Path, required=True)
    parser.add_argument('--sha256', required=True)
    parser.add_argument('--paths', type=Path, required=True, help='Private JSON mapping the locked roles to local paths.')
    parser.add_argument('--cache', type=Path, required=True)
    parser.add_argument('--output-parent', type=Path, required=True)
    parser.add_argument('--check', action='store_true', help='Verify inputs without executing an arm.')
    args = parser.parse_args()
    supplied = read_object(args.paths)
    require(all(type(value) is str and value for value in supplied.values()), 'benchmark paths must be strings')
    paths = {name: Path(value).resolve(strict=True) for name, value in supplied.items()}
    lock = read_bounded(args.lock)
    source_commit, inputs = bind_inputs(lock, args.sha256, paths, args.cache)
    if args.check:
        print('Locked runner modules, measurement environment, cases, prompts and tool inventory verified.')
        return

    def attempt(*arguments: Any) -> tuple[dict[str, Any], str | None]:
        require_runner_manifest(paths['runner_manifest'])
        require_measurement_environment(paths)
        return execute_case(*arguments, inputs)

    run = run_schedule(args.output_parent, lock, args.sha256, paths, attempt,
                       source_commit=source_commit, model=inputs.host.model, effort=inputs.host.effort)
    print(run.name)


if __name__ == '__main__':
    main()
