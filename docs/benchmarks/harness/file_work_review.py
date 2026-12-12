"""Summarize manually verified source-file work from one bounded private trace."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
import hashlib
import json
from pathlib import PurePosixPath
from typing import Any

from trace_accounting import CAPTURE_LIMIT, TOOL_ITEMS, public_trace

FILE_WORK_FIELDS = ("tool_actions_reviewed", "tool_actions_with_unknown_file_scope",
                    "file_visits_classified", "wrong_file_visits_classified")


def summarize_file_work(
    stdout: bytes,
    observation: Mapping[str, Any],
    rows: Sequence[Mapping[str, Any]],
    *,
    allowed_atlas_tools: frozenset[str],
    relevant_paths: frozenset[str],
) -> dict[str, int]:
    """Count verified action/path pairs and retain actions whose file scope is unknown."""
    if observation.get("state") != "completed":
        raise ValueError("file-work review requires a completed uncapped capture")
    captured = observation.get("output_size", {})
    stderr_length = captured.get("stderr")
    if (captured.get("stdout") != len(stdout) or type(stderr_length) is not int or stderr_length < 0
            or len(stdout) + stderr_length > CAPTURE_LIMIT
            or hashlib.sha256(stdout).hexdigest() != observation.get("private_trace_sha256", {}).get("stdout")):
        raise ValueError("trace bytes do not match the private receipt")
    trace = public_trace(stdout, output_was_capped=False, allowed_atlas_tools=allowed_atlas_tools)
    if trace["trace_issues"].keys() - {"provider_usage_unavailable", "invalid_output_encoding"} or any(
        category.get("without_terminal_record") for category in trace["tools"].values()
    ):
        raise ValueError("file-work review requires a valid capture of terminal tool actions")
    tool_ids = set()
    for line in stdout.split(b"\n"):
        if line.strip():
            event = json.loads(line)
            item = event.get("item")
            if event["type"] in {"item.completed", "item.failed"} and item["type"] in TOOL_ITEMS:
                tool_ids.add(item["id"])
    totals = dict.fromkeys(FILE_WORK_FIELDS, 0)
    seen = set()
    for row in rows:
        if set(row) != {"item", "verified_files", "unknown_file_scope"}:
            raise ValueError("unknown file-work review fields")
        identity, paths, unknown = row["item"], row["verified_files"], row["unknown_file_scope"]
        if (type(identity) is not str or identity not in tool_ids or identity in seen
                or type(unknown) is not bool or not isinstance(paths, list)):
            raise ValueError("file-work review must identify each observed action exactly once")
        normalized = set()
        for path in paths:
            if (not isinstance(path, str) or not 1 <= len(path) <= 4096 or "\\" in path
                    or any(ord(char) < 32 or ord(char) == 127 or 0xD800 <= ord(char) <= 0xDFFF for char in path)
                    or len(path.encode("utf-8")) > 4096):
                raise ValueError("invalid repository-relative source locator")
            name = PurePosixPath(path)
            if name.is_absolute() or path in (".", "..") or ".." in name.parts or name.as_posix() != path:
                raise ValueError("invalid repository-relative source locator")
            if path in normalized:
                raise ValueError("a file visit within the same action is counted once")
            normalized.add(path)
        seen.add(identity)
        totals["tool_actions_reviewed"] += 1
        totals["tool_actions_with_unknown_file_scope"] += unknown
        totals["file_visits_classified"] += len(normalized)
        totals["wrong_file_visits_classified"] += len(normalized - relevant_paths)
    if seen != tool_ids:
        raise ValueError("file-work review omitted an observed action")
    return totals
