"""Project private measurements into bounded, paired observed evidence."""

from __future__ import annotations

from collections.abc import Mapping
from itertools import product
import json
import math
from typing import Any

from file_work_review import FILE_WORK_FIELDS
from paired_report import ARMS, CASES, CONDITIONS, MAX_REPORT_BYTES, distribution
from trace_accounting import TOKEN_FIELDS

INTEGRITY_STATES = frozenset({"unchanged", "source_changed", "unexpected_atlas_state", "unavailable"})
MEASURES = ("task_wall_seconds", "materialization_seconds", "setup_phase_seconds", "end_to_end_seconds",
            "tool_output_bytes", "tool_calls_observed",
            "shell_calls_observed", "mcp_calls_observed", "mcp_calls_succeeded", "mcp_calls_failed",
            "input_tokens", "output_tokens", "cached_input_tokens", "cache_write_input_tokens", "reasoning_output_tokens",
            *FILE_WORK_FIELDS)


def require_metric(number: Any, *, integer: bool = False) -> int | float:
    if type(number) not in ((int,) if integer else (int, float)) or not math.isfinite(number) or number < 0:
        raise ValueError("a measured quantity must be finite and nonnegative")
    return number


def summarize_trial(observation: Mapping[str, Any]) -> dict[str, Any]:
    setup = observation.get("setup", {})
    phases = setup.get("phases")
    integrity = observation.get("source_integrity")
    if integrity is not None and integrity not in INTEGRITY_STATES:
        raise ValueError("unsupported source integrity observation")
    result = dict.fromkeys(MEASURES)
    result["source_integrity"] = integrity
    if observation.get("wall_seconds") is not None:
        result["task_wall_seconds"] = require_metric(observation["wall_seconds"])
    for measure in ("materialization_seconds", "end_to_end_seconds"):
        if observation.get(measure) is not None:
            result[measure] = require_metric(observation[measure])
    if phases:
        result["setup_phase_seconds"] = round(sum(require_metric(item["wall_seconds"]) for item in phases), 6)
    trace = observation.get("trace")
    if trace is None:
        return result
    usage = trace.get("provider_usage")
    if usage is not None:
        if set(usage) - TOKEN_FIELDS:
            raise ValueError("unknown provider measurement field")
        for name in set(MEASURES) & usage.keys():
            result[name] = require_metric(usage[name], integer=True)
    tools = trace["tools"]
    if set(tools) != {"shell", "mcp"}:
        raise ValueError("unknown tool accounting channel")
    categories = [tools["shell"], tools["mcp"]]
    for channel in ("shell", "mcp"):
        result[f"{channel}_calls_observed"] = require_metric(tools[channel].get("initiated", 0), integer=True)
    result["tool_calls_observed"] = result["shell_calls_observed"] + result["mcp_calls_observed"]
    for outcome in ("succeeded", "failed"):
        result[f"mcp_calls_{outcome}"] = require_metric(tools["mcp"].get(outcome, 0), integer=True)
    if trace["scope"] == "complete captured tool lifecycles" and all(
        not cat.get("without_output_observation") and not cat.get("without_terminal_record")
        and cat.get("observed_output_records", 0) == cat.get("initiated", 0)
        for cat in categories
    ):
        result["tool_output_bytes"] = sum(require_metric(cat.get("observed_output_bytes", 0), integer=True)
                                          for cat in categories)
    file_work = observation.get("file_work")
    if file_work is not None:
        if set(file_work) != set(FILE_WORK_FIELDS):
            raise ValueError("unexpected file-work measurement fields")
        result.update({name: require_metric(file_work[name], integer=True) for name in FILE_WORK_FIELDS})
        if (result["tool_actions_reviewed"] != result["tool_calls_observed"]
                or result["tool_actions_with_unknown_file_scope"] > result["tool_actions_reviewed"]
                or result["wrong_file_visits_classified"] > result["file_visits_classified"]):
            raise ValueError("file-work coverage conflicts with the captured tool actions")
    return result


def paired_differences(pairs: list[dict[str, Any]]) -> dict[str, Any]:
    both_correct = [pair for pair in pairs if all(pair["outcomes"][arm]["correct"] is True for arm in ARMS)]
    result = {"both_correct_pairs": len(both_correct), "plain_minus_atlas": {}}
    for measure in MEASURES:
        differences = []
        for pair in both_correct:
            sides = [pair["outcomes"][arm]["measurements"] for arm in ("plain", "atlas")]
            if measure in {"wrong_file_visits_classified", "file_visits_classified"} and any(
                side["tool_actions_with_unknown_file_scope"] != 0 for side in sides
            ):
                continue
            plain, atlas = (side[measure] for side in sides)
            if plain is not None and atlas is not None:
                differences.append(round(plain - atlas, 6))
        result["plain_minus_atlas"][measure] = distribution(differences)
    return result


def augment_observed_report(report_bytes: bytes, observations: Mapping[str, Mapping[str, Any]]) -> bytes:
    report = json.loads(report_bytes)
    pairs = report["pairs"]
    if not observations.keys() <= {f'{pair["id"]}/{arm}' for pair in pairs for arm in ARMS}:
        raise ValueError("observations included an unscheduled trial")
    for pair in pairs:
        for arm in ARMS:
            identity = f'{pair["id"]}/{arm}'
            outcome = pair["outcomes"][arm]
            observation = observations.get(identity)
            if observation is not None and (
                observation.get("state") != outcome["state"]
                or observation.get("wall_seconds") != outcome["wall_seconds"]
            ):
                raise ValueError("private observation does not match the journaled outcome")
            outcome["measurements"] = summarize_trial(observation or {})
    report["measurement_notes"] = {
        "setup_phase_seconds": "timed admitted setup phases; excludes source materialization",
        "end_to_end_seconds": ("materialization through observed terminal capture and source verification; "
                               "excludes fixture disposal, journal writes, and review"),
        "tool_measurements": "only tool lifecycles surfaced in captured CLI events",
        "provider_tokens": "provider-reported counters; separate from application estimates",
        "file_work": ("verified tool-action and repository-path pairs; partial observations remain per trial; "
                      "paired differences require complete file scope in both arms"),
        "absent_values": "unavailable; excluded only from the denominator for that quantity",
    }
    report["observed_measurements"] = paired_differences(pairs)
    report["case_condition_measurements"] = [
        {"case": case, "condition": condition, **paired_differences([
            pair for pair in pairs if pair["case"] == case and pair["condition"] == condition
        ])}
        for case, condition in product(CASES, CONDITIONS)
    ]
    encoded = (json.dumps(report, sort_keys=True, indent=2, allow_nan=False) + "\n").encode("utf-8")
    if len(encoded) > MAX_REPORT_BYTES:
        raise ValueError("observed metrics exceed the frozen publication bound")
    return encoded
