"""Private 0.6 trace-accounting preflight. Keeps transcript data private."""

from __future__ import annotations

import json
from collections import Counter
from typing import Any

from agent_navigation import output_bytes

CAPTURE_LIMIT = 2 * 1024**2
TOOL_ITEMS = {
    "command_execution": "shell",
    "mcp_tool_call": "mcp",
}
OTHER_ITEMS = {"agent_message", "reasoning"}
TOKEN_FIELDS = {"input_tokens", "cached_input_tokens", "cache_write_input_tokens", "output_tokens", "reasoning_output_tokens"}
OUTPUT_FIELDS = ("aggregated_output", "result", "output")
ISSUE = "trace coverage incomplete"


def tool_outcome(item: dict[str, Any], event: str) -> str:
    if event == "item.failed" or item.get("status") == "failed" or item.get("error") is not None:
        return "failed"
    if item["type"] == "command_execution":
        code = item.get("exit_code")
        if type(code) is not int:
            return "unknown"
        return "succeeded" if code == 0 else "failed"
    result = item.get("result")
    if item.get("status") != "completed" or not isinstance(result, dict):
        return "unknown"
    if result.get("isError") is True or result.get("is_error") is True:
        return "failed"
    return "succeeded"


def reject_nonfinite_constant(_literal: str) -> None:
    raise ValueError("nonfinite JSON value")


def public_trace(
    stdout: bytes, *, output_was_capped: bool, allowed_atlas_tools: frozenset[str]
) -> dict[str, Any]:
    """Summarize decoded terminal tool records, independent of provider billing."""
    if len(stdout) > CAPTURE_LIMIT or type(output_was_capped) is not bool:
        raise ValueError("invalid bounded-trace input")
    opened: dict[str, str] = {}
    finished: dict[str, str] = {}
    metrics: dict[str, Counter[str]] = {kind: Counter() for kind in TOOL_ITEMS.values()}
    issues: Counter[str] = Counter()
    turns = 0
    tokens = None
    if output_was_capped:
        issues["capture_capped"] += 1
    for line in stdout.split(b"\n"):
        if not line.strip():
            continue
        try:
            event = json.loads(line, parse_constant=reject_nonfinite_constant)
        except (ValueError, UnicodeError, RecursionError):
            issues["invalid_events"] += 1
            continue
        if not isinstance(event, dict) or not isinstance(event.get("type"), str):
            issues["invalid_events"] += 1
            continue
        event_type = event["type"]
        if event_type == "turn.completed":
            turns += 1
            usage = event.get("usage")
            if (
                isinstance(usage, dict) and usage and set(usage) <= TOKEN_FIELDS
                and all(type(value) is int and value >= 0 for value in usage.values())
            ):
                tokens = dict(usage) if turns == 1 else None
            else:
                issues["provider_usage_unavailable"] += 1
        if event_type == "turn.failed":
            issues["turn_failed"] += 1
        if event_type not in {"item.started", "item.updated", "item.completed", "item.failed"}:
            continue
        if turns:
            issues["items_after_completed_turn"] += 1
            continue
        item = event.get("item")
        if not isinstance(item, dict) or not isinstance(item.get("type"), str):
            issues["invalid_items"] += 1
            continue
        item_type = item["type"]
        category = TOOL_ITEMS.get(item_type)
        if category is None:
            if item_type not in OTHER_ITEMS:
                issues["unsupported_items"] += 1
            continue
        identity = item.get("id")
        if not isinstance(identity, str) or not identity:
            issues["missing_item_identity"] += 1
            continue
        if identity in finished or (identity in opened and opened[identity] != category):
            issues["conflicting_item_lifecycle"] += 1
            continue
        opened.setdefault(identity, category)
        if category == "mcp" and (
            item.get("server") != "projectatlas"
            or not isinstance(item.get("tool"), str)
            or item["tool"] not in allowed_atlas_tools
        ):
            issues["nonadmitted_mcp_records"] += 1
        if event_type not in {"item.completed", "item.failed"}:
            continue
        finished[identity] = category
        counts = metrics[category]
        counts[tool_outcome(item, event_type)] += 1
        output_field = next((name for name in OUTPUT_FIELDS if name in item), None)
        if output_field is None or item[output_field] is None:
            counts["without_output_observation"] += 1
        else:
            try:
                size = output_bytes(item)
            except (UnicodeError, RecursionError):
                counts["without_output_observation"] += 1
                issues["invalid_output_encoding"] += 1
            else:
                counts["observed_output_records"] += 1
                counts["observed_output_bytes"] += size
    if turns != 1:
        issues["unexpected_completed_turn_count"] += 1
        tokens = None
    for identity, category in opened.items():
        counts = metrics[category]
        counts["initiated"] += 1
        if identity not in finished:
            counts["without_terminal_record"] += 1
    return {
        "accounting": "tool output material in decoded CLI events, UTF-8 bytes",
        "scope": ISSUE if issues or set(opened) != set(finished) else "complete captured tool lifecycles",
        "trace_issues": dict(sorted(issues.items())),
        "tools": {name: dict(sorted(values.items())) for name, values in sorted(metrics.items())},
        "provider_usage": tokens,
    }
